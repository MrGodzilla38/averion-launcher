use super::*;
use crate::{app::installation::Installation, download::Stage};
use iced::widget::{column, progress_bar};

const MINECRAFT_FONT: iced::Font = iced::Font {
    weight: iced::font::Weight::Medium,
    ..iced::Font::with_name("Minecraft")
};

/// Shared height of the two dashboard cards, in logical pixels.
const CARD_HEIGHT: u32 = 212;
const CARD_PADDING: u16 = 16;
const VERSION_TILE_WIDTH: u32 = 160;

/// Everything the hero leaves below itself: margins, info bar, gap, cards.
/// `hero_size` subtracts it so the whole dashboard fits without scrolling.
pub(super) const LOWER_HEIGHT: u32 = 18 + 100 + 20 + CARD_HEIGHT + 8;

/// Split launch control widths: the main part, then main plus dropdown.
fn play_widths(compact: bool) -> (u32, u32) {
    let main = if compact { 176 } else { 230 };
    (main, main + 3 + 52)
}

pub(super) fn view(state: &State, cover: Option<image::Handle>) -> View {
    let lower = column![info_bar(state), dashboard(state)]
        .spacing(20)
        .padding(iced::Padding::new(18.).bottom(8.));
    column![hero(state, cover), lower].width(Fill).into()
}

fn hero(state: &State, cover: Option<image::Handle>) -> View {
    let (_, height) = hero_size(state.size);
    let entry = &VERSIONS[state.selected];
    // The cached native-size cover once it is ready, the raw plane before that.
    let plane = match cover {
        Some(handle) => image(handle).content_fit(ContentFit::Fill),
        None => image(art::version_art(entry.cover).card.clone()).content_fit(ContentFit::Cover),
    }
    .width(Fill)
    .height(Fill);
    let shade = container(Space::new().width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(|_| {
            let fade = iced::gradient::Linear::new(iced::Degrees(180.))
                .add_stop(0.45, BASE.scale_alpha(0.))
                .add_stop(1., BASE.scale_alpha(0.88));
            container::Style {
                background: Some(fade.into()),
                ..Default::default()
            }
        });
    let compact = state.compact;
    // A short hero drops the display type so the whole stack still fits.
    let tall = height >= 400;
    let badge = container(
        row![
            art::glyph(art::Glyph::Tag, if tall { 18 } else { 13 }),
            text("Fabric").size(if tall { 18 } else { 13 })
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .padding(if tall { [9, 14] } else { [5, 11] }),
    )
    .style(|_| surface(SELECTED, BLUE, 100.));
    let number = text(entry.id)
        .size(if tall { 80 } else { 46 })
        .font(MINECRAFT_FONT);
    let description = text(entry.title)
        .size(if tall { 23 } else { 18 })
        .color(SUB);
    // Keep version identity on the left and the primary action at the lower
    // right, matching the wide launcher composition in the design reference.
    let identity = column![badge, column![number, description].spacing(6)]
        .spacing(if tall { 20 } else { 14 })
        .width(Fill);
    let content = row![identity, launch(state, tall)]
        .spacing(if compact { 20 } else { 32 })
        .align_y(Alignment::End)
        .width(Fill);
    let content = container(content)
        .width(Fill)
        .height(Fill)
        .padding(
            iced::Padding::new(0.)
                .right(if compact { 28 } else { 42 })
                .bottom(if tall { 28 } else { 18 })
                .left(if compact { 28 } else { 42 }),
        )
        .align_y(Alignment::End)
        .clip(true);
    let accent = container(Space::new())
        .width(if compact { 72 } else { 108 })
        .height(3)
        .style(|_| indicator(true));
    let accent = container(accent)
        .width(Fill)
        .height(Fill)
        .align_x(Alignment::Start)
        .align_y(Alignment::End);
    container(stack![plane, shade, content, accent])
        .width(Fill)
        .height(height)
        .clip(true)
        .into()
}

/// The split PLAY control plus everything that reports or drives an install.
fn launch(state: &State, tall: bool) -> View {
    let version = VERSIONS[state.selected].id;
    let (label, accent) = launch_button_label(state, version);
    let compact = state.compact;
    let (main_width, total_width) = play_widths(compact);
    let height = if tall { 76 } else { 56 };
    let icon_size = if tall { 22 } else { 18 };
    let focused = state.focus == Control::StartDownload;
    let enabled = state.home_action_enabled();
    let main = button(
        container(
            row![
                container(art::svg_icon(
                    launch_button_icon(label),
                    icon_size,
                    launch_icon_color(accent, enabled),
                ))
                .width(if tall { 28 } else { 24 })
                .height(Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
                text(label).size(icon_size).font(MINECRAFT_FONT)
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .center(Fill),
    )
    .width(main_width)
    .height(height)
    .on_press_maybe(enabled.then_some(Message::Press(Control::StartDownload)))
    .style(move |_, status| {
        let mut style = launch_button_style(accent, focused, status);
        style.border.radius = iced::border::Radius::default().left(RADIUS);
        style
    });
    let dropdown_focused = state.focus == Control::VersionPreview;
    let dropdown = button(art::glyph(art::Glyph::Chevron, 14))
        .width(52)
        .height(height)
        .on_press(Message::Press(Control::VersionPreview))
        .style(move |_, status| {
            let mut style = launch_button_style(accent, dropdown_focused, status);
            style.border.radius = iced::border::Radius::default().right(RADIUS);
            style
        });
    column![
        row![main, dropdown].spacing(3),
        launch_status(state, total_width)
    ]
    .spacing(8)
    .width(total_width)
    .into()
}

fn info_bar(state: &State) -> View {
    let account = state.accounts.active();
    let (account_name, account_kind) = match account {
        Some(account) => (
            account.name().to_owned(),
            format!("{} account", account.auth().label()),
        ),
        None => ("Signed out".to_owned(), "No account selected".to_owned()),
    };
    let (java_value, java_kind) = match &state.java {
        Some((version, runtime)) => (
            format!("Java {}", runtime.major),
            if *version == VERSIONS[state.selected].id {
                "From the last install"
            } else {
                "From an earlier install"
            }
            .to_owned(),
        ),
        None => (
            "Not resolved yet".to_owned(),
            "Resolved when a version is installed".to_owned(),
        ),
    };
    let (news_value, news_source) = pages::headlines(&state.client_update)
        .into_iter()
        .next()
        .map(|(source, body)| (body, source.to_owned()))
        .unwrap_or_else(|| ("No announcements.".to_owned(), "Averion".to_owned()));
    let sections = vec![
        section(
            art::portrait(
                account.and_then(|account| state.skin.portrait(account.name())),
                34,
            )
            .into(),
            "ACCOUNT",
            account_name,
            account_kind,
        ),
        section(
            art::glyph(art::Glyph::Java, 30).into(),
            "JAVA RUNTIME",
            java_value,
            java_kind,
        ),
        section(
            art::icon(Page::News as usize, 30, false).into(),
            "LATEST NEWS",
            news_value,
            news_source,
        ),
    ];
    let bar: View = if state.compact {
        let mut list = column![].spacing(0);
        for (index, item) in sections.into_iter().enumerate() {
            if index > 0 {
                list = list.push(separator());
            }
            list = list.push(container(item).width(Fill).padding([14, 18]));
        }
        list.into()
    } else {
        let mut row = row![].spacing(0);
        for (index, item) in sections.into_iter().enumerate() {
            if index > 0 {
                row = row.push(
                    container(Space::new())
                        .width(1)
                        .height(Fill)
                        .style(|_| rule()),
                );
            }
            row = row.push(
                container(item)
                    .width(Fill)
                    .height(Fill)
                    .padding([0, 20])
                    .align_y(Alignment::Center),
            );
        }
        row.height(100).into()
    };
    container(bar)
        .width(Fill)
        .style(|_| surface(CARD, EDGE, RADIUS))
        .into()
}

fn section(icon: View, label: &'static str, value: String, kind: String) -> View {
    row![
        icon,
        column![
            text(label).size(11).color(MUTED),
            bold(value, 17),
            text(kind).size(13).color(SUB)
        ]
        .spacing(4)
        .width(Fill)
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn dashboard(state: &State) -> View {
    if state.compact {
        return column![
            versions_card(state, false),
            announcements_card(state, false)
        ]
        .spacing(20)
        .width(Fill)
        .into();
    }
    row![versions_card(state, true), announcements_card(state, true)]
        .spacing(20)
        .width(Fill)
        .height(CARD_HEIGHT)
        .into()
}

fn card_shell(filled: bool, wide: bool, content: View) -> container::Container<'static, Message> {
    let mut card = container(content)
        .width(Length::FillPortion(if filled {
            if wide { 62 } else { 38 }
        } else {
            100
        }))
        .style(|_| surface(CARD, EDGE, RADIUS));
    if filled {
        card = card.height(Fill).clip(true);
    }
    card
}

fn card_header(state: &State, title: &'static str, destination: Page) -> View {
    row![
        art::icon(destination as usize, 24, false),
        bold(title, 20),
        Space::new().width(Fill),
        action(
            state,
            Control::Nav(destination),
            row![
                text("View All").size(14).color(BLUE),
                art::svg_icon(art::SvgIcon::ChevronRight, 14, BLUE)
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            false
        )
        .padding([4, 9])
    ]
    .align_y(Alignment::Center)
    .into()
}

fn versions_card(state: &State, filled: bool) -> View {
    let content_width = (state.size.width - SIDEBAR_WIDTH as f32 - 36.).max(320.);
    let card_width = if filled {
        (content_width - 20.) * 0.62
    } else {
        content_width
    };
    // Keep a consistent tile size even when fewer than three earlier plays
    // exist; otherwise one tile expands across the full card.
    let versions = state.home_versions();
    let tile_count = versions.len();
    let tiles: View = if tile_count == 0 {
        let empty_message = state
            .recent_played_error
            .clone()
            .unwrap_or_else(|| "Earlier played versions will appear here.".to_owned());
        container(text(empty_message).size(15).color(SUB))
            .width(Fill)
            .height(Fill)
            .align_y(Alignment::Center)
            .into()
    } else {
        let gaps = 10. * tile_count.saturating_sub(1) as f32;
        let available_tile_width =
            ((card_width - 2. * CARD_PADDING as f32 - gaps - 2.) / tile_count as f32 - 16.)
                .floor()
                .max(32.) as u32;
        let tile_width = available_tile_width.min(VERSION_TILE_WIDTH);
        let mut row = row![].spacing(10).width(Fill);
        for index in versions {
            row = row.push(version_tile(state, index, tile_width));
        }
        container(row)
            .width(Fill)
            .height(Fill)
            .align_y(Alignment::Center)
            .into()
    };
    // Even height only matters when the two cards sit side by side.
    let tiles = if filled {
        tiles
    } else {
        container(tiles).width(Fill).into()
    };
    let body = column![card_header(state, "Recently Played", Page::Versions), tiles]
        .spacing(14)
        .padding(CARD_PADDING)
        .width(Fill);
    let body = if filled { body.height(Fill) } else { body };
    card_shell(filled, true, body.into()).into()
}

fn announcements_card(state: &State, filled: bool) -> View {
    let mut list = column![].spacing(10).width(Fill);
    let headlines = pages::headlines(&state.client_update);
    let featured = headlines
        .iter()
        .find(|(source, _)| *source == "Averion")
        .or_else(|| headlines.first());
    if let Some((source, body)) = featured {
        list = list.push(
            row![
                art::glyph(art::Glyph::Grass, 48),
                column![
                    bold((*source).to_owned(), 17),
                    text(body.clone()).size(15).color(SUB)
                ]
                .spacing(2)
                .width(Fill)
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Fill),
        );
    }
    let list = if filled {
        container(list)
            .width(Fill)
            .height(Fill)
            .align_y(Alignment::Start)
    } else {
        container(list).width(Fill)
    };
    let body = column![card_header(state, "Announcements", Page::News), list]
        .spacing(14)
        .padding(CARD_PADDING)
        .width(Fill);
    let body = if filled { body.height(Fill) } else { body };
    card_shell(filled, false, body.into()).into()
}

fn version_tile(state: &State, index: usize, width: u32) -> View {
    let entry = &VERSIONS[index];
    let selected = index == state.selected;
    let image_width = width;
    let image_height = (image_width * 9 / 16).max(1);
    let mut cover = stack![
        image(art::version_art(entry.cover).card.clone())
            .width(image_width)
            .height(image_height)
            .content_fit(ContentFit::Cover)
            .border_radius(6)
    ];
    if selected {
        cover = cover.push(
            container(fabric_badge())
                .width(image_width)
                .height(image_height)
                .padding(iced::Padding::new(6.).bottom(0)),
        );
    }
    let meta = row![bold(entry.id, 15)]
        .align_y(Alignment::Center)
        .height(20);
    action(
        state,
        Control::HomeVersion(index),
        column![cover, meta].spacing(8),
        selected,
    )
    .padding(CARD_PADDING - 8)
    .width(width + 16)
    .clip(true)
    .into()
}

fn fabric_badge() -> View {
    container(
        row![art::glyph(art::Glyph::Tag, 11), text("Fabric").size(11)]
            .spacing(5)
            .align_y(Alignment::Center)
            .padding([3, 7]),
    )
    .style(|_| surface(BLUE, BLUE, 100.))
    .into()
}

fn launch_button_label(state: &State, version: &str) -> (&'static str, iced::Color) {
    let launch = &state.launch;
    if state.loading_local {
        ("LOADING", MUTED)
    } else if state.installation.is_active() {
        ("INSTALLING", WARNING)
    } else if launch.active() {
        if launch.running {
            ("RUNNING", SUCCESS)
        } else {
            ("STARTING", WARNING)
        }
    } else if launch.version == Some(version) && launch.repair {
        ("REPAIR", DANGER)
    } else if state.installed.contains(version)
        && state
            .client_update
            .as_ref()
            .is_some_and(|update| update.version == version)
    {
        ("UPDATE", WARNING)
    } else if state.installed.contains(version) {
        ("PLAY", SUCCESS)
    } else {
        ("DOWNLOAD", BLUE)
    }
}

fn launch_button_icon(label: &str) -> art::SvgIcon {
    match label {
        "PLAY" => art::SvgIcon::Play,
        "DOWNLOAD" => art::SvgIcon::Download,
        "LOADING" => art::SvgIcon::Loading,
        "INSTALLING" => art::SvgIcon::Installing,
        "STARTING" => art::SvgIcon::Starting,
        "RUNNING" => art::SvgIcon::Running,
        "REPAIR" => art::SvgIcon::Repair,
        "UPDATE" => art::SvgIcon::Update,
        other => unreachable!("unknown launch button label {other}"),
    }
}

/// Inks the launch icon like the button label: the state accent while the
/// control is disabled, dark ink on the blue action and light ink otherwise —
/// mirroring `launch_button_style`, which the label inherits from.
fn launch_icon_color(accent: iced::Color, enabled: bool) -> iced::Color {
    if !enabled {
        accent
    } else if accent == BLUE {
        TEXT
    } else {
        PANEL
    }
}

/// Everything below the launch button: progress, status, retries and F1 details.
fn launch_status(state: &State, width: u32) -> View {
    let version = VERSIONS[state.selected].id;
    let installed = state.installed.contains(version);
    let update = state
        .client_update
        .as_ref()
        .filter(|update| update.version == version);
    let launch = &state.launch;
    let mut controls = column![].spacing(6).width(Fill);
    match &state.installation {
        Installation::Idle => {
            let status = if launch.active() || launch.version == Some(version) {
                if state.closing_after_game {
                    format!(
                        "{} Averion will close after Minecraft exits.",
                        launch.status
                    )
                } else {
                    launch.status.clone()
                }
            } else if state.loading_local {
                "Reading local installations…".into()
            } else if let Some(update) = update {
                format!("New Averion Client {} is available.", update.tag)
            } else if installed && state.accounts.active().is_none() {
                "Choose or add an account under Accounts to play.".into()
            } else if installed {
                format!("Minecraft {version} with Fabric is installed.")
            } else {
                "Download the selected Minecraft release with Fabric.".into()
            };
            controls = controls.push(status_line(status));
        }
        Installation::Failed { .. } if launch.active() => {
            controls = controls.push(status_line(launch.status.clone()));
        }
        Installation::Failed { error, .. } => {
            controls = controls.push(status_line(error.to_string()));
            controls = controls.push(download_action(state, "RETRY", None, width));
        }
        Installation::Active {
            progress, cancel, ..
        } => {
            let step = if progress.count > 1
                && (progress.overall.is_none() || progress.stage == Stage::Extracting)
            {
                format!(" ({}/{})", progress.step, progress.count)
            } else {
                String::new()
            };
            let status = if cancel.is_none() {
                format!("Cancelling {}…", progress.component)
            } else {
                match progress.stage {
                    Stage::Resolving => format!("Resolving {} metadata…", progress.component),
                    Stage::Extracting => format!("Extracting {}…{step}", progress.component),
                    Stage::Checking => format!("Checking {}…{step}", progress.component),
                    Stage::Receiving { .. } => format!("Downloading {}…{step}", progress.component),
                }
            };
            let indicator =
                if let Some(overall) = progress.overall.filter(|totals| totals.total_bytes > 0) {
                    format!(
                        "{}% total · {}/{} files verified",
                        u128::from(overall.bytes) * 100 / u128::from(overall.total_bytes),
                        overall.files,
                        overall.total_files,
                    )
                } else {
                    match progress.stage {
                        Stage::Receiving {
                            received,
                            total: Some(total),
                        } if total > 0 => {
                            format!("{}%", u128::from(received) * 100 / u128::from(total))
                        }
                        Stage::Receiving { received, .. } => format!("{received} bytes received"),
                        Stage::Resolving | Stage::Checking | Stage::Extracting => String::new(),
                    }
                };
            let bar: Option<View> = if let Some(percent) = progress.percent() {
                Some(
                    progress_bar(0. ..=100., percent)
                        .girth(6)
                        .length(width)
                        .into(),
                )
            } else if !matches!(progress.stage, Stage::Resolving) {
                Some(
                    container(Space::new())
                        .height(6)
                        .width(width)
                        .style(|_| surface(SELECTED, EDGE, 3.))
                        .into(),
                )
            } else {
                None
            };
            controls = controls.extend(bar);
            controls = controls.push(status_line(status));
            if !indicator.is_empty() {
                controls = controls.push(status_line(indicator));
            }
            if cancel.is_some() {
                controls = controls.push(download_action(state, "CANCEL", Some(DANGER), width));
            }
        }
    }
    if let Some(error) = state.version_selection_error.clone() {
        controls = controls.push(status_line(error));
    }
    let details = action(
        state,
        Control::Details,
        text(if state.details_visible() {
            "Hide details (F1)"
        } else {
            "Startup details (F1)"
        })
        .size(13),
        false,
    )
    .padding([4, 9]);
    controls = controls.push(details);
    if state.details_visible() {
        controls = controls.push(
            text(concat!(
                "Native Rust application started.   •   v",
                env!("CARGO_PKG_VERSION"),
                "   •   Interface: Iced   /   Renderer: tiny-skia"
            ))
            .size(12)
            .color(MUTED),
        );
    }
    controls.into()
}

fn status_line(status: String) -> View {
    text(status).size(13).color(MUTED).into()
}

fn launch_button_style(
    accent: iced::Color,
    focused: bool,
    status: button::Status,
) -> button::Style {
    let blend = |base: iced::Color, amount: f32| {
        iced::Color::from_rgb(
            accent.r + (base.r - accent.r) * amount,
            accent.g + (base.g - accent.g) * amount,
            accent.b + (base.b - accent.b) * amount,
        )
    };
    let (fill, ink) = match status {
        button::Status::Disabled => (blend(PANEL, 0.85), accent),
        button::Status::Hovered if accent == BLUE => (PRIMARY_HOVER, TEXT),
        button::Status::Pressed if accent == BLUE => (PRIMARY_PRESSED, TEXT),
        button::Status::Hovered => (blend(iced::Color::WHITE, 0.18), PANEL),
        button::Status::Pressed => (blend(PANEL, 0.15), PANEL),
        button::Status::Active => (accent, if accent == BLUE { TEXT } else { PANEL }),
    };
    button::Style {
        background: Some(fill.into()),
        text_color: ink,
        border: iced::Border {
            color: if focused { CYAN } else { accent },
            width: if focused { 2. } else { 1. },
            radius: RADIUS.into(),
        },
        ..Default::default()
    }
}

fn download_action(
    state: &State,
    label: &'static str,
    accent: Option<iced::Color>,
    width: u32,
) -> View {
    let control = action(
        state,
        Control::DownloadAction,
        text(label).size(14).font(MINECRAFT_FONT),
        false,
    )
    .width(width)
    .height(40);
    match accent {
        Some(accent) => {
            let focused = state.focus == Control::DownloadAction;
            control
                .style(move |_, status| launch_button_style(accent, focused, status))
                .into()
        }
        None => control.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_button_states_have_distinct_icons_and_keep_the_play_arrow() {
        let labels = [
            "PLAY",
            "DOWNLOAD",
            "LOADING",
            "INSTALLING",
            "STARTING",
            "RUNNING",
            "REPAIR",
            "UPDATE",
        ];
        let icons: std::collections::HashSet<_> =
            labels.map(launch_button_icon).into_iter().collect();
        assert_eq!(icons.len(), labels.len());
        assert_eq!(launch_button_icon("PLAY"), art::SvgIcon::Play);
    }

    #[test]
    fn launch_icon_color_mirrors_the_button_ink() {
        // The icon must match the label colour in every button status, so it
        // is checked against the ink `launch_button_style` hands to children.
        let statuses = [
            (button::Status::Active, true),
            (button::Status::Hovered, true),
            (button::Status::Pressed, true),
            (button::Status::Disabled, false),
        ];
        for accent in [BLUE, SUCCESS, WARNING, DANGER, MUTED] {
            for (status, enabled) in statuses {
                assert_eq!(
                    launch_icon_color(accent, enabled),
                    launch_button_style(accent, false, status).text_color,
                    "{accent:?} with {status:?}"
                );
            }
        }
    }

    #[test]
    fn launch_button_pairs_labels_with_activity_colors() {
        let mut state = State::default();
        let version = VERSIONS[state.selected].id;
        assert_eq!(launch_button_label(&state, version), ("DOWNLOAD", BLUE));

        state.loading_local = true;
        assert_eq!(launch_button_label(&state, version), ("LOADING", MUTED));
        state.loading_local = false;

        let installation =
            state
                .installation
                .start_selected(version, false, crate::mojang::Mojang::default());
        assert_eq!(
            launch_button_label(&state, version),
            ("INSTALLING", WARNING)
        );
        drop(installation);
        state.installation = Installation::Idle;
        state.installed.insert(version);
        assert_eq!(launch_button_label(&state, version), ("PLAY", SUCCESS));
        state.client_update = Some(crate::mojang::ClientUpdate {
            version,
            tag: "0.2.0".into(),
        });
        assert_eq!(launch_button_label(&state, version), ("UPDATE", WARNING));

        state.launch.start(version);
        assert_eq!(launch_button_label(&state, version), ("STARTING", WARNING));
        state.launch.running = true;
        assert_eq!(launch_button_label(&state, version), ("RUNNING", SUCCESS));

        state.launch.active = false;
        state.launch.repair = true;
        assert_eq!(launch_button_label(&state, version), ("REPAIR", DANGER));
    }

    #[test]
    fn home_shows_the_three_previous_played_versions_without_repeating_selection() {
        let mut state = State::default();
        state.selected = VERSIONS
            .iter()
            .position(|version| version.id == "1.21.11")
            .unwrap();
        state.recently_played = vec!["1.21.11", "1.21.10", "1.21.9", "1.21.8", "1.20.6"];
        let tiles = state.home_versions();
        let ids: Vec<_> = tiles.iter().map(|index| VERSIONS[*index].id).collect();
        assert_eq!(ids, ["1.21.10", "1.21.9", "1.21.8"]);
    }
}
