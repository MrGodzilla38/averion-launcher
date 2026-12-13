use super::{Handle, PORTRAIT_HEIGHT, PORTRAIT_WIDTH, finish_portrait};
use crate::account::skin::{Bitmap, Skin};

#[derive(Clone, Debug)]
pub struct Portrait {
    pub(crate) bust: Handle,
}

pub(super) fn fallback_portrait() -> Portrait {
    let mut texture = Bitmap::new(64, 32).unwrap();
    texture.fill([66, 122, 150, 255]);
    portrait(&Skin {
        texture,
        slim: false,
    })
}

pub(crate) fn portrait(skin: &Skin) -> Portrait {
    let mut portrait = Bitmap::new(PORTRAIT_WIDTH, PORTRAIT_HEIGHT).unwrap();
    let modern = skin.texture.height() == 64;
    let has_hat = modern
        || skin
            .texture
            .data()
            .as_chunks::<{ 64 * 4 }>()
            .0
            .iter()
            .any(|row| {
                row[32 * 4..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] < 128)
            });
    let arm = if skin.slim { 3 } else { 4 };
    let left_arm = Part {
        origin: [4., 8., -2.],
        size: [arm, 12, 4],
        uv: if modern { (32, 48) } else { (40, 16) },
        mirrored: !modern,
    };
    let torso = Part {
        origin: [-4., 8., -2.],
        size: [8, 12, 4],
        uv: (16, 16),
        mirrored: false,
    };
    let right_arm = Part {
        origin: [-4. - arm as f32, 8., -2.],
        size: [arm, 12, 4],
        uv: (40, 16),
        mirrored: false,
    };
    let head = Part {
        origin: [-4., 0., -4.],
        size: [8, 8, 8],
        uv: (0, 0),
        mirrored: false,
    };
    let far_arm = (right_arm, modern.then_some((40, 32)));
    let torso = (torso, modern.then_some((16, 32)));
    let near_arm = (left_arm, modern.then_some((48, 48)));
    for (part, clothing) in [far_arm, torso, near_arm, (head, has_hat.then_some((32, 0)))] {
        part.draw(&mut portrait, &skin.texture, clothing);
    }
    let portrait = finish_portrait(portrait);
    Portrait {
        bust: super::portrait_handle(&portrait.crop(45, 44, 230, 246).unwrap()),
    }
}

#[derive(Clone, Copy)]
struct Affine {
    sx: f32,
    ky: f32,
    kx: f32,
    sy: f32,
    tx: f32,
    ty: f32,
}

impl Affine {
    fn from_row(sx: f32, ky: f32, kx: f32, sy: f32, tx: f32, ty: f32) -> Self {
        Self {
            sx,
            ky,
            kx,
            sy,
            tx,
            ty,
        }
    }

    fn from_scale(sx: f32, sy: f32) -> Self {
        Self::from_row(sx, 0., 0., sy, 0., 0.)
    }

    fn post_translate(mut self, dx: f32, dy: f32) -> Self {
        self.tx += dx;
        self.ty += dy;
        self
    }

    fn post_concat(self, next: Self) -> Self {
        Self {
            sx: next.sx * self.sx + next.kx * self.ky,
            ky: next.ky * self.sx + next.sy * self.ky,
            kx: next.sx * self.kx + next.kx * self.sy,
            sy: next.ky * self.kx + next.sy * self.sy,
            tx: next.sx * self.tx + next.kx * self.ty + next.tx,
            ty: next.ky * self.tx + next.sy * self.ty + next.ty,
        }
    }

    fn map(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.sx * x + self.kx * y + self.tx,
            self.ky * x + self.sy * y + self.ty,
        )
    }

    fn invert(self) -> Option<Self> {
        let det = self.sx * self.sy - self.kx * self.ky;
        if det.abs() <= 1e-6 {
            return None;
        }
        let inv = 1. / det;
        let sx = self.sy * inv;
        let ky = -self.ky * inv;
        let kx = -self.kx * inv;
        let sy = self.sx * inv;
        Some(Self {
            sx,
            ky,
            kx,
            sy,
            tx: -(sx * self.tx + kx * self.ty),
            ty: -(ky * self.tx + sy * self.ty),
        })
    }
}

fn draw_transformed(dst: &mut Bitmap, src: &Bitmap, transform: Affine) {
    let Some(inv) = transform.invert() else {
        return;
    };
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let corners = [
        transform.map(0., 0.),
        transform.map(sw, 0.),
        transform.map(0., sh),
        transform.map(sw, sh),
    ];
    let min_x = corners
        .iter()
        .map(|(x, _)| *x)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.) as u32;
    let max_x = corners
        .iter()
        .map(|(x, _)| *x)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(dst.width() as f32)
        .max(0.) as u32;
    let min_y = corners
        .iter()
        .map(|(_, y)| *y)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.) as u32;
    let max_y = corners
        .iter()
        .map(|(_, y)| *y)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(dst.height() as f32)
        .max(0.) as u32;

    let src_width = src.width() as usize;
    let dst_width = dst.width() as usize;
    let src_data = src.data();
    let dst_data = dst.data_mut();
    for py in min_y..max_y {
        for px in min_x..max_x {
            let (su, sv) = inv.map(px as f32 + 0.5, py as f32 + 0.5);
            if su < 0. || sv < 0. || su >= sw || sv >= sh {
                continue;
            }
            let sx = su.floor() as usize;
            let sy = sv.floor() as usize;
            let s_idx = (sy * src_width + sx) * 4;
            let sa = src_data[s_idx + 3];
            if sa == 0 {
                continue;
            }
            let d_idx = (py as usize * dst_width + px as usize) * 4;
            let inv_sa = 255 - u16::from(sa);
            for c in 0..4 {
                let sc = u16::from(src_data[s_idx + c]);
                let dc = u16::from(dst_data[d_idx + c]);
                dst_data[d_idx + c] = (sc + (dc * inv_sa + 127) / 255).min(255) as u8;
            }
        }
    }
}

struct Part {
    origin: [f32; 3],
    size: [u32; 3],
    uv: (u32, u32),
    mirrored: bool,
}

impl Part {
    fn draw(&self, portrait: &mut Bitmap, atlas: &Bitmap, overlay: Option<(u32, u32)>) {
        let [x, y, z] = self.origin;
        let [width, height, depth] = self.size;
        let (tilt, depth_x) = (1.8, 5.);
        let project = |x, y, z| {
            (
                160. + 12. * x + depth_x * z,
                72. + 12. * y + tilt * x - 3. * z,
            )
        };
        let (front_x, front_y) = project(x, y, z);
        let (back_x, back_y) = project(x, y, z + depth as f32);
        let (side_x, side_y) = project(x + width as f32, y, z);
        let side_u = if self.mirrored { 0 } else { depth + width };
        let side_transform = Affine::from_row(5., -3., 0., 12., side_x, side_y);
        let faces = [
            (
                depth,
                0,
                width,
                depth,
                Affine::from_row(12., tilt, -depth_x, 3., back_x, back_y),
                255,
            ),
            (side_u, depth, depth, height, side_transform, 176),
            (
                depth,
                depth,
                width,
                height,
                Affine::from_row(12., tilt, 0., 12., front_x, front_y),
                228,
            ),
        ];
        for (u, v, width, height, transform, light) in faces {
            let transform = if self.mirrored {
                Affine::from_scale(-1., 1.)
                    .post_translate(width as f32, 0.)
                    .post_concat(transform)
            } else {
                transform
            };
            for ((u_start, v_start), base) in [(Some(self.uv), true), (overlay, false)]
                .into_iter()
                .filter_map(|(uv, base)| uv.map(|uv| (uv, base)))
            {
                let mut face = atlas.crop(u_start + u, v_start + v, width, height).unwrap();
                for pixel in face.data_mut().as_chunks_mut::<4>().0 {
                    for ink in &mut pixel[..3] {
                        *ink = (u16::from(*ink) * light / 255) as u8;
                    }
                    if base {
                        pixel[3] = 255;
                    }
                }
                draw_transformed(portrait, &face, transform);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
        let offset = ((y - 44) * width + (x - 45)) * 4;
        &pixels[offset..offset + 4]
    }

    #[test]
    fn paints_the_bust_with_the_front_beside_the_side() {
        let mut texture = Bitmap::new(64, 64).unwrap();
        for y in 8..16 {
            for x in 8..24 {
                let color = match x {
                    8..12 => [255, 0, 0, 255],
                    12..16 => [0, 255, 0, 255],
                    _ => [0, 0, 255, 255],
                };
                let index = (y * 64 + x) * 4;
                texture.data_mut()[index..index + 4].copy_from_slice(&color);
            }
        }
        let Handle::Rgba { pixels, width, .. } = portrait(&Skin {
            texture,
            slim: false,
        })
        .bust
        else {
            panic!("expected an RGBA portrait");
        };
        let (width, pixels) = (width as usize, &pixels[..]);
        assert_eq!(pixel(pixels, width, 110, 115), &[228, 0, 0, 255]);
        assert_eq!(pixel(pixels, width, 165, 115), &[0, 228, 0, 255]);
        assert_eq!(pixel(pixels, width, 205, 115), &[0, 0, 176, 255]);
    }

    #[test]
    fn fades_the_bust_into_the_window_at_its_base() {
        let mut texture = Bitmap::new(64, 64).unwrap();
        texture.fill([200, 100, 50, 255]);
        let Handle::Rgba { pixels, width, .. } = portrait(&Skin {
            texture,
            slim: false,
        })
        .bust
        else {
            panic!("expected an RGBA portrait");
        };
        let (width, pixels) = (width as usize, &pixels[..]);
        let alpha = |x: usize, y: usize| pixel(pixels, width, x, y)[3];
        assert_eq!(alpha(160, 100), 255);
        assert!(alpha(160, 220) < 255 && alpha(160, 220) > 0);
        assert!(alpha(160, 288) < 32);
    }

    #[test]
    fn opaque_legacy_hat_area_does_not_cover_the_face() {
        let mut texture = Bitmap::new(64, 32).unwrap();
        texture.fill([0, 0, 0, 255]);
        for y in 8..16 {
            for x in 8..16 {
                texture.data_mut()[(y * 64 + x) * 4] = 255;
            }
        }
        let Handle::Rgba { pixels, width, .. } = portrait(&Skin {
            texture,
            slim: false,
        })
        .bust
        else {
            panic!("expected an RGBA portrait");
        };
        let (width, pixels) = (width as usize, &pixels[..]);
        assert!(pixel(pixels, width, 155, 115)[0] > 200);
    }
}
