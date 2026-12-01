pub(crate) mod art;
mod home;
pub mod input;
mod pages;
mod profile;

use crate::{
    app::state::State,
    catalog::VERSIONS,
    message::{Control, Message, Page},
    theme::*,
};
use iced::{
    Alignment, Background, ContentFit, Element, Fill, Length,
    widget::{Space, button, column, container, image, mouse_area, row, scrollable, stack, text},
};

type View = Element<'static, Message>;

pub fn version_columns(compact: bool) -> usize {
    if compact { 2 } else { 3 }
}

/// The Home hero band in logical pixels: full width beside the sidebar and
/// tall enough to leave room for everything the dashboard needs below it.
pub fn hero_size(size: iced::Size) -> (u32, u32) {
    let width = (size.width - SIDEBAR_WIDTH as f32).max(320.);
    let height = (size.height - HEADER_HEIGHT as f32 - home::LOWER_HEIGHT as f32).clamp(260., 560.);
    (width.round() as u32, height.round() as u32)
}

fn action(
    state: &State,
    id: Control,
    content: impl Into<View>,
    selected: bool,
) -> button::Button<'static, Message> {
    let focused = state.focus == id;
    button(content)
        .padding([7, 9])
        .on_press(Message::Press(id))
        .style(move |_, status| control(selected, focused, status))
}

fn nav_item(state: &State, page: Page, height: u32) -> View {
    let selected = state.page == page;
    let focused = state.focus == Control::Nav(page);
    let indicator = container(Space::new())
        .width(3)
        .height(Fill)
        .style(move |_| indicator(selected));
    let label = row![
        art::icon(page as usize, 22, selected),
        text(page.label()).size(15)
    ]
    .spacing(13)
    .align_y(Alignment::Center);
    button(
        row![indicator, label]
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
        (48, 40, 48, 6)
    } else {
        (HEADER_HEIGHT, 60, 74, 10)
    };
    let brand = container(
        row![
            art::logo(if dense { 26 } else { 34 }),
            bold("AVERION", if dense { 16 } else { 19 })
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Fill)
        .padding(iced::Padding::new(0.).left(36)),
    )
    .width(Fill)
    .height(brand_height);
    let primary: Vec<View> = Page::NAVIGATION[..4]
        .iter()
        .map(|page| nav_item(state, *page, row_height))
        .collect();
    let secondary: Vec<View> = Page::NAVIGATION[4..]
        .iter()
        .map(|page| nav_item(state, *page, row_height))
        .collect();
    let footer = container(
        row![
            art::glyph(art::Glyph::Grass, if dense { 20 } else { 26 }),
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
        .padding(iced::Padding::new(0.).left(20)),
    )
    .width(Fill)
    .height(footer_height);
    let layout = column![
        brand,
        column(primary).spacing(2),
        separator(),
        column(secondary).spacing(2)
    ]
    .push(Space::new().height(Fill))
    .push(separator())
    .push(footer)
    .spacing(gap);
    container(layout)
        .width(SIDEBAR_WIDTH)
        .height(Fill)
        .style(|_| surface(PANEL, EDGE, 0.))
        .into()
}

fn window_button(state: &State, id: Control, glyph: art::Glyph, close: bool) -> View {
    let focused = state.focus == id;
    button(art::glyph(glyph, 16))
        .width(40)
        .height(34)
        .padding(0)
        .on_press(Message::Press(id))
        .style(move |_, status| window_button_style(close, focused, status))
        .into()
}

fn header(state: &State) -> View {
    let account = state.accounts.active();
    let nickname = account.map_or("Profile", crate::account::Account::name);
    let auth = account.map_or("Signed out", |account| account.auth().label());
    let profile = action(
        state,
        Control::Profile,
        row![
            art::navigation_portrait(state.skin.portraits(), 34),
            column![
                bold(nickname.to_owned(), 15),
                text(auth).size(12).color(SUB)
            ]
            .spacing(2),
            art::glyph(art::Glyph::Chevron, 12)
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        false,
    )
    .padding([8, 12]);
    let controls = row![
        window_button(state, Control::WindowMinimize, art::Glyph::Minimize, false),
        window_button(
            state,
            Control::WindowMaximize,
            if state.maximized {
                art::Glyph::Restore
            } else {
                art::Glyph::Maximize
            },
            false
        ),
        window_button(state, Control::WindowClose, art::Glyph::Close, true),
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    let content = row![profile, Space::new().width(Fill), controls]
        .spacing(14)
        .align_y(Alignment::Center)
        .height(Fill)
        .padding(iced::Padding::new(0.).right(14).left(18));
    // Presses on the buttons are captured first, so the rest drags the window.
    let draggable = mouse_area(
        container(content)
            .width(Fill)
            .height(Fill)
            .style(|_| surface(HEADER, EDGE, 0.)),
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
    let main = row![
        sidebar(state),
        column![header(state), body].width(Fill).height(Fill)
    ]
    .width(Fill)
    .height(Fill);
    let mut layers = stack![main];
    if let Some(family) = state.version_family {
        layers = layers.push(pages::version_popup(state, family));
    }
    layers.into()
}
