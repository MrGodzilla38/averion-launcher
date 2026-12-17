pub(crate) mod art;
mod home;
pub mod input;
mod pages;
mod profile;

use crate::{
    app::state::State,
    catalog::VERSIONS,
    message::{Control, Message, ModpackDialog, Page, VersionsTab},
    theme::*,
};
use iced::{
    Alignment, Background, ContentFit, Element, Fill, Font, Length,
    widget::{Space, button, column, container, image, mouse_area, row, scrollable, stack, text},
};

type View = Element<'static, Message>;
const BRAND_FONT: Font = Font {
    weight: iced::font::Weight::Bold,
    ..Font::with_name("Minecraft")
};
/// The Minecraft pixel font at its display weight, used for release identity
/// over artwork (the Home hero number and the Versions cards).
const MINECRAFT_FONT: Font = Font {
    weight: iced::font::Weight::Medium,
    ..Font::with_name("Minecraft")
};

/// How many family cards fit across one Versions row. Cards keep a stable
/// shape (about 256 px) and gain a column whenever the window can afford one,
/// so a maximised window spreads the gallery instead of stretching its cards.
pub fn version_columns(size: iced::Size) -> usize {
    const FAMILY_CARD: f32 = 256.;
    // Width left for the gallery: the window minus the sidebar and the page's
    // 16 px gutters, floored at the minimum client width.
    let content = (size.width - SIDEBAR_WIDTH as f32 - 32.).max(320.);
    let fit = (content + INSET as f32) / (FAMILY_CARD + INSET as f32);
    // Never more columns than there are families, or the row would end early
    // and leave a dead gap at the right edge of a very wide window.
    let families = crate::catalog::families().count().max(2);
    (fit.floor() as usize).clamp(2, families)
}

/// The Home hero band in logical pixels: full width beside the sidebar and
/// tall enough to leave room for everything the dashboard needs below it.
pub fn hero_size(size: iced::Size) -> (u32, u32) {
    let width = (size.width - SIDEBAR_WIDTH as f32).max(320.);
    let height = (size.height - home::LOWER_HEIGHT as f32).clamp(260., 640.);
    (width.round() as u32, height.round() as u32)
}

fn focus_ring(state: &State, id: Control) -> bool {
    state.focus == id && state.focus_visible
}

fn action(
    state: &State,
    id: Control,
    content: impl Into<View>,
    selected: bool,
) -> button::Button<'static, Message> {
    let focused = focus_ring(state, id);
    button(content)
        .padding([7, 9])
        .on_press(Message::Press(id))
        .style(move |_, status| control(selected, focused, status))
}

/// One sidebar destination, drawn as an inset pill so rows read as items
/// rather than full-width bands. The leading rail reserves the icon column in
/// every state, so glyphs never shift when a row becomes selected.
fn nav_item(state: &State, page: Page, height: u32) -> View {
    let selected = state.page == page;
    let focused = focus_ring(state, Control::Nav(page));
    let rail = container(
        container(Space::new())
            .width(NAV_RAIL)
            .height(Fill)
            .style(move |_| indicator(selected)),
    )
    .height(Fill)
    .padding(iced::Padding::new(0.).vertical(10.));
    let label = row![
        art::icon(page as usize, NAV_ICON, selected),
        text(page.label()).size(15)
    ]
    .spacing(NAV_GAP)
    .align_y(Alignment::Center);
    button(
        row![rail, label]
            .spacing(NAV_GAP)
            .height(Fill)
            .align_y(Alignment::Center),
    )
    .width(Fill)
    .height(height)
    .padding(0)
    .on_press(Message::Press(Control::Nav(page)))
    .style(move |_, status| nav(selected, focused, status))
    .into()
}
fn section_tag(label: &'static str) -> View {
    container(text(label).size(11).color(MUTED))
        .width(Fill)
        .padding(iced::Padding::new(0.).left(NAV_TAG_INDENT))
        .into()
}

/// A one-pixel divider inset to the pill edges instead of spanning the rail.
fn divider() -> View {
    container(separator())
        .padding(iced::Padding::new(0.).horizontal(NAV_INSET))
        .into()
}

fn separator() -> View {
    container(Space::new())
        .width(Fill)
        .height(1)
        .style(|_| rule())
        .into()
}

fn sidebar(state: &State) -> View {
    // Short windows drop the sidebar row height so the footer stays reachable.
    let dense = state.size.height < 680.;
    let (brand_height, row_height, footer_height, gap) = if dense {
        (48, NAV_ITEM_DENSE, 48, 6)
    } else {
        (HEADER_HEIGHT, NAV_ITEM_HEIGHT, 56, 10)
    };
    let brand = container(
        row![
            art::logo(if dense { 26 } else { 34 }),
            bold("AVERION", if dense { 16 } else { 19 }).font(BRAND_FONT)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Fill)
        .padding(iced::Padding::new(0.).left(NAV_COLUMN)),
    )
    .width(Fill)
    .height(brand_height);
    let primary: Vec<View> = Page::NAVIGATION[..4]
        .iter()
        .map(|page| nav_item(state, *page, row_height))
        .collect();
    let primary = column(primary)
        .spacing(6)
        .padding(iced::Padding::new(0.).horizontal(NAV_INSET));
    let secondary: Vec<View> = Page::NAVIGATION[4..]
        .iter()
        .map(|page| nav_item(state, *page, row_height))
        .collect();
    let secondary = column![section_tag("MORE"), column(secondary).spacing(6)]
        .spacing(6)
        .padding(iced::Padding::new(0.).horizontal(NAV_INSET));
    let footer = container(
        container(
            row![
                art::glyph(art::Glyph::Grass, if dense { 20 } else { 24 }),
                column![
                    bold("Averion Launcher", 14),
                    text(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .size(12)
                        .color(MUTED)
                ]
                .spacing(2)
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .height(Fill)
            .padding(iced::Padding::new(0.).left(NAV_TAG_INDENT)),
        )
        .width(Fill)
        .height(footer_height)
        .style(|_| surface(CARD, EDGE, RADIUS)),
    )
    .width(Fill)
    .padding(iced::Padding::new(0.).horizontal(NAV_INSET));
    let layout = column![brand, primary, divider(), secondary]
        .push(Space::new().height(Fill))
        .push(divider())
        .push(footer)
        .spacing(gap);
    container(layout)
        .width(SIDEBAR_WIDTH)
        .height(Fill)
        .style(|_| surface(PANEL, EDGE, 0.))
        .into()
}

/// Title-bar control: a square hit target with a small vector glyph, so the
/// cluster reads as window chrome rather than page content.
///
/// iced places a button's content at the padding offset instead of centring it,
/// so the glyph is centred by a filling container.
fn window_button(state: &State, id: Control, icon: art::SvgIcon, close: bool) -> View {
    let focused = focus_ring(state, id);
    let glyph = container(art::svg_icon(icon, WINDOW_GLYPH, TEXT))
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center);
    button(glyph)
        .width(WINDOW_BUTTON)
        .height(WINDOW_BUTTON)
        .padding(0)
        .on_press(Message::Press(id))
        .style(move |_, status| window_button_style(close, focused, status))
        .into()
}

fn header(state: &State) -> View {
    let controls = row![
        window_button(
            state,
            Control::WindowMinimize,
            art::SvgIcon::WindowMinimize,
            false
        ),
        window_button(
            state,
            Control::WindowMaximize,
            if state.maximized {
                art::SvgIcon::WindowRestore
            } else {
                art::SvgIcon::WindowMaximize
            },
            false
        ),
        window_button(state, Control::WindowClose, art::SvgIcon::WindowClose, true),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let leading: View = match state.page {
        Page::Accounts => bold("Profile", 20).into(),
        Page::Versions => bold("Versions", 20).into(),
        Page::Mods => bold("Mods", 20).into(),
        Page::Settings => bold("Settings", 20).into(),
        Page::News => bold("News", 20).into(),
        _ => Space::new().into(),
    };
    let content = row![leading, Space::new().width(Fill), controls]
        .spacing(8)
        .align_y(Alignment::Center)
        .height(Fill)
        .padding(iced::Padding::new(0.).right(12).left(18));
    let shade = iced::gradient::Linear::new(iced::Degrees(0.))
        .add_stop(0., BASE.scale_alpha(0.42))
        .add_stop(0.5, BASE.scale_alpha(0.20))
        .add_stop(1., BASE.scale_alpha(0.));
    // Presses on the buttons are captured first, so the rest drags the window.
    let draggable =
        mouse_area(
            container(content)
                .width(Fill)
                .height(Fill)
                .style(move |_| container::Style {
                    background: Some(shade.into()),
                    ..Default::default()
                }),
        )
        .on_press(Message::DragWindow);
    container(draggable)
        .width(Fill)
        .height(HEADER_HEIGHT)
        .into()
}

pub fn shell(state: &State, arrival: f32, hero: Option<image::Handle>) -> View {
    let page = if state.page == Page::Home {
        home::view(state, hero)
    } else {
        pages::view(state)
    };
    let body: View = scrollable(container(page).width(Fill))
        .id("body")
        .width(Fill)
        .height(Fill)
        .into();
    // Page changes fade up from the window colour instead of cutting.
    let body = if arrival < 1. {
        let fade = container(Space::new().width(Fill).height(Fill))
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(BASE.scale_alpha(1. - arrival))),
                ..Default::default()
            });
        stack![body, fade].width(Fill).height(Fill).into()
    } else {
        body
    };
    let content: View = if state.page == Page::Home {
        stack![body, header(state)].width(Fill).height(Fill).into()
    } else {
        column![header(state), body].width(Fill).height(Fill).into()
    };
    let main = row![sidebar(state), content].width(Fill).height(Fill);
    let mut layers = stack![main];
    if let Some(family) = state.version_family {
        layers = layers.push(pages::version_popup(state, family));
    }
    if state.account_menu_open {
        layers = layers.push(profile::account_menu(state));
    }
    if state.page == Page::Versions
        && let Some(dialog) = state.modpack_dialog
    {
        layers = layers.push(pages::modpack_popup(state, dialog));
    }
    if state.page == Page::Mods && state.profile_chooser {
        layers = layers.push(pages::profile_popup(state));
    }
    // The creation detail flows each open as a centred dialog over the page,
    // in the order the menu can start them.
    if state.page == Page::Accounts {
        if state.offline_form_open {
            layers = layers.push(profile::offline_popup(state));
        }
        if let Some(device) = &state.device_code {
            layers = layers.push(profile::device_popup(state, device));
        }
        if state.live_sign_in_open {
            layers = layers.push(profile::live_popup(state));
        }
    }
    layers.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(width: f32) -> usize {
        version_columns(iced::Size::new(width, 720.))
    }

    #[test]
    fn version_columns_follow_the_window_width_up_to_the_family_count() {
        let families = crate::catalog::families().count().max(2);
        // The minimum client width keeps the compact two-column row.
        assert_eq!(columns(640.), 2);
        // The opening size keeps the three columns it had before the gallery
        // became full width.
        assert_eq!(columns(1120.), 3);
        // Wider windows gain columns, but never past the number of cards, so
        // a very wide row cannot end early and leave a dead gap at the right.
        assert!(columns(1920.) > columns(1120.));
        assert!(columns(3840.) <= families);
        // Widening the window never removes a column.
        let mut previous = 0;
        for width in (640..=3840).step_by(80) {
            let now = columns(width as f32);
            assert!(now >= previous, "columns shrank at {width} px");
            previous = now;
        }
    }
}
