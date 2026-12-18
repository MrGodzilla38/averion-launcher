pub(crate) mod skin;

use iced::{
    ContentFit,
    widget::{Image, image::Handle, svg},
};
use std::sync::OnceLock;

pub struct Art {
    pub card: Handle,
    /// `card` with antialiased rounded corners baked into its pixels, for the
    /// Versions gallery. `iced_tiny_skia` ignores `Image::border_radius`, so
    /// the widget property alone never rounds a cover.
    pub rounded: Handle,
    /// Raw 320 × 180 plane behind `card`, for one-off rescaling.
    pub pixels: &'static [u8],
}

macro_rules! cover {
    ($version:literal) => {{
        static COVER: OnceLock<Art> = OnceLock::new();
        COVER.get_or_init(|| {
            let pixels =
                &include_bytes!(concat!("../../assets/version-covers/", $version, ".rgba"))[..];
            Art {
                card: Handle::from_rgba(320, 180, pixels),
                rounded: Handle::from_rgba(320, 180, round_corners(pixels)),
                pixels,
            }
        })
    }};
}

/// Corner radius baked into [`Art::rounded`], in plane pixels. The Versions
/// card stretches this 320 × 180 plane by about 0.85 at the default window
/// size, so 14 plane pixels read as the 12 px corner the design asks for.
const CARD_CORNER: u32 = 14;

/// A copy of a cover plane whose four corners are cut with a one-pixel
/// antialiased arc. Only alpha changes, so the colour data stays identical to
/// the unmasked `card` plane.
fn round_corners(pixels: &[u8]) -> Vec<u8> {
    const WIDTH: u32 = 320;
    const HEIGHT: u32 = 180;
    debug_assert_eq!(pixels.len(), (WIDTH * HEIGHT * 4) as usize);
    let mut out = pixels.to_vec();
    let radius = CARD_CORNER as f32;
    let (right, bottom) = (WIDTH as f32 - radius, HEIGHT as f32 - radius);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Only the four corner squares change; every other pixel keeps
            // its full alpha and is skipped.
            let (cx, cy) = match (px < radius, py < radius, px > right, py > bottom) {
                (true, true, _, _) => (radius, radius),
                (_, true, true, _) => (right, radius),
                (true, _, _, true) => (radius, bottom),
                (_, _, true, true) => (right, bottom),
                _ => continue,
            };
            let distance = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            // Opaque inside the arc, transparent outside, one soft pixel
            // between them so the corner does not stair-step.
            let coverage = (radius - distance + 0.5).clamp(0., 1.);
            let alpha = ((y * WIDTH + x) * 4 + 3) as usize;
            out[alpha] = (f32::from(out[alpha]) * coverage) as u8;
        }
    }
    out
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

/// Sidebar glyphs are re-inked from the bundled strip so the selected row can
/// turn blue while the resting rows stay muted.
const ICON_TINTS: [[u8; 3]; 2] = [[0x9a, 0xa8, 0xbc], [0x26, 0x78, 0xf5]];

fn tinted_icons(tint: usize) -> &'static [Handle] {
    static VARIANTS: OnceLock<Vec<Vec<Handle>>> = OnceLock::new();
    let variants = VARIANTS.get_or_init(|| {
        ICON_TINTS
            .iter()
            .map(|tint| {
                include_bytes!("../../assets/icons/navigation.rgba")
                    .chunks_exact(24 * 24 * 4)
                    .map(|data| {
                        let mut pixels = data.to_vec();
                        for pixel in pixels.as_chunks_mut::<4>().0 {
                            if pixel[3] > 0 {
                                pixel[..3].copy_from_slice(tint);
                            }
                        }
                        Handle::from_rgba(24, 24, pixels)
                    })
                    .collect()
            })
            .collect()
    });
    &variants[tint]
}

pub fn icon(index: usize, size: u32, selected: bool) -> Image {
    Image::new(tinted_icons(selected as usize)[index].clone())
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
}

fn resolved(skin: Option<&skin::Portrait>) -> &skin::Portrait {
    static FALLBACK: OnceLock<skin::Portrait> = OnceLock::new();
    skin.unwrap_or_else(|| FALLBACK.get_or_init(skin::fallback_portrait))
}

/// The account bust at a fixed size, used by the Home info bar and by every
/// Accounts tile so saved accounts always render identically.
pub(super) fn portrait(skin: Option<&skin::Portrait>, size: u32) -> Image {
    Image::new(resolved(skin).bust.clone())
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
}

/// Symbols the navigation strip does not carry, drawn as 16 × 16 pixel art so
/// they stay crisp without shipping another asset.
#[derive(Clone, Copy)]
pub enum Glyph {
    Grass,
    Java,
    Tag,
    Chevron,
}

const CLEAR: [u8; 4] = [0, 0, 0, 0];

fn grass_ink(ink: char) -> [u8; 4] {
    match ink {
        'T' => [122, 181, 92, 255],
        't' => [106, 163, 79, 255],
        'G' => [86, 138, 66, 255],
        'g' => [100, 155, 74, 255],
        'L' => [98, 68, 45, 255],
        'l' => [112, 79, 52, 255],
        'R' => [139, 102, 68, 255],
        'r' => [126, 92, 61, 255],
        _ => CLEAR,
    }
}

fn flat_ink(color: [u8; 4]) -> impl Fn(char) -> [u8; 4] {
    move |ink| if ink == '.' { CLEAR } else { color }
}

fn pixel_icon(rows: &[&str; 16], ink: impl Fn(char) -> [u8; 4]) -> Handle {
    let mut pixels = Vec::with_capacity(16 * 16 * 4);
    for row in rows {
        debug_assert_eq!(row.len(), 16, "glyph rows are 16 cells wide");
        pixels.extend(row.chars().flat_map(&ink));
    }
    Handle::from_rgba(16, 16, pixels)
}

pub fn glyph(kind: Glyph, size: u32) -> Image {
    static GRASS: OnceLock<Handle> = OnceLock::new();
    static JAVA: OnceLock<Handle> = OnceLock::new();
    static TAG: OnceLock<Handle> = OnceLock::new();
    static CHEVRON_GLYPH: OnceLock<Handle> = OnceLock::new();
    let handle = match kind {
        Glyph::Grass => GRASS.get_or_init(|| pixel_icon(GRASS_BLOCK, grass_ink)),
        Glyph::Java => JAVA.get_or_init(|| pixel_icon(JAVA_CUP, flat_ink([0x9a, 0xa8, 0xbc, 255]))),
        Glyph::Tag => TAG.get_or_init(|| pixel_icon(FABRIC_TAG, flat_ink([0xff, 0xff, 0xff, 255]))),
        Glyph::Chevron => {
            CHEVRON_GLYPH.get_or_init(|| pixel_icon(CHEVRON, flat_ink([0xff, 0xff, 0xff, 255])))
        }
    };
    Image::new(handle.clone())
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
        // Nearest keeps the block edges sharp instead of smearing them.
        .filter_method(iced::widget::image::FilterMethod::Nearest)
}

const GRASS_BLOCK: &[&str; 16] = &[
    "........T.......",
    "......TTtTT.....",
    "....tTTtTTtTT...",
    "...tTTtTTtTTtT..",
    ".GtTTtTTtTTtTTtg",
    ".gGGtTTtTTtTTGgg",
    ".LGgGTtTTtTTGggR",
    ".LLGGgGTtTgGggrR",
    ".LLLLGGgggGgrRRR",
    ".LLlLLLGgGrRRRRR",
    ".lLLLLLLrRRRRRRr",
    ".LLLLLlLRRRRRrRR",
    "...LlLLLRRRrRR..",
    "....LLLLRrRRR...",
    "......LlRRR.....",
    "........R.......",
];

const JAVA_CUP: &[&str; 16] = &[
    "................",
    ".....#...#......",
    "......#.#.......",
    ".....#...#......",
    "................",
    "...#########....",
    "...#.......#....",
    "...#.......####.",
    "...#.......#..#.",
    "...#.......#..#.",
    "...#.......####.",
    "...#.......#....",
    "...#.......#....",
    "...#########....",
    "..############..",
    "................",
];

const FABRIC_TAG: &[&str; 16] = &[
    "................",
    ".......#........",
    "......###.......",
    ".....#####......",
    "....#######.....",
    "...#########....",
    "..##########....",
    ".###..######....",
    "####..######....",
    ".###########....",
    "..##########....",
    "...#########....",
    "....#######.....",
    ".....#####......",
    "......###.......",
    "................",
];

const CHEVRON: &[&str; 16] = &[
    "................",
    "................",
    "................",
    "................",
    "................",
    ".###........###.",
    "..###......###..",
    "...###....###...",
    "....###..###....",
    ".....######.....",
    "......####......",
    ".......##.......",
    "................",
    "................",
    "................",
    "................",
];

/// Real vector button icons bundled under `assets/icons`, one shape per launch
/// state plus the card header arrow, so buttons never fall back to text symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SvgIcon {
    Play,
    Download,
    Loading,
    Installing,
    Starting,
    Running,
    Repair,
    Update,
    ChevronRight,
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
}

fn svg_source(kind: SvgIcon) -> &'static [u8] {
    match kind {
        SvgIcon::Play => include_bytes!("../../assets/icons/play.svg"),
        SvgIcon::Download => include_bytes!("../../assets/icons/download.svg"),
        SvgIcon::Loading => include_bytes!("../../assets/icons/loading.svg"),
        SvgIcon::Installing => include_bytes!("../../assets/icons/installing.svg"),
        SvgIcon::Starting => include_bytes!("../../assets/icons/starting.svg"),
        SvgIcon::Running => include_bytes!("../../assets/icons/running.svg"),
        SvgIcon::Repair => include_bytes!("../../assets/icons/repair.svg"),
        SvgIcon::Update => include_bytes!("../../assets/icons/update.svg"),
        SvgIcon::ChevronRight => include_bytes!("../../assets/icons/chevron-right.svg"),
        SvgIcon::WindowMinimize => include_bytes!("../../assets/icons/window-minimize.svg"),
        SvgIcon::WindowMaximize => include_bytes!("../../assets/icons/window-maximize.svg"),
        SvgIcon::WindowRestore => include_bytes!("../../assets/icons/window-restore.svg"),
        SvgIcon::WindowClose => include_bytes!("../../assets/icons/window-close.svg"),
    }
}

/// One parsed handle per icon: the renderer keys its SVG cache on the handle
/// id, so reusing the handle keeps parsing out of the frame path.
fn svg_handle(kind: SvgIcon) -> &'static svg::Handle {
    static PLAY: OnceLock<svg::Handle> = OnceLock::new();
    static DOWNLOAD: OnceLock<svg::Handle> = OnceLock::new();
    static LOADING: OnceLock<svg::Handle> = OnceLock::new();
    static INSTALLING: OnceLock<svg::Handle> = OnceLock::new();
    static STARTING: OnceLock<svg::Handle> = OnceLock::new();
    static RUNNING: OnceLock<svg::Handle> = OnceLock::new();
    static REPAIR: OnceLock<svg::Handle> = OnceLock::new();
    static UPDATE: OnceLock<svg::Handle> = OnceLock::new();
    static CHEVRON_RIGHT: OnceLock<svg::Handle> = OnceLock::new();
    static WINDOW_MINIMIZE: OnceLock<svg::Handle> = OnceLock::new();
    static WINDOW_MAXIMIZE: OnceLock<svg::Handle> = OnceLock::new();
    static WINDOW_RESTORE: OnceLock<svg::Handle> = OnceLock::new();
    static WINDOW_CLOSE: OnceLock<svg::Handle> = OnceLock::new();
    let cached = match kind {
        SvgIcon::Play => &PLAY,
        SvgIcon::Download => &DOWNLOAD,
        SvgIcon::Loading => &LOADING,
        SvgIcon::Installing => &INSTALLING,
        SvgIcon::Starting => &STARTING,
        SvgIcon::Running => &RUNNING,
        SvgIcon::Repair => &REPAIR,
        SvgIcon::Update => &UPDATE,
        SvgIcon::ChevronRight => &CHEVRON_RIGHT,
        SvgIcon::WindowMinimize => &WINDOW_MINIMIZE,
        SvgIcon::WindowMaximize => &WINDOW_MAXIMIZE,
        SvgIcon::WindowRestore => &WINDOW_RESTORE,
        SvgIcon::WindowClose => &WINDOW_CLOSE,
    };
    cached.get_or_init(|| svg::Handle::from_memory(svg_source(kind)))
}

/// A bundled vector icon tinted to `color`, so one asset follows the ink of
/// whichever button it sits in instead of shipping a file per colour.
pub fn svg_icon(kind: SvgIcon, size: u32, color: iced::Color) -> svg::Svg<'static> {
    svg(svg_handle(kind).clone())
        .width(size)
        .height(size)
        .content_fit(ContentFit::Contain)
        .style(move |_, _| svg::Style { color: Some(color) })
}

const PORTRAIT_WIDTH: u32 = 320;
const PORTRAIT_HEIGHT: u32 = 400;

fn finish_portrait(mut portrait: crate::account::skin::Bitmap) -> crate::account::skin::Bitmap {
    let width = portrait.width() as usize;
    let height = portrait.height() as usize;
    let data = portrait.data_mut();
    let s0 = [
        75. * 107. / 255.,
        173. * 107. / 255.,
        210. * 107. / 255.,
        107.,
    ];
    let s1 = [63. * 35. / 255., 143. * 35. / 255., 181. * 35. / 255., 35.];

    for y in 0..height {
        let fade_t = ((y as f32 + 0.5 - 191.) / (286. - 191.)).clamp(0., 1.);
        let mask_a = if fade_t <= 0.45 {
            255. + (118. - 255.) * (fade_t / 0.45)
        } else {
            118. * (1. - (fade_t - 0.45) / 0.55)
        }
        .round() as u16;

        for x in 0..width {
            let idx = (y * width + x) * 4;
            for channel in &mut data[idx..idx + 4] {
                *channel = ((u16::from(*channel) * mask_a + 127) / 255) as u8;
            }

            let dx = x as f32 + 0.5 - 153.;
            let dy = y as f32 + 0.5 - 161.;
            let glow_t = ((dx * dx + dy * dy).sqrt() / 149.).clamp(0., 1.);
            let glow = if glow_t <= 0.64 {
                let k = glow_t / 0.64;
                [0, 1, 2, 3].map(|i| (s0[i] + (s1[i] - s0[i]) * k).round() as u8)
            } else {
                let k = (glow_t - 0.64) / 0.36;
                [0, 1, 2, 3].map(|i| (s1[i] * (1. - k)).round() as u8)
            };

            let inv_da = 255 - u16::from(data[idx + 3]);
            for i in 0..4 {
                let dst = u16::from(data[idx + i]);
                let src = u16::from(glow[i]);
                data[idx + i] = (dst + (src * inv_da + 127) / 255).min(255) as u8;
            }
        }
    }

    portrait
}

fn portrait_handle(portrait: &crate::account::skin::Bitmap) -> Handle {
    let mut rgba = Vec::with_capacity(portrait.data().len());
    for pixel in portrait.data().as_chunks::<4>().0 {
        let a = u16::from(pixel[3]);
        let unpremultiply = |c: u8| {
            (u16::from(c) * 255 + a / 2)
                .checked_div(a)
                .unwrap_or(0)
                .min(255) as u8
        };
        rgba.extend([
            unpremultiply(pixel[0]),
            unpremultiply(pixel[1]),
            unpremultiply(pixel[2]),
            pixel[3],
        ]);
    }
    Handle::from_rgba(portrait.width(), portrait.height(), rgba)
}

/// A project icon decoded for the renderer; the bundled renderer has no
/// image codecs, so every encoded picture is decoded here instead.
pub(crate) fn project_icon(bytes: &[u8]) -> Option<Handle> {
    // Modrinth serves most icons as WebP and the rest as PNG.
    png_icon(bytes).or_else(|| {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(16 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader.decode().ok()?;
        let rgba = decoded.to_rgba8();
        Some(Handle::from_rgba(
            rgba.width(),
            rgba.height(),
            rgba.into_raw(),
        ))
    })
}

fn png_icon(bytes: &[u8]) -> Option<Handle> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: 4 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    if reader.info().animation_control.is_some() {
        return None;
    }
    let mut decoded = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut decoded).ok()?;
    let samples = frame.color_type.samples();
    let mut rgba = Vec::with_capacity(frame.width as usize * frame.height as usize * 4);
    for pixel in decoded[..frame.buffer_size()].chunks_exact(samples) {
        match (frame.color_type, pixel) {
            (png::ColorType::Rgba, [r, g, b, a]) => rgba.extend([*r, *g, *b, *a]),
            (png::ColorType::Rgb, [r, g, b]) => rgba.extend([*r, *g, *b, 255]),
            (png::ColorType::Grayscale, [value]) => rgba.extend([*value, *value, *value, 255]),
            (png::ColorType::GrayscaleAlpha, [value, a]) => {
                rgba.extend([*value, *value, *value, *a])
            }
            _ => return None,
        }
    }
    Some(Handle::from_rgba(frame.width, frame.height, rgba))
}

#[cfg(test)]
mod tests {
    use super::{SvgIcon, halve, project_icon, round_corners, svg_source};

    #[test]
    fn project_icons_decode_png_and_webp_and_reject_junk() {
        let pixels = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ];
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 2, 2);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
        drop(writer);
        assert!(project_icon(&png).is_some());

        let mut webp = Vec::new();
        image_webp::WebPEncoder::new(&mut webp)
            .encode(&pixels, 2, 2, image_webp::ColorType::Rgba8)
            .unwrap();
        assert!(project_icon(&webp).is_some());

        assert!(project_icon(b"not an image").is_none());
    }

    #[test]
    fn bundled_svg_icons_parse_and_render_visible_pixels() {
        for kind in [
            SvgIcon::Play,
            SvgIcon::Download,
            SvgIcon::Loading,
            SvgIcon::Installing,
            SvgIcon::Starting,
            SvgIcon::Running,
            SvgIcon::Repair,
            SvgIcon::Update,
            SvgIcon::ChevronRight,
            SvgIcon::WindowMinimize,
            SvgIcon::WindowMaximize,
            SvgIcon::WindowRestore,
            SvgIcon::WindowClose,
        ] {
            let source = std::str::from_utf8(svg_source(kind)).expect("icon source is UTF-8");
            let tree = resvg::usvg::Tree::from_str(source, &resvg::usvg::Options::default())
                .unwrap_or_else(|error| panic!("{kind:?} parses as SVG: {error}"));
            let scale = 24. / tree.size().width();
            let mut pixmap = resvg::tiny_skia::Pixmap::new(24, 24).expect("24x24 pixmap");
            resvg::render(
                &tree,
                resvg::tiny_skia::Transform::from_scale(scale, scale),
                &mut pixmap.as_mut(),
            );
            assert!(
                pixmap.pixels().iter().any(|pixel| pixel.alpha() > 0),
                "{kind:?} must render visible pixels"
            );
        }
    }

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

    #[test]
    fn rounded_cover_plane_cuts_only_the_four_corners() {
        // A flat opaque plane: the mask clears the corner tips, keeps the
        // centre and the middle of every edge opaque, and touches only alpha.
        let plane = [10u8, 20, 30, 255].repeat((320 * 180) as usize);
        let masked = round_corners(&plane);
        assert_eq!(masked.len(), plane.len());
        let alpha = |x: u32, y: u32| masked[((y * 320 + x) * 4 + 3) as usize];

        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(319, 0), 0);
        assert_eq!(alpha(0, 179), 0);
        assert_eq!(alpha(319, 179), 0);

        assert_eq!(alpha(160, 90), 255);
        assert_eq!(alpha(160, 0), 255);
        assert_eq!(alpha(0, 90), 255);
        assert_eq!(alpha(319, 90), 255);

        // The arc has a soft edge instead of a hard step.
        assert!(alpha(0, 13) > 0 && alpha(0, 13) < 255);

        // Colour channels are never rewritten, only alpha is.
        assert_eq!(&masked[..3], &[10u8, 20, 30][..]);
    }
}
