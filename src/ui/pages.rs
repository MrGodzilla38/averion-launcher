use super::*;
use iced::widget::{column, pick_list, text_input};

/// Corner radius of a Versions family card, in logical pixels. The fade
/// behind the identity text and the button's hover/selected frame use it
/// directly; the cover art carries the same radius baked into its pixels
/// (see [`art::CARD_CORNER`]), because the renderer drops the widget
/// property. All three therefore read as one rounded shape.
const CARD_RADIUS: f32 = 12.;

/// Announcements the launcher actually has: the two standing empty states,
/// with the pending client update first when GitHub reported one.
pub(super) fn headlines(
    update: &Option<crate::mojang::ClientUpdate>,
) -> Vec<(&'static str, String)> {
    let mut list = vec![
        ("Minecraft", "Official news feed unavailable.".to_owned()),
        ("Averion", "No project announcements.".to_owned()),
    ];
    if let Some(update) = update {
        list.insert(
            0,
            (
                "Averion",
                format!("New Averion Client {} is available.", update.tag),
            ),
        );
    }
    list
}

pub(super) fn sources(state: &State) -> View {
    let blocks: Vec<View> = headlines(&state.client_update)
        .into_iter()
        .map(|(title, body)| {
            container(
                column![bold(title.to_owned(), 15), text(body).size(14).color(SUB)].spacing(3),
            )
            .width(Fill)
            .into()
        })
        .collect();
    if state.compact {
        column(blocks).spacing(8).into()
    } else {
        row(blocks).spacing(24).into()
    }
}

pub(super) fn view(state: &State) -> View {
    match state.page {
        Page::Versions => versions(state),
        Page::Mods => mods(state),
        Page::Accounts => super::profile::view(state),
        Page::News => described(
            "Minecraft updates and Averion project announcements.",
            sources(state),
        ),
        Page::Settings => described(
            "Window, appearance, accessibility and Discord presence.",
            settings(state),
        ),
        Page::Home => unreachable!("Home has its own stage"),
    }
}

fn described(description: &'static str, content: View) -> View {
    column![text(description).color(MUTED), content]
        .spacing(INSET)
        .padding([24, 16])
        .width(Fill)
        .into()
}

fn settings(state: &State) -> View {
    column![
        action(
            state,
            Control::StartMaximized,
            row![
                bold("Start maximized", 17),
                Space::new().width(Fill),
                text(if state.start_maximized { "On" } else { "Off" }).color(CYAN)
            ]
            .align_y(Alignment::Center),
            state.start_maximized
        )
        .width(Fill),
        text("Opens the window maximized on every launch. The header button still resizes it for this session.")
            .size(15)
            .color(SUB),
        action(
            state,
            Control::Motion,
            row![
                bold("Reduced motion", 17),
                Space::new().width(Fill),
                text(if state.motion { "Off" } else { "On" }).color(CYAN)
            ]
            .align_y(Alignment::Center),
            !state.motion
        )
        .width(Fill),
        text("Disables the navigation highlight animation until the launcher closes.")
            .size(15)
            .color(SUB),
        action(
            state,
            Control::Presence,
            row![
                bold("Discord Rich Presence", 17),
                Space::new().width(Fill),
                text(if state.discord_presence { "On" } else { "Off" }).color(CYAN)
            ]
            .align_y(Alignment::Center),
            state.discord_presence
        )
        .width(Fill),
        text("Shares your launcher and Minecraft activity on Discord while Averion runs.")
            .size(15)
            .color(SUB),
        row![
            art::logo(56),
            column![
                bold("About Averion", 18),
                text(concat!(
                    "Version ",
                    env!("CARGO_PKG_VERSION"),
                    "  ·  Rust / Iced  ·  wgpu"
                ))
                .size(15)
                .color(SUB)
            ]
            .spacing(6)
        ]
        .align_y(Alignment::Center)
        .spacing(14)
    ]
    .spacing(INSET)
    .into()
}

/// The version families as cover cards with their identity printed over the
/// artwork, laid straight on the window background like Accounts.
fn versions(state: &State) -> View {
    let tabs = row![
        tab(
            state,
            Control::VersionsTab,
            "Versions",
            state.versions_tab == VersionsTab::Versions
        ),
        tab(
            state,
            Control::ModpackTab,
            "Modpack",
            state.versions_tab == VersionsTab::Modpack
        ),
    ]
    .spacing(8);
    let body: View = if state.versions_tab == VersionsTab::Modpack {
        modpack(state)
    } else {
        version_grid(state)
    };
    column![container(tabs).width(Fill).align_x(Alignment::Center), body]
        .spacing(INSET)
        .padding([24, 16])
        .width(Fill)
        .into()
}

fn tab(state: &State, id: Control, label: &'static str, selected: bool) -> View {
    action(
        state,
        id,
        container(text(label).size(15))
            .width(Fill)
            .align_x(Alignment::Center),
        selected,
    )
    .width(160)
    .into()
}

fn version_grid(state: &State) -> View {
    let columns = version_columns(state.size);
    let cards: Vec<View> = crate::catalog::families()
        .enumerate()
        .map(|(index, entry)| version_card(state, index, entry))
        .collect();
    let mut grid = column![].spacing(INSET);
    let total = cards.len();
    let mut cards = cards.into_iter();
    let mut drawn = 0;
    while drawn < total {
        // Cards stay flush left: a short last row keeps its slack at the end,
        // so every row starts at the same left edge.
        let take = (total - drawn).min(columns);
        let mut card_row = row![].spacing(INSET);
        for _ in 0..take {
            card_row = card_row.push(
                cards
                    .next()
                    .unwrap_or_else(|| Space::new().width(Fill).into()),
            );
        }
        for _ in 0..columns - take {
            card_row = card_row.push(Space::new().width(Fill));
        }
        grid = grid.push(card_row);
        drawn += take;
    }
    grid.into()
}

/// One family card: the cover art fills the box, the release number and name
/// sit on a bottom-up fade in the Minecraft font, and the selected family is
/// tagged in cyan at the top corner.
/// The modpack tab: one entry point that opens the creation dialog, the saved
/// list underneath, and the standing status line while no dialog covers it.
fn modpack(state: &State) -> View {
    let ready = state.home_action_enabled() && state.modpack_dialog.is_none();
    let create = action(state, Control::NewModpack, text("New modpack"), false)
        .on_press_maybe(ready.then_some(Message::Press(Control::NewModpack)));
    let mut content = column![
        row![bold("Modpacks", 20), Space::new().width(Fill), create]
            .spacing(10)
            .align_y(Alignment::Center)
    ]
    .spacing(12);
    if state.modpacks.is_empty() {
        content = content.push(
            text("No modpacks yet. Create one or import a .mrpack file.")
                .size(15)
                .color(SUB),
        );
    } else {
        for pack in &state.modpacks {
            content = content.push(modpack_row(pack));
        }
    }
    if !state.modpack_status.is_empty() && state.modpack_dialog.is_none() {
        content = content.push(text(state.modpack_status.clone()).size(14).color(MUTED));
    }
    content.into()
}

/// The modpack creation dialog: the instance-type chooser first, then the
/// custom setup form or the upload form, centred over the Versions page.
pub(super) fn modpack_popup(state: &State, dialog: ModpackDialog) -> View {
    use iced::widget::opaque;

    let content: View = match dialog {
        ModpackDialog::Choose => modpack_choose(state),
        ModpackDialog::Custom => modpack_custom(state),
        ModpackDialog::Upload => modpack_upload(state),
    };
    let panel = container(content)
        .width(440)
        .padding(20)
        .style(|_| surface(PANEL, EDGE, 12.));
    let backdrop =
        mouse_area(container(Space::new().width(Fill).height(Fill)).style(|_| {
            container::Style::default().background(iced::Color::BLACK.scale_alpha(0.65))
        }))
        .on_press(Message::Press(Control::ModpackClose));

    stack![
        opaque(backdrop),
        container(opaque(panel)).center(Fill).padding(16)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

fn dialog_header(state: &State, title: &'static str) -> View {
    row![
        bold(title, 20),
        Space::new().width(Fill),
        action(state, Control::ModpackClose, text("X"), false)
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

fn modpack_choose(state: &State) -> View {
    let ready = state.home_action_enabled();
    let custom = modpack_option(
        state,
        Control::ModpackCustom,
        ready,
        "Custom setup",
        "Start from scratch by picking a game version.",
    );
    let upload = modpack_option(
        state,
        Control::ModpackUpload,
        ready,
        "Upload a modpack",
        "Install a modpack from a .mrpack file on your device.",
    );
    column![
        dialog_header(state, "New modpack"),
        text("Choose how you want to start").size(14).color(SUB),
        custom,
        upload,
    ]
    .spacing(10)
    .into()
}

fn modpack_option(
    state: &State,
    id: Control,
    ready: bool,
    title: &'static str,
    description: &'static str,
) -> View {
    action(
        state,
        id,
        column![bold(title, 15), text(description).size(13).color(SUB)].spacing(2),
        state.focus == id,
    )
    .on_press_maybe(ready.then_some(Message::Press(id)))
    .width(Fill)
    .into()
}

fn modpack_custom(state: &State) -> View {
    let ready = state.home_action_enabled();
    let mut name = text_input("Modpack name", &state.modpack_name)
        .id("modpack-name")
        .padding(12)
        .width(Fill);
    if ready {
        name = name
            .on_input(Message::ModpackNameChanged)
            .on_submit(Message::Press(Control::CreateModpack));
    }
    let versions: Vec<&'static str> = VERSIONS.iter().map(|version| version.id).collect();
    let selected = versions[state.modpack_version];
    let version = pick_list(versions, Some(selected), Message::ModpackVersion)
        .width(Fill)
        .padding(12);
    let loader = container(row![text("Fabric").size(14).color(SUCCESS)].spacing(6))
        .padding([7, 14])
        .style(|_| surface(CARD, EDGE, 8.));
    let create = action(state, Control::CreateModpack, text("Create modpack"), true)
        .on_press_maybe(ready.then_some(Message::Press(Control::CreateModpack)));
    let back = action(state, Control::ModpackBack, text("Back"), false);

    let mut content = column![
        dialog_header(state, "Custom setup"),
        text("Name").size(13).color(SUB),
        name,
        text("Loader").size(13).color(SUB),
        loader,
        text("Game version").size(13).color(SUB),
        version,
    ]
    .spacing(8);
    if !state.modpack_status.is_empty() {
        content = content.push(text(state.modpack_status.clone()).size(14).color(MUTED));
    }
    content = content.push(
        row![Space::new().width(Fill), back, create]
            .spacing(8)
            .align_y(Alignment::Center),
    );
    content.into()
}

fn modpack_upload(state: &State) -> View {
    let ready = state.home_action_enabled();
    let mut path = text_input("Path to a downloaded .mrpack file", &state.modpack_path)
        .id("modpack-path")
        .padding(12)
        .width(Fill);
    if ready {
        path = path
            .on_input(Message::ModpackPathChanged)
            .on_submit(Message::Press(Control::ImportModpack));
    }
    let import = action(state, Control::ImportModpack, text("Import"), true)
        .on_press_maybe(ready.then_some(Message::Press(Control::ImportModpack)));
    let back = action(state, Control::ModpackBack, text("Back"), false);

    let mut content = column![
        dialog_header(state, "Upload a modpack"),
        text("Reads the name, Minecraft version and Fabric loader from the file.")
            .size(14)
            .color(SUB),
        path,
    ]
    .spacing(8);
    if !state.modpack_status.is_empty() {
        content = content.push(text(state.modpack_status.clone()).size(14).color(MUTED));
    }
    content = content.push(
        row![Space::new().width(Fill), back, import]
            .spacing(8)
            .align_y(Alignment::Center),
    );
    content.into()
}

fn modpack_row(pack: &crate::modpacks::Modpack) -> View {
    let mut tags = row![text(pack.loader.label()).size(12).color(CYAN)].spacing(6);
    if pack.imported {
        tags = tags.push(text("Imported").size(12).color(SUB));
    }
    container(
        row![
            column![
                bold(pack.name.clone(), 15),
                text(format!("Minecraft {}", pack.minecraft))
                    .size(13)
                    .color(SUB)
            ]
            .spacing(2),
            Space::new().width(Fill),
            tags.align_y(Alignment::Center),
        ]
        .align_y(Alignment::Center),
    )
    .padding([10, 14])
    .width(Fill)
    .style(|_| surface(CARD, EDGE, RADIUS))
    .into()
}

fn version_card(state: &State, index: usize, entry: &'static crate::catalog::Version) -> View {
    let selected = entry.cover == VERSIONS[state.selected].cover;
    let compact = state.compact;
    // The corner radius comes from the masked plane: the tiny-skia renderer
    // ignores `Image::border_radius`, so the widget property alone would
    // leave the cover square.
    let cover = image(art::version_art(entry.cover).rounded.clone())
        .width(Fill)
        .height(if compact { 102 } else { 148 })
        .content_fit(ContentFit::Fill);
    // The Home hero's upward fade keeps the identity legible on bright art.
    let fade = iced::gradient::Linear::new(iced::Degrees(180.))
        .add_stop(0.4, BASE.scale_alpha(0.))
        .add_stop(1., BASE.scale_alpha(0.9));
    let label = container(
        column![
            text(entry.cover)
                .size(if compact { 26 } else { 32 })
                .font(MINECRAFT_FONT),
            text(entry.title)
                .size(if compact { 16 } else { 20 })
                .font(MINECRAFT_FONT),
        ]
        .spacing(3),
    )
    .width(Fill)
    .height(Fill)
    .padding(if compact { [8, 10] } else { [10, 12] })
    .align_x(Alignment::Start)
    .align_y(Alignment::End)
    .style(move |_| container::Style {
        background: Some(fade.into()),
        border: iced::Border {
            radius: CARD_RADIUS.into(),
            ..Default::default()
        },
        ..Default::default()
    });
    let mut layers = stack![cover, label];
    if selected {
        // The badge pill matches the Home tile's selected treatment, so the
        // tag stays legible over any cover art.
        let badge = container(text("Selected").size(12).color(CYAN))
            .padding([3, 9])
            .style(|_| surface(SELECTED, BLUE, 100.));
        layers = layers.push(
            container(badge)
                .width(Fill)
                .height(Fill)
                .padding([8, 10])
                .align_x(Alignment::End)
                .align_y(Alignment::Start),
        );
    }
    // The button frame follows the same radius, so the hover and selected
    // outlines wrap the rounded art instead of squaring off its corners.
    let focused = focus_ring(state, Control::VersionFamily(index));
    action(state, Control::VersionFamily(index), layers, selected)
        .style(move |_, status| {
            let mut style = control(selected, focused, status);
            style.border.radius = CARD_RADIUS.into();
            style
        })
        .width(Fill)
        .into()
}

fn mods(state: &State) -> View {
    use crate::browse::Kind;

    let tabs: Vec<View> = Kind::ALL
        .iter()
        .enumerate()
        .map(|(index, kind)| {
            tab(
                state,
                Control::ModsKind(index),
                kind.label(),
                state.browse_kind == *kind,
            )
        })
        .collect();
    let ready = state.home_action_enabled();
    let mut query = text_input("Search Modrinth", &state.browse_query)
        .id("browse-query")
        .padding(12)
        .width(Fill);
    if ready {
        query = query
            .on_input(Message::BrowseQueryChanged)
            .on_submit(Message::Press(Control::SearchMods));
    }
    let search = action(state, Control::SearchMods, text("Search"), false)
        .on_press_maybe(ready.then_some(Message::Press(Control::SearchMods)));
    let target = match &state.browse_profile {
        Some(profile) => profile.label().to_owned(),
        None => "Choose a profile".to_owned(),
    };
    let profile = action(
        state,
        Control::OpenProfiles,
        text(target),
        state.browse_profile.is_some(),
    )
    .on_press_maybe(ready.then_some(Message::Press(Control::OpenProfiles)));
    let header = row![
        text("Profile").size(14).color(MUTED),
        Space::new().width(Fill),
        profile
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut layout =
        column![row(tabs).spacing(8), row![query, search].spacing(8), header].spacing(INSET);
    if !state.browse_status.is_empty() {
        layout = layout.push(text(state.browse_status.clone()).size(14).color(MUTED));
    }
    layout = layout.push(if state.browse_detail.is_some() {
        project_detail(state)
    } else {
        results(state)
    });
    layout.width(Fill).padding([24, 16]).into()
}

fn results(state: &State) -> View {
    if state.browse_hits.is_empty() {
        return if state.browse_status.is_empty() {
            text("Search Modrinth or switch the category above.")
                .size(15)
                .color(SUB)
                .into()
        } else {
            Space::new().height(Fill).into()
        };
    }
    let rows: Vec<View> = state
        .browse_hits
        .iter()
        .enumerate()
        .map(|(index, hit)| hit_row(state, index, hit))
        .collect();
    column(rows).spacing(8).into()
}

fn hit_row(state: &State, index: usize, hit: &crate::browse::Hit) -> View {
    let icon: View = match state.browse_icons.get(&hit.slug) {
        Some(handle) => image(handle.clone()).width(36.).height(36.).into(),
        None => Space::new().width(36.).height(36.).into(),
    };
    action(
        state,
        Control::ModsResult(index),
        row![
            icon,
            column![
                bold(hit.title.clone(), 15),
                text(hit.description.clone()).size(13).color(SUB)
            ]
            .spacing(3)
            .width(Fill),
            text(format!("{} downloads", hit.downloads))
                .size(13)
                .color(MUTED)
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        false,
    )
    .width(Fill)
    .into()
}

fn project_detail(state: &State) -> View {
    let hit = state.browse_detail.as_ref().unwrap();
    let head = row![
        action(state, Control::ModsBack, text("Back"), false),
        column![
            bold(hit.title.clone(), 20),
            text(hit.description.clone()).size(14).color(SUB),
            text(format!("{} downloads", hit.downloads))
                .size(13)
                .color(MUTED)
        ]
        .spacing(4)
        .width(Fill)
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(8);
    if !state.browse_versions_status.is_empty() {
        list = list.push(
            text(state.browse_versions_status.clone())
                .size(14)
                .color(MUTED),
        );
    }
    let rows: Vec<View> = state
        .browse_versions
        .iter()
        .enumerate()
        .map(|(index, version)| version_row(state, index, version))
        .collect();
    list = list.push(column(rows).spacing(8));
    if let Some(panel) = dependency_panel(state) {
        list = list.push(panel);
    }
    column![head, list].spacing(INSET).into()
}

fn dependency_panel(state: &State) -> Option<View> {
    if state.browse_pending.is_none() || state.browse_dependencies.is_empty() {
        return None;
    }
    let ready = state.home_action_enabled();
    let mut rows = column![text("Choose extra dependencies").size(14).color(MUTED)].spacing(6);
    for (index, entry) in state.browse_dependencies.iter().enumerate() {
        let label = format!(
            "{} ({})",
            entry.file.filename,
            match entry.class {
                crate::browse::DependencyKind::Required => "required",
                crate::browse::DependencyKind::Optional => "optional",
                crate::browse::DependencyKind::Incompatible => "conflict",
            }
        );
        let row = action(
            state,
            Control::BrowseDependency(index),
            row![
                text(label).size(13),
                Space::new().width(Fill),
                text(if entry.selected { "On" } else { "Off" })
                    .size(13)
                    .color(if entry.selected { CYAN } else { SUB }),
            ]
            .align_y(Alignment::Center),
            entry.selected,
        )
        .width(Fill)
        .on_press_maybe(
            (ready && entry.class != crate::browse::DependencyKind::Required)
                .then_some(Message::Press(Control::BrowseDependency(index))),
        );
        rows = rows.push(row);
    }
    let confirm = action(state, Control::BrowseConfirm, text("Install"), true)
        .on_press_maybe(ready.then_some(Message::Press(Control::BrowseConfirm)));
    Some(
        container(column![rows, confirm].spacing(10))
            .padding([10, 14])
            .width(Fill)
            .style(|_| surface(CARD, EDGE, RADIUS))
            .into(),
    )
}

fn version_row(state: &State, index: usize, version: &crate::browse::ProjectVersion) -> View {
    let label = if version.version_number.is_empty() {
        "Latest".to_owned()
    } else {
        version.version_number.clone()
    };
    let file = crate::browse::primary_file(version)
        .map(|file| file.filename.clone())
        .unwrap_or_default();
    let ready = state.browse_profile.is_some() && state.home_action_enabled();
    let install = action(state, Control::InstallVersion(index), text("Install"), true)
        .on_press_maybe(ready.then_some(Message::Press(Control::InstallVersion(index))));
    container(
        row![
            column![bold(label, 15), text(file).size(12).color(SUB)]
                .spacing(2)
                .width(Fill),
            install
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([10, 14])
    .width(Fill)
    .style(|_| surface(CARD, EDGE, RADIUS))
    .into()
}

pub(super) fn profile_popup(state: &State) -> View {
    use crate::browse::Profile;
    use iced::widget::opaque;

    let mut entries = column![].spacing(4);
    for (index, profile) in state.profiles().into_iter().enumerate() {
        let label = match &profile {
            Profile::Version(id) => (*id).to_owned(),
            Profile::Modpack { name, minecraft } => format!("{name} · Minecraft {minecraft}"),
        };
        let selected = state.browse_profile.as_ref() == Some(&profile);
        entries = entries
            .push(action(state, Control::ProfileTarget(index), text(label), selected).width(Fill));
    }
    let panel = container(
        column![
            row![
                bold("Install into", 18),
                Space::new().width(Fill),
                action(state, Control::CloseProfiles, text("X"), false)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            scrollable(entries).height(300)
        ]
        .spacing(12),
    )
    .width(380)
    .padding(20)
    .style(|_| surface(PANEL, EDGE, 12.));
    let backdrop =
        mouse_area(container(Space::new().width(Fill).height(Fill)).style(|_| {
            container::Style::default().background(iced::Color::BLACK.scale_alpha(0.65))
        }))
        .on_press(Message::Press(Control::CloseProfiles));

    stack![
        opaque(backdrop),
        container(opaque(panel)).center(Fill).padding(16)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

pub(super) fn version_popup(state: &State, index: usize) -> View {
    use crate::catalog::{families, patches};
    use iced::widget::{mouse_area, opaque};

    let family = families().nth(index).unwrap();
    let header = row![
        bold(family.cover, 24),
        text(family.title).size(15).color(SUB),
        Space::new().width(Fill),
        action(state, Control::CloseVersions, text("Close"), false)
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let releases = row(patches(family.cover).map(|(i, release)| {
        action(
            state,
            Control::Version(i),
            container(text(release.id)).center_x(Fill),
            i == state.selected,
        )
        .width(114)
        .into()
    }))
    .spacing(8)
    .wrap();
    let panel = container(column![header, releases].spacing(14))
        .width(Fill)
        .max_width(432)
        .padding(20)
        .style(|_| surface(PANEL, EDGE, 12.));
    let backdrop =
        mouse_area(container(Space::new().width(Fill).height(Fill)).style(|_| {
            container::Style::default().background(iced::Color::BLACK.scale_alpha(0.65))
        }))
        .on_press(Message::Press(Control::CloseVersions));

    stack![
        opaque(backdrop),
        container(opaque(panel)).center(Fill).padding(16)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}
