//! The Accounts page: the gallery of saved profiles and the dialogs that
//! create new ones, laid out directly on the window background.

use super::*;
use crate::{account::microsoft::Error as MsError, app::state::MICROSOFT_SIGN_IN_ENABLED};
use iced::widget::{column, opaque, text_input};

/// Gallery tile geometry. Every saved account uses the same box so the row
/// reads as one set, whatever the name length or the skin behind it.
const TILE: u32 = 176;
const TILE_HEIGHT: u32 = 168;
const BUST: u32 = 96;
/// Width of the dialogs that open over the Accounts page. It fits the 640px
/// minimum window width with room for the centring padding.
const DIALOG: u32 = 440;

pub(super) fn view(state: &State) -> View {
    let mut content = column![create_account(state)].spacing(16);

    if !MICROSOFT_SIGN_IN_ENABLED {
        content = content.push(text("Temporarily disabled").size(14).color(SUB));
    } else if matches!(state.microsoft_client_id, Err(MsError::InvalidClientId))
        && state.account_status.is_empty()
    {
        content = content.push(
            text("AVERION_MICROSOFT_CLIENT_ID is invalid. Clear it for default sign-in or supply a valid UUID.")
                .size(14)
                .color(SUB),
        );
    }

    // The browser sign-in has no dialog of its own, so the page keeps its
    // own cancel button; while a dialog is open the dialog owns the cancel
    // and the status line instead.
    if state.sign_in_cancellable && state.device_code.is_none() {
        content = content.push(
            action(
                state,
                Control::CancelMicrosoftSignIn,
                text("Cancel sign-in"),
                false,
            )
            .height(44),
        );
    }
    if !state.account_status.is_empty() && !dialog_open(state) {
        content = content.push(text(state.account_status.clone()).size(14).color(MUTED));
    }
    content = content.push(separator());
    content = content.push(gallery(state));

    container(content)
        .max_width(940)
        .padding([24, 16])
        .center_x(Fill)
        .into()
}

/// True while a dialog covers the page, so the page stops repeating what the
/// dialog already says and the Create account button cannot open the menu from
/// underneath it.
fn dialog_open(state: &State) -> bool {
    state.offline_form_open || state.live_sign_in_open || state.device_code.is_some()
}

/// The one entry point for both creation flows. The menu it opens is a
/// shell-level overlay, so the button only has to own the press.
fn create_account(state: &State) -> View {
    action(
        state,
        Control::CreateAccount,
        text("Create account"),
        state.account_menu_open,
    )
    .height(44)
    .on_press_maybe((!dialog_open(state)).then_some(Message::Press(Control::CreateAccount)))
    .into()
}

/// A dialog centred over the Accounts page. `close` lets the backdrop dismiss
/// it the way Escape does; a sign-in dialog passes `None` so a stray click
/// cannot cancel a sign-in that is already running. `opaque` swallows the press
/// either way, so the page behind stays inert.
fn dialog(content: View, close: Option<Control>) -> View {
    let backdrop =
        mouse_area(container(Space::new().width(Fill).height(Fill)).style(|_| {
            container::Style::default().background(iced::Color::BLACK.scale_alpha(0.65))
        }));
    let backdrop: View = match close {
        Some(control) => opaque(backdrop.on_press(Message::Press(control))),
        None => opaque(backdrop),
    };
    let panel = container(content)
        .width(DIALOG)
        .padding(20)
        .style(|_| surface(PANEL, EDGE, 12.));
    stack![backdrop, container(opaque(panel)).center(Fill).padding(16)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The offline username dialog opened by the Offline profile menu entry.
pub(super) fn offline_popup(state: &State) -> View {
    let ready = state.home_action_enabled();
    let mut input = text_input("Enter a Minecraft username", &state.account_input)
        .id("offline-name")
        .padding(12)
        .width(Fill);
    if ready {
        input = input
            .on_input(Message::OfflineNameChanged)
            .on_submit(Message::Press(Control::SaveOffline));
    }
    let save = action(
        state,
        Control::SaveOffline,
        text("Save offline profile"),
        true,
    )
    .height(44)
    .on_press_maybe(ready.then_some(Message::Press(Control::SaveOffline)));
    let cancel = action(state, Control::CloseOfflineForm, text("Cancel"), false).height(44);
    let mut content = column![
        bold("Offline username", 16),
        input,
        text("Use 3–16 letters, numbers, or underscores.")
            .size(14)
            .color(SUB),
    ]
    .spacing(8)
    .width(Fill);
    if !state.account_status.is_empty() {
        content = content.push(text(state.account_status.clone()).size(14).color(MUTED));
    }
    content = content.push(row![save, cancel].spacing(8).wrap());
    dialog(content.into(), Some(Control::CloseOfflineForm))
}

/// The paste-the-redirect dialog for the system-browser flow that runs without
/// a registered client id.
pub(super) fn live_popup(state: &State) -> View {
    let ready = state.home_action_enabled();
    let mut input = text_input("Paste redirected URL or code", &state.live_redirect_input)
        .id("live-redirect-input")
        .padding(12)
        .width(Fill);
    if ready {
        input = input
            .on_input(Message::LiveRedirectChanged)
            .on_submit(Message::Press(Control::CompleteLiveSignIn));
    }
    let complete = action(
        state,
        Control::CompleteLiveSignIn,
        text("Complete sign-in"),
        true,
    )
    .height(44);
    let open = action(
        state,
        Control::OpenLiveSignIn,
        text("Open login page"),
        false,
    )
    .height(44);
    let cancel = action(state, Control::CancelLiveSignIn, text("Cancel"), false).height(44);
    let mut content = column![
        bold("Microsoft sign-in", 16),
        text("Sign in in your browser, then copy the final address bar URL (oauth20_desktop.srf?code=...) and paste it below:")
            .size(14)
            .color(SUB),
        input,
    ]
    .spacing(8)
    .width(Fill);
    if !state.account_status.is_empty() {
        content = content.push(text(state.account_status.clone()).size(14).color(MUTED));
    }
    content = content.push(row![complete, open, cancel].spacing(8).wrap());
    dialog(content.into(), None)
}

/// The device-code dialog: the code, where to enter it, and the actions the
/// flow needs while it waits for the browser.
pub(super) fn device_popup(
    state: &State,
    device: &crate::account::microsoft::DeviceCodeInfo,
) -> View {
    let verify = action(
        state,
        Control::OpenDeviceVerification,
        text("Open verification page"),
        true,
    )
    .height(44);
    let copy = action(state, Control::CopyDeviceCode, text("Copy code"), false).height(44);
    let cancel = action(
        state,
        Control::CancelMicrosoftSignIn,
        text("Cancel sign-in"),
        false,
    )
    .height(44);
    let mut content = column![
        bold("Microsoft device code", 16),
        text("Open the verification page in your browser and enter this code:")
            .size(14)
            .color(SUB),
        bold(device.user_code.clone(), 24).color(CYAN),
        text(device.verification_uri.clone()).size(13).color(MUTED),
    ]
    .spacing(8)
    .width(Fill);
    if !state.account_status.is_empty() {
        content = content.push(text(state.account_status.clone()).size(14).color(MUTED));
    }
    content = content.push(row![verify, copy, cancel].spacing(8).wrap());
    dialog(content.into(), None)
}

/// Saved accounts side by side. Each tile selects its account; the corner
/// control removes it, so the two actions never share a hit target.
fn gallery(state: &State) -> View {
    let heading = bold("Saved accounts", 18);
    if state.accounts.entries.is_empty() {
        return column![
            heading,
            text("No saved accounts yet. Use Create account to add one.")
                .size(15)
                .color(SUB),
        ]
        .spacing(8)
        .into();
    }
    let tiles: Vec<View> = (0..state.accounts.entries.len())
        .map(|index| tile(state, index))
        .collect();
    column![heading, row(tiles).spacing(12).wrap()]
        .spacing(10)
        .into()
}

fn tile(state: &State, index: usize) -> View {
    let account = &state.accounts.entries[index];
    let active = state.accounts.is_active(index);
    let name = account.name().to_owned();
    let mut kind = row![text(account.auth().label()).size(13).color(SUB)]
        .spacing(6)
        .align_y(Alignment::Center);
    if active {
        kind = kind.push(text("Active").size(13).color(CYAN));
    }
    let body: View = container(
        column![
            art::portrait(state.skin.portrait(&name), BUST),
            bold(name, 15),
            kind,
        ]
        .spacing(8)
        .align_x(Alignment::Center)
        .width(Fill),
    )
    .padding([10, 12])
    .width(Fill)
    .height(Fill)
    .into();

    let remove = Control::RemoveAccount(index);
    let close = {
        let focused = state.focus == remove;
        // iced pins button content at the padding offset, so the glyph is
        // centred by a filling container like the window controls are.
        button(
            container(text("×").size(16).color(SUB))
                .width(Fill)
                .height(Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(22)
        .height(22)
        .padding(0)
        .on_press_maybe(
            state
                .home_action_enabled()
                .then_some(Message::Press(remove)),
        )
        .style(move |_, status| {
            let mut style = control(false, focused, status);
            if status == button::Status::Active {
                style.background = Some(CARD.into());
                style.border.color = EDGE;
                style.border.width = 1.;
            }
            style.border.radius = 11.0.into();
            style
        })
    };

    let base: View = if active {
        // The active account is already chosen, so its tile is not a control.
        container(body)
            .width(TILE)
            .height(TILE_HEIGHT)
            .style(|_| surface(SELECTED, BLUE, RADIUS))
            .into()
    } else {
        let select = Control::SelectAccount(index);
        let focused = state.focus == select;
        button(body)
            .width(TILE)
            .height(TILE_HEIGHT)
            .padding(0)
            .on_press_maybe(
                state
                    .home_action_enabled()
                    .then_some(Message::Press(select)),
            )
            .style(move |_, status| tile_style(focused, status))
            .into()
    };

    stack![
        base,
        container(close)
            .width(Fill)
            .height(Fill)
            .padding(iced::Padding::new(0.).right(6).top(6))
            .align_x(Alignment::End)
            .align_y(Alignment::Start)
    ]
    .into()
}

/// A tile at rest reads as a card, lifts on hover and shows the cyan keyboard
/// ring when it holds focus.
fn tile_style(focused: bool, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered => HOVER,
        button::Status::Pressed => SELECTED,
        button::Status::Disabled => PANEL,
        button::Status::Active => CARD,
    };
    button::Style {
        background: Some(fill.into()),
        text_color: if status == button::Status::Disabled {
            MUTED
        } else {
            TEXT
        },
        border: iced::Border {
            color: if focused { CYAN } else { EDGE },
            width: if focused { 2. } else { 1. },
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

/// The Create account menu, pushed by the shell so it can dim the page behind
/// it the way the version family popup does. It opens under the button, at the
/// left edge of the centred Accounts column.
pub(super) fn account_menu(state: &State) -> View {
    let mut items = column![].spacing(4);
    if MICROSOFT_SIGN_IN_ENABLED {
        items = items.push(
            action(
                state,
                Control::MicrosoftSignIn,
                text("Sign in with Microsoft"),
                false,
            )
            .width(Fill)
            .height(40),
        );
        if state.microsoft_client_id.is_ok() {
            items = items.push(
                action(
                    state,
                    Control::MicrosoftDeviceSignIn,
                    text("Sign in with code"),
                    false,
                )
                .width(Fill)
                .height(40),
            );
        }
    } else {
        items = items.push(text("Temporarily disabled").size(13).color(SUB));
    }
    items = items.push(
        action(
            state,
            Control::OfflineProfile,
            text("Offline profile"),
            false,
        )
        .width(Fill)
        .height(40),
    );
    items = items.push(separator());
    items = items.push(
        action(state, Control::CloseAccountMenu, text("Cancel"), false)
            .width(Fill)
            .height(40),
    );

    let panel = container(items)
        .width(260)
        .padding(8)
        .style(|_| surface(PANEL, EDGE, 12.));
    let backdrop =
        mouse_area(container(Space::new().width(Fill).height(Fill)).style(|_| {
            container::Style::default().background(iced::Color::BLACK.scale_alpha(0.65))
        }))
        .on_press(Message::Press(Control::CloseAccountMenu));

    stack![
        opaque(backdrop),
        container(opaque(panel))
            .width(Fill)
            .height(Fill)
            .padding(anchor(state))
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Left edge of the centred Accounts column plus the space above the menu, so
/// the panel lands directly beneath the Create account button.
fn anchor(state: &State) -> iced::Padding {
    let body = (state.size.width - SIDEBAR_WIDTH as f32).max(320.);
    let left = SIDEBAR_WIDTH as f32 + (body - body.min(940.)) / 2. + 16.;
    // Header, page padding, the Create account button and its spacing.
    let top = HEADER_HEIGHT as f32 + 24. + 44. + 16.;
    iced::Padding::new(0.).left(left).top(top)
}
