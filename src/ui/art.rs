pub(crate) mod skin;

use iced::{
    ContentFit,
    widget::{Image, image::Handle},
};
use std::sync::OnceLock;

pub struct Art {
    pub card: Handle,
    pub sky: &'static [u8],
    pub sky_handle: Handle,
}

macro_rules! cover {
    ($version:literal) => {{
        static COVER: OnceLock<Art> = OnceLock::new();
        COVER.get_or_init(|| {
            let sky = &include_bytes!(concat!(
                "../../assets/version-covers/",
                $version,
                "-sky.rgba"
            ))[..];
            Art {
                card: Handle::from_rgba(
                    320,
                    180,
                    &include_bytes!(concat!("../../assets/version-covers/", $version, ".rgba"))[..],
                ),
                sky,
                sky_handle: Handle::from_rgba(256, 144, sky),
            }
        })
    }};
}

pub fn version_art(version: &str) -> &'static Art {
    match version {
        "26.3" => cover!("26.3"),
        "26.2" => cover!("26.2"),
        "26.1" => cover!("26.1"),
        "1.21" => cover!("1.21"),
        "1.20" => cover!("1.20"),
        "1.19" => cover!("1.19"),
        "1.18" => cover!("1.18"),
        "1.17" => cover!("1.17"),
        "1.16" => cover!("1.16"),
        _ => unreachable!("unknown bundled cover family"),
    }
}

// The bundled logo plane is pre-converted so startup needs no image decoder.
const LOGO_SIZE: u32 = 256;
const LOGO_PLANE: &[u8] = include_bytes!("../../assets/logo/logo.rgba");
const _: () = assert!(LOGO_PLANE.len() == (LOGO_SIZE * LOGO_SIZE * 4) as usize);

// The renderer samples images without mipmaps, so drawing the full plane at a small
// size aliases into visible stair steps. Halving the plane once per mip level and
// picking the level nearest the requested size keeps minification within one step.
fn halve(src: &[u8], size: u32) -> Vec<u8> {
    let half = size / 2;
    let mut out = Vec::with_capacity((half * half * 4) as usize);
    for y in 0..half {
        for x in 0..half {
            let mut rgb = [0u32; 3];
            let mut alpha = 0u32;
            for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let i = (((y * 2 + dy) * size + x * 2 + dx) * 4) as usize;
                // Weight colour by alpha so transparent texels do not darken edges.
                let a = u32::from(src[i + 3]);
                rgb[0] += u32::from(src[i]) * a;
                rgb[1] += u32::from(src[i + 1]) * a;
                rgb[2] += u32::from(src[i + 2]) * a;
                alpha += a;
            }
            let a = (alpha / 4) as u8;
            if alpha == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                out.extend(rgb.map(|channel| channel.checked_div(alpha).unwrap_or(0) as u8));
                out.push(a);
            }
        }
    }
    out
}

fn logo_handle(size: u32) -> Handle {
    static MIPS: OnceLock<Vec<(u32, Handle)>> = OnceLock::new();
    let mips = MIPS.get_or_init(|| {
        let mut levels = vec![(
            LOGO_SIZE,
            Handle::from_rgba(LOGO_SIZE, LOGO_SIZE, LOGO_PLANE),
        )];
        let mut data = LOGO_PLANE.to_vec();
        let mut current = LOGO_SIZE;
        while current > 16 {
            data = halve(&data, current);
            current /= 2;
            levels.push((current, Handle::from_rgba(current, current, data.clone())));
        }
        levels
    });
    mips.iter()
        .rev()
        .find(|(level, _)| *level >= size)
        .unwrap_or(&mips[0])
        .1
        .clone()
}

pub fn logo(size: u32) -> Image {
    Image::new(logo_handle(size))
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
}

pub fn window_icon() -> iced::window::Icon {
    // Cannot fail: the compile-time assertion above pins the byte count to LOGO_SIZE.
    iced::window::icon::from_rgba(LOGO_PLANE.to_vec(), LOGO_SIZE, LOGO_SIZE)
        .expect("logo plane matches LOGO_SIZE x LOGO_SIZE")
}

pub fn icon(index: usize, size: u32) -> Image {
    static ICONS: OnceLock<Vec<Handle>> = OnceLock::new();
    let icons = ICONS.get_or_init(|| {
        include_bytes!("../../assets/icons/navigation.rgba")
            .chunks_exact(24 * 24 * 4)
            .map(|data| Handle::from_rgba(24, 24, data))
            .collect()
    });
    Image::new(icons[index].clone())
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
}

fn portraits(skin: Option<&skin::Portraits>) -> &skin::Portraits {
    static FALLBACK: OnceLock<skin::Portraits> = OnceLock::new();
    skin.unwrap_or_else(|| FALLBACK.get_or_init(skin::fallback_portraits))
}

pub(super) fn profile_portrait(width: u32, skin: Option<&skin::Portraits>) -> Image {
    Image::new(portraits(skin).profile.clone())
        .width(width)
        .height(width * 5 / 4)
        .content_fit(ContentFit::Contain)
}

pub(super) fn navigation_portrait(skin: Option<&skin::Portraits>) -> Image {
    Image::new(portraits(skin).navigation.clone())
        .width(38)
        .height(40)
        .content_fit(ContentFit::Contain)
}

const PORTRAIT_WIDTH: u32 = 320;
const PORTRAIT_HEIGHT: u32 = 400;

fn finish_portrait(mut portrait: tiny_skia::Pixmap) -> tiny_skia::Pixmap {
    use tiny_skia::{
        BlendMode, Color, GradientStop, LinearGradient, Paint, Point, RadialGradient, Rect,
        SpreadMode, Transform,
    };

    let transform = Transform::identity();
    let bounds = Rect::from_xywh(0., 0., PORTRAIT_WIDTH as f32, PORTRAIT_HEIGHT as f32).unwrap();
    // Fade the combined torso and arms so seams disappear along with the silhouette.
    let fade = Paint {
        shader: LinearGradient::new(
            Point::from_xy(0., 191.),
            Point::from_xy(0., 286.),
            vec![
                GradientStop::new(0., Color::WHITE),
                GradientStop::new(0.45, Color::from_rgba8(255, 255, 255, 118)),
                GradientStop::new(1., Color::TRANSPARENT),
            ],
            SpreadMode::Pad,
            transform,
        )
        .unwrap(),
        blend_mode: BlendMode::DestinationIn,
        ..Paint::default()
    };
    portrait.fill_rect(bounds, &fade, transform, None);

    let center = Point::from_xy(153., 161.);
    let glow = Paint {
        shader: RadialGradient::new(
            center,
            center,
            149.,
            vec![
                GradientStop::new(0., Color::from_rgba8(75, 173, 210, 107)),
                GradientStop::new(0.64, Color::from_rgba8(63, 143, 181, 35)),
                GradientStop::new(1., Color::TRANSPARENT),
            ],
            SpreadMode::Pad,
            transform,
        )
        .unwrap(),
        blend_mode: BlendMode::DestinationOver,
        ..Paint::default()
    };
    portrait.fill_rect(bounds, &glow, transform, None);

    portrait
}

fn portrait_handle(portrait: &tiny_skia::Pixmap) -> Handle {
    // Iced image handles expect straight alpha.
    let rgba: Vec<_> = portrait
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    Handle::from_rgba(portrait.width(), portrait.height(), rgba)
}

#[cfg(test)]
mod tests {
    use super::halve;

    #[test]
    fn halve_averages_colour_and_alpha() {
        let src = [
            255, 0, 0, 255, // opaque red
            0, 0, 0, 0, // transparent
            0, 0, 255, 255, // opaque blue
            0, 0, 0, 0, // transparent
        ];
        // Alpha-weighted mean colour stays saturated; alpha drops to a quarter.
        assert_eq!(halve(&src, 2), vec![127, 0, 127, 127]);

        let src = [10, 20, 30, 0, 10, 20, 30, 0, 10, 20, 30, 0, 10, 20, 30, 0];
        assert_eq!(halve(&src, 2), vec![0, 0, 0, 0]);
    }
}
