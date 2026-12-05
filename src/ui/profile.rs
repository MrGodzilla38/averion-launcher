use super::*;
use crate::{account::microsoft::Error as MsError, app::state::MICROSOFT_SIGN_IN_ENABLED};
use iced::widget::{column, text_input};

pub(super) fn view(state: &State) -> View {
    let ready = state.home_action_enabled();
    let compact = state.compact;
    let mut microsoft = column![].spacing(8);

    if state.sign_in_cancellable {
        microsoft = microsoft.push(
            action(
                state,
                Control::CancelMicrosoftSignIn,
                text("Cancel sign-in"),
                false,
            )
            .height(44),
        );
    } else if !state.live_sign_in_open {
        let browser_sign_in = action(
            state,
            Control::MicrosoftSignIn,
            text("Sign in with Microsoft"),
            true,
        )
        .height(44);
        let device_sign_in = action(
            state,
            Control::MicrosoftDeviceSignIn,
            text("Sign in with code"),
            false,
        )
        .height(44);

        let buttons: View = if MICROSOFT_SIGN_IN_ENABLED {
            if state.microsoft_client_id.is_ok() {
                if compact {
                    column![browser_sign_in, device_sign_in].spacing(8).into()
                } else {
                    row![browser_sign_in, device_sign_in].spacing(8).into()
                }
            } else {
                browser_sign_in.into()
            }
        } else {
            browser_sign_in
                .on_press_maybe(None)
                .style(|_, status| {
                    let mut style = control(true, false, status);
                    style.background = Some(PANEL.into());
                    style.border.color = EDGE;
                    style.text_color = SUB;
                    style
                })
                .into()
        };
        microsoft = microsoft.push(buttons);
    }

    if !MICROSOFT_SIGN_IN_ENABLED {
        microsoft = microsoft.push(text("Temporarily disabled").size(14).color(SUB));
    } else if matches!(state.microsoft_client_id, Err(MsError::InvalidClientId))
        && state.account_status.is_empty()
    {
        microsoft = microsoft.push(
            text("AVERION_MICROSOFT_CLIENT_ID is invalid. Clear it for default sign-in or supply a valid UUID.")
                .size(14)
                .color(SUB),
        );
    }

    let mut content = column![bold("Profile", 34), microsoft].spacing(16);
    if state.live_sign_in_open && !state.sign_in_cancellable {
        let mut live_input = text_input("Paste redirected URL or code", &state.live_redirect_input)
            .id("live-redirect-input")
            .padding(12)
            .width(Length::Fill);
        if ready {
            live_input = live_input
                .on_input(Message::LiveRedirectChanged)
                .on_submit(Message::Press(Control::CompleteLiveSignIn));
        }
        let buttons: View = if compact {
            column![
                action(
                    state,
                    Control::CompleteLiveSignIn,
                    text("Complete sign-in"),
                    true,
                )
                .height(44),
                action(
                    state,
                    Control::OpenLiveSignIn,
                    text("Open login page"),
                    false,
                )
                .height(44),
                action(state, Control::CancelLiveSignIn, text("Cancel"), false).height(44),
            ]
            .spacing(8)
            .into()
        } else {
            row![
                action(
                    state,
                    Control::CompleteLiveSignIn,
                    text("Complete sign-in"),
                    true,
                )
                .height(44),
                action(
                    state,
                    Control::OpenLiveSignIn,
                    text("Open login page"),
                    false,
                )
                .height(44),
                action(state, Control::CancelLiveSignIn, text("Cancel"), false).height(44),
            ]
            .spacing(8)
            .into()
        };
        content = content.push(section(
            column![
                bold("Microsoft sign-in", 16),
                text("Sign in in your browser, then copy the final address bar URL (oauth20_desktop.srf?code=...) and paste it below:")
                    .size(14)
                    .color(SUB),
                live_input,
                buttons,
            ]
            .spacing(8),
        ));
    }
    if let Some(device) = &state.device_code {
        let actions: View = if compact {
            column![
                action(
                    state,
                    Control::OpenDeviceVerification,
                    text("Open verification page"),
                    true,
                )
                .height(44),
                action(state, Control::CopyDeviceCode, text("Copy code"), false).height(44),
            ]
            .spacing(8)
            .into()
        } else {
            row![
                action(
                    state,
                    Control::OpenDeviceVerification,
                    text("Open verification page"),
                    true,
                )
                .height(44),
                action(state, Control::CopyDeviceCode, text("Copy code"), false).height(44),
            ]
            .spacing(8)
            .into()
        };
        content = content.push(section(
            column![
                bold("Microsoft device code", 16),
                text("Open the verification page in your browser and enter this code:")
                    .size(14)
                    .color(SUB),
                bold(device.user_code.clone(), 24).color(CYAN),
                text(device.verification_uri.clone()).size(13).color(MUTED),
                actions,
            ]
            .spacing(8),
        ));
    }
    if !state.account_status.is_empty() {
        content = content.push(section(
            text(state.account_status.clone()).size(14).color(MUTED),
        ));
    }
    let mut saved = column![bold("Saved accounts", 18)].spacing(8);
    for (index, account) in state.accounts.entries.iter().enumerate() {
        let active = state.accounts.is_active(index);
        let select = Control::SelectAccount(index);
        let remove = Control::RemoveAccount(index);
        let mut item = row![
            column![
                bold(account.name().to_owned(), 16),
                text(if active {
                    format!("{} · Active", account.auth().label())
                } else {
                    account.auth().label().into()
                })
                .size(14)
                .color(if active { CYAN } else { SUB })
            ]
            .spacing(3)
            .width(Fill),
        ]
        .align_y(Alignment::Center)
        .spacing(8);
        if !active {
            item = item.push(
                action(state, select, text("Use account"), false)
                    .height(44)
                    .on_press_maybe(ready.then_some(Message::Press(select))),
            );
        }
        saved = saved.push(section(
            item.push(
                action(state, remove, text("Remove"), false)
                    .height(44)
                    .on_press_maybe(ready.then_some(Message::Press(remove))),
            ),
        ));
    }
    if !state.accounts.entries.is_empty() {
        content = content.push(saved);
    }

    let mut input = text_input("Enter a Minecraft username", &state.account_input)
        .id("offline-name")
        .padding(12)
        .width(Length::Fill);
    if ready {
        input = input
            .on_input(Message::OfflineNameChanged)
            .on_submit(Message::Press(Control::SaveOffline));
    }
    let offline = column![
        bold("Offline username", 18),
        input,
        text("Use 3–16 letters, numbers, or underscores.")
            .size(14)
            .color(SUB),
        action(
            state,
            Control::SaveOffline,
            text("Save offline profile"),
            true
        )
        .height(44)
        .on_press_maybe(ready.then_some(Message::Press(Control::SaveOffline))),
    ]
    .spacing(8);
    let width = if compact { 176 } else { 320 };
    let mut portrait = column![art::profile_portrait(width, state.skin.portraits())]
        .width(width)
        .align_x(Alignment::Center);
    if let Some(status) = state.skin.status() {
        portrait = portrait.push(text(status).center().size(14).color(SUB));
    }
    let profile = row![portrait, content.push(section(offline)).width(Fill)].spacing(if compact {
        14
    } else {
        32
    });
    container(
        container(profile)
            .padding(if compact { 16 } else { 28 })
            .width(Fill)
            .style(|_| surface(CARD, EDGE, RADIUS)),
    )
    .max_width(940)
    .padding([18, 12])
    .center_x(Fill)
    .into()
}

fn section(content: impl Into<View>) -> View {
    container(content)
        .padding(12)
        .width(Fill)
        .style(|_| surface(CARD, EDGE, RADIUS))
        .into()
}
