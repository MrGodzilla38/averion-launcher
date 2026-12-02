use iced::{
    Background, Border, Color, Font, Theme, color, font,
    theme::Palette,
    widget::{button, container, text},
};

pub const BASE: Color = color!(0x0d1522);
pub const PANEL: Color = color!(0x121d2c);
pub const CARD: Color = color!(0x182336);
pub const HOVER: Color = color!(0x22314a);
pub const SELECTED: Color = color!(0x1d2d46);
pub const EDGE: Color = color!(0x26364b);
pub const BLUE: Color = color!(0x2678f5);
pub const PRIMARY_HOVER: Color = color!(0x4b8ef7);
pub const PRIMARY_PRESSED: Color = color!(0x1f66d6);
pub const CYAN: Color = color!(0x67def2);
pub const TEXT: Color = color!(0xf1f4f9);
pub const SUB: Color = color!(0x9aa8bc);
pub const MUTED: Color = color!(0x738198);
pub const SUCCESS: Color = color!(0x82dea9);
pub const WARNING: Color = color!(0xf2c475);
pub const DANGER: Color = color!(0xff9b9b);
/// Title-bar close fill on hover and press. Solid and deeper than the pastel
/// `DANGER`, which stays reserved for status text on dark surfaces.
pub const CLOSE_HOVER: Color = color!(0xd83b3b);
pub const CLOSE_PRESSED: Color = color!(0xb02e30);
pub const INSET: u32 = 16;
pub const RADIUS: f32 = 8.0;
pub const SIDEBAR_WIDTH: u32 = 212;
pub const HEADER_HEIGHT: u32 = 80;
/// Square window-control button and the vector glyph inside it.
pub const WINDOW_BUTTON: u32 = 40;
pub const WINDOW_GLYPH: u32 = 18;
pub const NAV_INSET: u32 = 12;
pub const NAV_RAIL: u32 = 3;
pub const NAV_GAP: u32 = 12;
pub const NAV_ICON: u32 = 20;
pub const NAV_ITEM_HEIGHT: u32 = 44;
pub const NAV_ITEM_DENSE: u32 = 36;
pub const NAV_COLUMN: u32 = NAV_INSET + NAV_RAIL + NAV_GAP;
pub const NAV_TAG_INDENT: u32 = NAV_RAIL + NAV_GAP;

pub fn dark() -> Theme {
    Theme::custom(
        "Averion",
        Palette {
            background: BASE,
            text: TEXT,
            primary: BLUE,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
    )
}

pub fn bold(label: impl text::IntoFragment<'static>, size: u32) -> text::Text<'static> {
    text(label).size(size).font(Font {
        weight: font::Weight::Bold,
        ..Font::DEFAULT
    })
}

pub fn surface(fill: Color, edge: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: edge,
            width: 1.,
            radius: radius.into(),
        },
        text_color: Some(TEXT),
        ..Default::default()
    }
}

/// One-pixel separator used between panels and inside the sidebar.
pub fn rule() -> container::Style {
    container::Style {
        background: Some(Background::Color(EDGE)),
        ..Default::default()
    }
}

pub fn control(selected: bool, focused: bool, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered => HOVER,
        button::Status::Pressed => SELECTED,
        _ if selected => SELECTED,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(fill.into()),
        text_color: TEXT,
        border: Border {
            color: if focused {
                CYAN
            } else if selected {
                BLUE
            } else {
                Color::TRANSPARENT
            },
            width: if focused {
                2.
            } else if selected {
                1.
            } else {
                0.
            },
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

/// Sidebar destinations: a quiet pill at rest that lifts on hover, and a tinted
/// surface with a bright label on the current page.
pub fn nav(selected: bool, focused: bool, status: button::Status) -> button::Style {
    let hovered = status == button::Status::Hovered;
    let fill = match status {
        button::Status::Hovered if !selected => HOVER,
        button::Status::Pressed => {
            if selected {
                SELECTED
            } else {
                CARD
            }
        }
        _ if selected => SELECTED,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(fill.into()),
        text_color: if selected || hovered { TEXT } else { SUB },
        border: Border {
            color: if focused { CYAN } else { Color::TRANSPARENT },
            width: if focused { 2. } else { 0. },
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

/// Header window controls: transparent at rest, a rounded surface on hover and
/// press, and a solid red fill while the close action is held.
pub fn window_button_style(close: bool, focused: bool, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered if close => CLOSE_HOVER,
        button::Status::Pressed if close => CLOSE_PRESSED,
        button::Status::Hovered => HOVER,
        button::Status::Pressed => SELECTED,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(fill.into()),
        text_color: TEXT,
        border: Border {
            color: if focused { CYAN } else { Color::TRANSPARENT },
            width: if focused { 2. } else { 0. },
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

/// The narrow blue rail marking the selected sidebar row.
pub fn indicator(on: bool) -> container::Style {
    container::Style {
        background: on.then_some(Background::Color(BLUE)),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::button;

    #[test]
    fn nav_marks_the_current_page_and_stays_quiet_elsewhere() {
        let resting = nav(false, false, button::Status::Active);
        assert_eq!(
            resting.background,
            Some(Background::Color(Color::TRANSPARENT))
        );
        assert_eq!(resting.text_color, SUB);

        let current = nav(true, false, button::Status::Active);
        assert_eq!(current.background, Some(Background::Color(SELECTED)));
        assert_eq!(current.text_color, TEXT);
    }

    #[test]
    fn nav_hover_and_press_are_distinct_and_brighten_the_label() {
        let hovered = nav(false, false, button::Status::Hovered);
        assert_eq!(hovered.background, Some(Background::Color(HOVER)));
        assert_eq!(hovered.text_color, TEXT);

        let pressed = nav(false, false, button::Status::Pressed);
        assert_eq!(pressed.background, Some(Background::Color(CARD)));

        let selected_pressed = nav(true, false, button::Status::Pressed);
        assert_eq!(
            selected_pressed.background,
            Some(Background::Color(SELECTED))
        );
    }

    #[test]
    fn nav_keeps_the_keyboard_focus_ring_visible_in_every_state() {
        for status in [
            button::Status::Active,
            button::Status::Hovered,
            button::Status::Pressed,
        ] {
            for selected in [false, true] {
                let style = nav(selected, true, status);
                assert_eq!(style.border.color, CYAN);
                assert_eq!(style.border.width, 2.);
            }
        }
    }
}
