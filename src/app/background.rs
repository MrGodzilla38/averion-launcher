use crate::{theme::BASE, ui::art::version_art};
use iced::{Size, Task, widget::image::Handle};

use crate::message::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    family: &'static str,
    width: u32,
    height: u32,
}

#[derive(Default)]
pub struct Background {
    pub size: Size,
    pub scale: Option<f32>,
    cached: Option<(Key, Handle)>,
    pending: Option<Key>,
}

impl Background {
    fn key(&self, family: &'static str) -> Option<Key> {
        let scale = self.scale?;
        let (logical_width, logical_height) = crate::ui::hero_size(self.size);
        let width = (logical_width as f32 * scale).round() as u32;
        let height = (logical_height as f32 * scale).round() as u32;

        // Keep a single native-size copy up to 4K. Larger windows use the source.
        (width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 3840 * 2160).then_some(
            Key {
                family,
                width,
                height,
            },
        )
    }

    pub fn handle(&self, family: &'static str) -> Option<Handle> {
        let key = self.key(family)?;
        self.cached
            .as_ref()
            .filter(|(cached, _)| {
                *cached == key
                    || (self.pending.is_some()
                        && cached.width == key.width
                        && cached.height == key.height)
            })
            .map(|(_, handle)| handle.clone())
    }

    pub fn refresh(&mut self, family: &'static str) -> Task<Message> {
        let key = self.key(family);
        if self.cached.as_ref().map(|(cached, _)| *cached) == key || self.pending.is_some() {
            return Task::none();
        }
        let Some(key) = key else {
            self.cached = None;
            return Task::none();
        };
        self.pending = Some(key);
        Task::perform(async move { resize_cover(key) }, move |result| {
            Message::BackgroundReady(key, result)
        })
    }

    pub fn complete(
        &mut self,
        key: Key,
        handle: Option<Handle>,
        family: &'static str,
    ) -> Task<Message> {
        self.pending = None;
        if self.key(family) == Some(key) {
            // Keep using the source if allocation failed.
            self.cached = handle.map(|handle| (key, handle));
            Task::none()
        } else {
            self.refresh(family)
        }
    }
}

fn resize_cover(key: Key) -> Option<Handle> {
    let base = BASE.into_rgba8();
    let mut pixels = version_art(key.family).pixels.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for (channel, base) in pixel[..3].iter_mut().zip(base) {
            *channel =
                ((u16::from(*channel) * alpha + u16::from(base) * (255 - alpha) + 127) / 255) as u8;
        }
        pixel[3] = 255;
    }
    let target_len = (key.width as usize)
        .checked_mul(key.height as usize)?
        .checked_mul(4)?;
    let mut target = vec![0u8; target_len];
    let scale = (key.width as f32 / 320.).max(key.height as f32 / 180.);
    let offset_x = (key.width as f32 - 320. * scale) / 2.;
    let offset_y = (key.height as f32 - 180. * scale) * 0.45;
    let dst_width = key.width as usize;

    for dy in 0..key.height as usize {
        let sy = ((dy as f32 + 0.5 - offset_y) / scale - 0.5).clamp(0., 179.);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(179);
        let fy = sy - y0 as f32;
        for dx in 0..dst_width {
            let sx = ((dx as f32 + 0.5 - offset_x) / scale - 0.5).clamp(0., 319.);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(319);
            let fx = sx - x0 as f32;

            let i00 = (y0 * 320 + x0) * 4;
            let i10 = (y0 * 320 + x1) * 4;
            let i01 = (y1 * 320 + x0) * 4;
            let i11 = (y1 * 320 + x1) * 4;

            let w00 = (1. - fx) * (1. - fy);
            let w10 = fx * (1. - fy);
            let w01 = (1. - fx) * fy;
            let w11 = fx * fy;

            let out = (dy * dst_width + dx) * 4;
            for c in 0..3 {
                let value = f32::from(pixels[i00 + c]) * w00
                    + f32::from(pixels[i10 + c]) * w10
                    + f32::from(pixels[i01 + c]) * w01
                    + f32::from(pixels[i11 + c]) * w11;
                target[out + c] = value.round().clamp(0., 255.) as u8;
            }
            target[out + 3] = 255;
        }
    }
    Some(Handle::from_rgba(key.width, key.height, target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_cover_fills_the_target_and_stale_results_are_hidden() {
        let size = Size::new(1120., 720.);
        let mut background = Background {
            size,
            scale: Some(1.),
            ..Background::default()
        };
        let key = background.key("1.20").unwrap();
        let handle = resize_cover(key).unwrap();
        let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = &handle
        else {
            panic!("expected an RGBA background");
        };
        assert_eq!(
            (*width, *height),
            crate::ui::hero_size(size),
            "the hero band is rendered at its exact logical size"
        );
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        let _ = background.complete(key, Some(handle), "1.20");
        assert!(background.handle("1.20").is_some());
        assert!(background.handle("1.21").is_none());
        background.scale = Some(2.);
        assert!(background.handle("1.20").is_none());
    }
}
