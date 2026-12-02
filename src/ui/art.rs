pub(crate) mod skin;

use iced::{
    ContentFit,
    widget::{Image, image::Handle, svg},
};
use std::sync::OnceLock;

pub struct Art {
    pub card: Handle,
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
                pixels,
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

pub(super) fn navigation_portrait(skin: Option<&skin::Portraits>, size: u32) -> Image {
    Image::new(portraits(skin).navigation.clone())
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
    Minimize,
    Maximize,
    Restore,
    Close,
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
    static WINDOW: OnceLock<Vec<Handle>> = OnceLock::new();
    let handle = match kind {
        Glyph::Grass => GRASS.get_or_init(|| pixel_icon(GRASS_BLOCK, grass_ink)),
        Glyph::Java => JAVA.get_or_init(|| pixel_icon(JAVA_CUP, flat_ink([0x9a, 0xa8, 0xbc, 255]))),
        Glyph::Tag => TAG.get_or_init(|| pixel_icon(FABRIC_TAG, flat_ink([0xff, 0xff, 0xff, 255]))),
        Glyph::Chevron => {
            CHEVRON_GLYPH.get_or_init(|| pixel_icon(CHEVRON, flat_ink([0xff, 0xff, 0xff, 255])))
        }
        Glyph::Minimize | Glyph::Maximize | Glyph::Restore | Glyph::Close => {
            let window = WINDOW.get_or_init(|| {
                [MINIMIZE, MAXIMIZE, RESTORE, CLOSE]
                    .iter()
                    .map(|rows| pixel_icon(rows, flat_ink([0xf1, 0xf4, 0xf9, 255])))
                    .collect()
            });
            let index = match kind {
                Glyph::Minimize => 0,
                Glyph::Maximize => 1,
                Glyph::Restore => 2,
                _ => 3,
            };
            &window[index]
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

const MINIMIZE: &[&str; 16] = &[
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "...##########...",
    "...##########...",
    "................",
    "................",
    "................",
];

const MAXIMIZE: &[&str; 16] = &[
    "................",
    "..############..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..#..........#..",
    "..############..",
    "................",
    "................",
    "................",
];

/// Two overlapping window outlines: the standard "restore" glyph.
const RESTORE: &[&str; 16] = &[
    "................",
    ".....##########.",
    ".....#........#.",
    ".....#........#.",
    ".....#........#.",
    ".##########...#.",
    ".#........#...#.",
    ".#........#...#.",
    ".#........#...#.",
    ".#........#...#.",
    ".#........#####.",
    ".#........#.....",
    ".#........#.....",
    ".#........#.....",
    ".##########.....",
    "................",
];

const CLOSE: &[&str; 16] = &[
    "................",
    "................",
    "................",
    "...##......##...",
    "....##....##....",
    ".....##..##.....",
    "......####......",
    ".......##.......",
    "......####......",
    ".....##..##.....",
    "....##....##....",
    "...##......##...",
    "..##........##..",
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
    use super::{SvgIcon, halve, svg_source};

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
        ] {
            let source = std::str::from_utf8(svg_source(kind)).expect("icon source is UTF-8");
            let tree = resvg::usvg::Tree::from_str(source, &resvg::usvg::Options::default())
                .unwrap_or_else(|error| panic!("{kind:?} parses as SVG: {error}"));
            let scale = 24. / tree.size().width();
            let mut pixmap = tiny_skia::Pixmap::new(24, 24).expect("24x24 pixmap");
            resvg::render(
                &tree,
                tiny_skia::Transform::from_scale(scale, scale),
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
}
