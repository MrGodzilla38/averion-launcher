pub(crate) mod background;
mod game;
pub(crate) mod installation;
mod profile_skin;
mod recently_played;
pub(crate) mod state;
mod version_selection;
pub(crate) mod window_preferences;

use crate::{
    browse,
    catalog::VERSIONS,
    download::Download,
    game_directory::GameDirectory,
    launch, logger,
    message::{Control, Message, Page, VersionsTab},
    mojang::Mojang,
    presence, ui,
};
use iced::{
    Element, Subscription, Task,
    widget::operation::{self, RelativeOffset},
    window,
};
use state::State;
use std::{sync::Arc, time::Instant};

pub const COMPACT_WIDTH: u32 = 1060;
const DURATION: f32 = 0.18;

struct Transition {
    progress: f32,
    start: Instant,
}

#[derive(Default)]
pub struct Launcher {
    state: State,
    transition: Option<Transition>,
    background: background::Background,
    mojang: Mojang,
    close_after_activity: Option<window::Id>,
    read_local_started: bool,
    sign_in_cancel: Option<futures::channel::oneshot::Sender<()>>,
    selection_directory: Option<GameDirectory>,
    presence: presence::Presence,
}

enum AccountMutation {
    SaveOffline(String),
    Select(crate::account::Account),
    Remove(crate::account::Account),
}

impl Launcher {
    pub(crate) fn boot() -> Self {
        Self::with_version_selection(GameDirectory::discover())
    }

    fn with_version_selection(directory: std::io::Result<GameDirectory>) -> Self {
        let mut launcher = Self::default();
        match directory {
            Ok(directory) => {
                match version_selection::restore_or_initialize(&directory) {
                    Ok(selected) => launcher.state.selected = selected,
                    Err(error) => {
                        launcher.state.version_selection_error =
                            Some(format!("Could not restore the selected version ({error})."));
                    }
                }
                match recently_played::load(&directory) {
                    Ok(history) => {
                        if let Some(recent) = history.first()
                            && let Some(index) =
                                VERSIONS.iter().position(|version| version.id == *recent)
                        {
                            launcher.state.selected = index;
                        }
                        launcher.state.recently_played = history;
                    }
                    Err(error) => {
                        launcher.state.recent_played_error =
                            Some(format!("Could not restore played versions ({error})."));
                    }
                }
                launcher.state.start_maximized = window_preferences::load(&directory);
                launcher.state.maximized = launcher.state.start_maximized;
                match crate::modpacks::load(&directory) {
                    Ok(packs) => launcher.state.modpacks = packs,
                    Err(error) => {
                        launcher.state.modpack_status =
                            format!("Could not load modpacks ({error}).")
                    }
                }
                launcher.selection_directory = Some(directory);
            }
            Err(error) => {
                launcher.state.version_selection_error = Some(format!(
                    "Could not find the Averion data directory ({error})."
                ));
            }
        }
        launcher
    }

    fn press(&mut self, control: Control) {
        let selecting = match control {
            Control::Version(_) => self.state.version_family.is_some(),
            Control::HomeVersion(_) => true,
            _ => false,
        };
        self.state.press(control);
        // Both pointer presses and keyboard activation reach this path, so the
        // Discord toggle applies here once the new state is known.
        if control == Control::Presence {
            self.presence.update(self.presence_scene());
        }
        if selecting
            && self.state.version_family.is_none()
            && let Some(directory) = &self.selection_directory
        {
            self.state.version_selection_error =
                version_selection::save(directory, VERSIONS[self.state.selected].id)
                    .err()
                    .map(|error| format!("Could not save the selected version ({error})."));
        }
    }

    /// Starts a validated plan from an installation workflow.
    pub fn start_downloads(&mut self, plan: Vec<Download>) -> Task<Message> {
        if !self.state.home_action_enabled() {
            return Task::none();
        }
        self.state
            .installation
            .start(Arc::from(plan))
            .map_or_else(Task::none, |events| {
                Task::run(events, Message::Installation)
            })
    }

    fn home_action(&mut self) -> Task<Message> {
        if self.state.page != Page::Home || !self.state.home_action_enabled() {
            return Task::none();
        }
        let version = VERSIONS[self.state.selected].id;
        let repairing = self.state.launch.version == Some(version) && self.state.launch.repair;
        if self.state.installed.contains(version) && !repairing {
            if self
                .state
                .client_update
                .as_ref()
                .is_some_and(|update| update.version == version)
            {
                return self.install_selected(version, false);
            }
            if self.state.accounts.active().is_none() {
                self.state.focus = Control::Profile;
                return operation::snap_to("body", RelativeOffset::START);
            }
            self.state.launch.start(version);
            if self
                .state
                .accounts
                .active()
                .is_some_and(|account| account.auth() == crate::account::Auth::Microsoft)
            {
                self.state.launch.status =
                    format!("Checking Minecraft {version} files and Microsoft session…");
            }
            self.state.focus = Control::VersionPreview;
            return Task::run(launch::start(version), Message::Launch);
        }
        self.install_selected(version, repairing)
    }

    fn install_selected(&mut self, version: &'static str, repairing: bool) -> Task<Message> {
        let Some(events) =
            self.state
                .installation
                .start_selected(version, repairing, self.mojang.clone())
        else {
            return Task::none();
        };
        if repairing {
            self.state.installed.remove(version);
        }
        if self.state.launch.version == Some(version) {
            self.state.launch = game::Launch::default();
        }
        self.state.focus = Control::DownloadAction;
        Task::run(events, Message::Installation)
    }

    fn mods_action(&mut self, control: Control) -> Task<Message> {
        if self.state.page != Page::Mods {
            return Task::none();
        }
        let version = VERSIONS[self.state.selected].id;
        if control == Control::UpdateFabric {
            if !self.state.home_action_enabled() || !self.state.installed.contains(version) {
                return Task::none();
            }
            self.state.navigate(Page::Home);
            return self.install_selected(version, false);
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    game::open_mods(version, control == Control::BrowseMods)
                })
                .await
                .unwrap_or_else(|_| Err("Could not open the mods location.".into()))
            },
            Message::ModsOpened,
        )
    }

    fn browse_action(&mut self, control: Control) -> Task<Message> {
        if self.state.page != Page::Mods {
            return Task::none();
        }
        match control {
            Control::SearchMods | Control::ModsKind(_) => self.browse_search(),
            Control::ModsResult(_) | Control::ProfileTarget(_) => self.browse_open(),
            Control::InstallVersion(index) => self.browse_install(index),
            Control::BrowseConfirm => {
                let dependencies = std::mem::take(&mut self.state.browse_dependencies);
                match self.state.browse_pending.take() {
                    Some(version) => self.browse_start(version, dependencies),
                    None => Task::none(),
                }
            }
            Control::BrowseDependency(_) => Task::none(),
            _ => Task::none(),
        }
    }

    fn browse_search(&mut self) -> Task<Message> {
        if !self.state.home_action_enabled() {
            return Task::none();
        }
        let https = self.mojang.https();
        let kind = self.state.browse_kind;
        let query = self.state.browse_query.clone();
        let game = self
            .state
            .browse_profile
            .as_ref()
            .map(|profile| profile.game_version().to_owned());
        self.state.browse_detail = None;
        self.state.browse_versions.clear();
        self.state.browse_versions_status.clear();
        self.state.browse_status = "Searching Modrinth…".into();
        let request = query.clone();
        Task::perform(
            async move { browse::search(&https, kind, &request, game.as_deref()).await },
            move |result| Message::BrowseResults(kind, query, result),
        )
    }

    fn browse_icons(&self) -> Task<Message> {
        let https = self.mojang.https();
        let kind = self.state.browse_kind;
        let query = self.state.browse_query.clone();
        let hits = self.state.browse_hits.clone();
        Task::perform(
            async move { browse::icons(&https, &hits).await },
            move |icons| Message::BrowseIcons(kind, query, icons),
        )
    }

    fn browse_open(&mut self) -> Task<Message> {
        if self.state.browse_profile.is_none() {
            self.state.browse_versions.clear();
            self.state.browse_versions_status =
                "Choose a profile to list compatible versions.".into();
            return Task::none();
        }
        let Some(slug) = self
            .state
            .browse_detail
            .as_ref()
            .map(|hit| hit.slug.clone())
        else {
            return Task::none();
        };
        self.browse_fetch(&slug)
    }

    fn browse_fetch(&mut self, slug: &str) -> Task<Message> {
        let Some(profile) = self.state.browse_profile.clone() else {
            return Task::none();
        };
        let https = self.mojang.https();
        let kind = self.state.browse_kind;
        let game = profile.game_version().to_owned();
        let slug = slug.to_owned();
        let request = slug.clone();
        self.state.browse_versions.clear();
        self.state.browse_versions_status = "Loading versions…".into();
        Task::perform(
            async move { browse::versions(&https, kind, &request, &game).await },
            move |result| Message::BrowseVersions(slug, result),
        )
    }

    fn browse_install(&mut self, index: usize) -> Task<Message> {
        if !self.state.home_action_enabled() {
            return Task::none();
        }
        let Some(profile) = self.state.browse_profile.clone() else {
            self.state.browse_versions_status = "Choose a profile first.".into();
            return Task::none();
        };
        let Some(version) = self.state.browse_versions.get(index).cloned() else {
            return Task::none();
        };
        let Some(directory) = self.selection_directory.clone() else {
            return Task::none();
        };
        let https = self.mojang.https();
        let kind = self.state.browse_kind;
        self.state.browse_status = String::new();
        self.state.browse_dependencies.clear();
        self.state.browse_pending = None;
        let target = version.clone();
        let target_profile = profile.clone();
        Task::perform(
            async move {
                browse::dependencies(&https, &directory, kind, Some(&profile), &version).await
            },
            move |result| Message::BrowseDependencies(target_profile, target, result),
        )
    }

    fn browse_start(
        &mut self,
        version: browse::ProjectVersion,
        dependencies: Vec<browse::ResolvedDependency>,
    ) -> Task<Message> {
        let Some(profile) = self.state.browse_profile.clone() else {
            self.state.browse_versions_status = "Choose a profile first.".into();
            return Task::none();
        };
        let Some(file) = browse::primary_file(&version).cloned() else {
            return Task::none();
        };
        let Some(directory) = self.selection_directory.clone() else {
            return Task::none();
        };
        let https = self.mojang.https();
        let kind = self.state.browse_kind;
        self.state.browse_status = String::new();
        self.state.browse_dependencies.clear();
        self.state.browse_pending = None;
        Task::perform(
            async move {
                browse::install(
                    &https,
                    &directory,
                    kind,
                    Some(&profile),
                    &file,
                    &dependencies,
                )
                .await
            },
            move |result| Message::BrowseInstalled(kind, result),
        )
    }

    fn browse_load_modpacks(&self) -> Task<Message> {
        let Some(directory) = self.selection_directory.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    crate::modpacks::load(&directory).map_err(|error| error.to_string())
                })
                .await
                .unwrap_or_else(|_| Err("Could not update modpacks.".into()))
            },
            Message::BrowseModpacks,
        )
    }

    fn sync_mods(&self, version: Option<&'static str>) -> Task<Message> {
        let Some(directory) = self.selection_directory.clone() else {
            return Task::none();
        };
        let versions: Vec<&'static str> = match version {
            Some(version) => vec![version],
            None => self.state.installed.iter().copied().collect(),
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    match version {
                        Some(version) => crate::mods::sync(&directory, version),
                        None => crate::mods::sync_all(&directory, &versions),
                    }
                    .map_err(|error| error.to_string())
                })
                .await
                .unwrap_or_else(|_| Err("Could not update installed mods.".into()))
            },
            Message::ModsSynced,
        )
    }

    fn modpack_action(&mut self, control: Control) -> Task<Message> {
        if self.state.page != Page::Versions
            || self.state.versions_tab != VersionsTab::Modpack
            || self.state.modpack_dialog.is_none()
            || !self.state.home_action_enabled()
        {
            return Task::none();
        }
        let Some(directory) = self.selection_directory.clone() else {
            return Task::none();
        };
        let name = self.state.modpack_name.clone();
        let path = self.state.modpack_path.clone();
        let version = VERSIONS[self.state.modpack_version].id;
        let creating = control == Control::CreateModpack;
        let success = if creating {
            "Modpack created."
        } else {
            "Modpack imported."
        };
        self.state.focus = control;
        let https = self.mojang.https();
        Task::perform(
            async move {
                if creating {
                    tokio::task::spawn_blocking(move || {
                        crate::modpacks::create(&directory, &name, version)
                            .map_err(|error| error.to_string())
                    })
                    .await
                    .unwrap_or_else(|_| Err("Could not update modpacks.".into()))
                } else {
                    crate::modpacks::install(&https, &directory, std::path::Path::new(path.trim()))
                        .await
                }
            },
            move |result| Message::ModpacksUpdated(result, success),
        )
    }

    fn download_action(&mut self) -> Task<Message> {
        if self.state.page != Page::Home || self.state.launch.active() {
            return Task::none();
        }
        self.state.installation.cancel();
        let task = self
            .state
            .installation
            .retry()
            .map_or_else(Task::none, |events| {
                Task::run(events, Message::Installation)
            });
        self.state.focus = if self.state.installation.has_action() {
            Control::DownloadAction
        } else {
            Control::Details
        };
        task
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Press(_) => self.state.focus_visible = false,
            Message::Focus(_) | Message::Activate => self.state.focus_visible = true,
            _ => {}
        }
        let reselect = matches!(
            message,
            Message::Press(Control::Version(_) | Control::HomeVersion(_))
        );
        let previous_page = self.state.page;
        let task = self.update_state(message);
        let check = reselect.then(|| self.check_client_update());
        let names: Vec<&str> = if self.state.page == Page::Accounts {
            // The gallery shows every saved account, so every portrait loads.
            self.state
                .accounts
                .entries
                .iter()
                .map(crate::account::Account::name)
                .collect()
        } else {
            self.state
                .accounts
                .active()
                .map(crate::account::Account::name)
                .into_iter()
                .collect()
        };
        let skin = self.state.skin.sync(
            self.state.page == Page::Accounts && previous_page != Page::Accounts,
            &names,
        );
        let mut tasks = vec![task];
        if let Some(check) = check {
            tasks.push(check);
        }
        if !skin.is_empty() {
            tasks.push(Task::batch(skin));
        }
        Task::batch(tasks)
    }

    /// Asks GitHub for the newest Averion Client release in the background;
    /// the result arrives as `Message::ClientUpdate`.
    fn check_client_update(&self) -> Task<Message> {
        let version = VERSIONS[self.state.selected].id;
        let mojang = self.mojang.clone();
        Task::perform(
            async move {
                let directory = GameDirectory::discover().ok()?;
                mojang.check_client_update(&directory, version).await
            },
            Message::ClientUpdate,
        )
    }

    fn update_state(&mut self, message: Message) -> Task<Message> {
        let previous = self.family();
        let page = self.state.page;
        match message {
            Message::ToggleDetails => {
                if self.state.page != Page::Home {
                    self.state.navigate(Page::Home);
                }
                self.state.toggle_details();
                self.state.focus = Control::Details;
            }
            Message::Press(Control::StartDownload) => return self.home_action(),
            Message::Press(Control::DownloadAction) => return self.download_action(),
            Message::Press(Control::StartMaximized) => return self.start_maximized(),
            Message::Press(
                control @ (Control::SaveOffline
                | Control::MicrosoftSignIn
                | Control::MicrosoftDeviceSignIn
                | Control::OpenDeviceVerification
                | Control::CopyDeviceCode
                | Control::OpenLiveSignIn
                | Control::CompleteLiveSignIn
                | Control::CancelLiveSignIn
                | Control::CancelMicrosoftSignIn
                | Control::SelectAccount(_)
                | Control::RemoveAccount(_)
                | Control::CreateAccount
                | Control::CloseAccountMenu
                | Control::OfflineProfile
                | Control::CloseOfflineForm),
            ) => return self.account_action(control),
            Message::Press(
                control @ (Control::UpdateFabric | Control::OpenModsFolder | Control::BrowseMods),
            ) => {
                return self.mods_action(control);
            }
            Message::Press(control @ (Control::CreateModpack | Control::ImportModpack)) => {
                return self.modpack_action(control);
            }
            Message::Activate
                if matches!(
                    self.state.focus,
                    Control::UpdateFabric | Control::OpenModsFolder | Control::BrowseMods
                ) =>
            {
                return self.mods_action(self.state.focus);
            }
            Message::Activate
                if matches!(
                    self.state.focus,
                    Control::CreateModpack | Control::ImportModpack
                ) =>
            {
                return self.modpack_action(self.state.focus);
            }
            Message::Activate
                if matches!(
                    self.state.focus,
                    Control::ModpackName | Control::ModpackPath
                ) =>
            {
                let id = if self.state.focus == Control::ModpackName {
                    "modpack-name"
                } else {
                    "modpack-path"
                };
                return operation::focus(id);
            }
            Message::ModsOpened(result) => {
                self.state.mods_status = result.err().unwrap_or_default();
                return Task::none();
            }
            Message::ModsSynced(result) => {
                self.state.mods_status = result.err().unwrap_or_default();
                return Task::none();
            }
            Message::ModpackNameChanged(name) => {
                self.state.focus = Control::ModpackName;
                self.state.modpack_name = name;
                self.state.modpack_status.clear();
                return Task::none();
            }
            Message::ModpackPathChanged(path) => {
                self.state.focus = Control::ModpackPath;
                self.state.modpack_path = path;
                self.state.modpack_status.clear();
                return Task::none();
            }
            Message::ModpackVersion(id) => {
                if let Some(index) = VERSIONS.iter().position(|version| version.id == id) {
                    self.state.modpack_version = index;
                }
                return Task::none();
            }
            Message::BrowseQueryChanged(query) => {
                self.state.focus = Control::BrowseQuery;
                self.state.browse_query = query;
                self.state.browse_status.clear();
                return Task::none();
            }
            Message::BrowseResults(kind, query, result) => {
                if self.state.browse_kind != kind || self.state.browse_query != query {
                    return Task::none();
                }
                self.state.browse_status.clear();
                match result {
                    Ok(hits) => {
                        self.state.browse_hits = hits;
                        self.state.browse_icons.clear();
                        return self.browse_icons();
                    }
                    Err(error) => {
                        self.state.browse_hits.clear();
                        self.state.browse_icons.clear();
                        self.state.browse_status = error;
                    }
                }
                return Task::none();
            }
            Message::BrowseIcons(kind, query, icons) => {
                if self.state.browse_kind != kind || self.state.browse_query != query {
                    return Task::none();
                }
                self.state.browse_icons = icons
                    .into_iter()
                    .filter_map(|(slug, bytes)| Some((slug, crate::ui::art::project_icon(&bytes)?)))
                    .collect();
                return Task::none();
            }
            Message::BrowseVersions(slug, result) => {
                let open = self
                    .state
                    .browse_detail
                    .as_ref()
                    .is_some_and(|hit| hit.slug == slug);
                if !open {
                    return Task::none();
                }
                self.state.browse_versions.clear();
                self.state.browse_dependencies.clear();
                self.state.browse_pending = None;
                self.state.browse_versions_status = match result {
                    Ok(versions) if versions.is_empty() => {
                        "No release matches this profile yet.".into()
                    }
                    Ok(versions) => {
                        self.state.browse_versions = versions;
                        String::new()
                    }
                    Err(error) => error,
                };
                return Task::none();
            }
            Message::BrowseDependencies(profile, version, result) => {
                if self.state.browse_profile.as_ref() != Some(&profile) {
                    return Task::none();
                }
                return match result {
                    Ok(dependencies) => {
                        if dependencies.iter().any(|entry| !entry.selected) {
                            self.state.browse_versions_status.clear();
                            self.state.browse_dependencies = dependencies;
                            self.state.browse_pending = Some(version);
                            Task::none()
                        } else {
                            self.browse_start(version, dependencies)
                        }
                    }
                    Err(error) => {
                        self.state.browse_versions_status = error;
                        Task::none()
                    }
                };
            }
            Message::BrowseInstalled(kind, result) => {
                match &result {
                    Ok(message) => {
                        self.state.browse_status = message.clone();
                        if kind == crate::browse::Kind::Modpack {
                            return self.browse_load_modpacks();
                        }
                    }
                    Err(error) => self.state.browse_status = error.clone(),
                }
                return Task::none();
            }
            Message::BrowseModpacks(result) => {
                if let Ok(packs) = result {
                    self.state.modpacks = packs;
                }
                return Task::none();
            }
            Message::ModpacksUpdated(result, success) => {
                match result {
                    Ok(packs) => {
                        self.state.modpacks = packs;
                        self.state.modpack_status = success.into();
                        self.state.modpack_name.clear();
                        self.state.modpack_path.clear();
                        self.state.modpack_dialog = None;
                    }
                    Err(error) => self.state.modpack_status = error,
                }
                if !self.state.tabs().contains(&self.state.focus) {
                    self.state.focus = Control::ModpackTab;
                }
                return Task::none();
            }
            Message::Press(Control::WindowClose) => {
                return match self.state.window {
                    Some(id) => self.update_state(Message::CloseRequested(id)),
                    None => Task::none(),
                };
            }
            Message::Press(control) if control.is_window_control() => {
                return self.window_control(control);
            }
            Message::DragWindow => {
                return match self.state.window {
                    Some(id) => window::drag(id),
                    None => Task::none(),
                };
            }
            Message::Press(
                control @ (Control::SearchMods
                | Control::ModsKind(_)
                | Control::ModsResult(_)
                | Control::ModsBack
                | Control::InstallVersion(_)
                | Control::BrowseDependency(_)
                | Control::BrowseConfirm
                | Control::OpenProfiles
                | Control::ProfileTarget(_)
                | Control::CloseProfiles),
            ) => {
                self.press(control);
                return self.browse_action(control);
            }
            Message::Press(control) => self.press(control),
            Message::Focus(backwards) => {
                self.state.cycle(backwards);
                if self.state.page == Page::Accounts {
                    let target = match self.state.focus {
                        Control::OfflineName => "offline-name",
                        Control::LiveRedirectInput => "live-redirect-input",
                        _ => "unfocused",
                    };
                    // The detail dialogs are centred overlays and the gallery
                    // sits near the top of a short page, so the body never
                    // needs scrolling while tabbing through this page.
                    return Task::batch([
                        operation::focus(target),
                        operation::snap_to("body", RelativeOffset::START),
                    ]);
                }
            }
            Message::Activate
                if matches!(
                    self.state.focus,
                    Control::SaveOffline
                        | Control::MicrosoftSignIn
                        | Control::MicrosoftDeviceSignIn
                        | Control::OpenDeviceVerification
                        | Control::CopyDeviceCode
                        | Control::OpenLiveSignIn
                        | Control::CompleteLiveSignIn
                        | Control::CancelLiveSignIn
                        | Control::CancelMicrosoftSignIn
                        | Control::SelectAccount(_)
                        | Control::RemoveAccount(_)
                        | Control::CreateAccount
                        | Control::CloseAccountMenu
                        | Control::OfflineProfile
                        | Control::CloseOfflineForm
                ) =>
            {
                return self.account_action(self.state.focus);
            }
            Message::Activate if self.state.focus == Control::OfflineName => {
                return operation::focus("offline-name");
            }
            Message::Activate if self.state.focus == Control::LiveRedirectInput => {
                return operation::focus("live-redirect-input");
            }
            Message::OfflineNameChanged(name) => {
                self.state.focus = Control::OfflineName;
                self.state.account_input = name;
                if !self.state.account_busy {
                    self.state.account_status.clear();
                }
                return Task::none();
            }
            Message::LiveRedirectChanged(value) => {
                self.state.focus = Control::LiveRedirectInput;
                self.state.live_redirect_input = value;
                if !self.state.account_busy {
                    self.state.account_status.clear();
                }
                return Task::none();
            }
            Message::AccountProgress(stage) => {
                if self.state.sign_in_cancellable
                    || stage == crate::account::microsoft::Stage::Saving
                {
                    self.state.account_status = stage.status().into();
                }
                if stage == crate::account::microsoft::Stage::Saving {
                    self.state.sign_in_cancellable = false;
                    self.state.device_code = None;
                }
                return Task::none();
            }
            Message::DeviceCodePrompt(info) => {
                if self.state.sign_in_cancellable {
                    self.state.device_code = Some(info);
                    self.state.account_status =
                        crate::account::microsoft::Stage::DeviceCode.status().into();
                    self.state.focus = Control::CopyDeviceCode;
                }
                return Task::none();
            }
            Message::AccountsUpdated(result, success) => {
                self.state.account_busy = false;
                self.state.sign_in_cancellable = false;
                self.state.device_code = None;
                self.sign_in_cancel.take();
                match result {
                    Ok(accounts) => {
                        self.state.accounts = accounts;
                        self.state.account_status = success.into();
                        // The save that ran through the form finished with it.
                        self.state.offline_form_open = false;
                        self.state.account_input.clear();
                    }
                    Err(error) => self.state.account_status = error,
                }
                if !self.state.tabs().contains(&self.state.focus) {
                    self.state.focus = if self.state.page == Page::Accounts {
                        Control::CreateAccount
                    } else {
                        Control::Profile
                    };
                }
                return self
                    .close_after_activity
                    .take()
                    .map_or_else(Task::none, window::close);
            }
            Message::ProfileSkinReady(request, result) => {
                self.state.skin.complete(request, result);
                return Task::none();
            }
            Message::LocalReady(versions, accounts) => {
                self.state.loading_local = false;
                self.state.installed.extend(versions);
                match accounts {
                    Ok(accounts) => {
                        if let Some(account) = accounts
                            .active()
                            .filter(|account| account.auth() == crate::account::Auth::Offline)
                        {
                            self.state.account_input = account.name().into();
                        }
                        self.state.accounts = accounts;
                    }
                    Err(error) => self.state.account_status = error,
                }
                return Task::batch([self.check_client_update(), self.sync_mods(None)]);
            }
            Message::ClientUpdate(update) => {
                self.state.client_update = update;
                return Task::none();
            }
            Message::Launch(event) => {
                let started = matches!(&event, launch::Event::Started { .. });
                if let launch::Event::Started {
                    profile: Some(profile),
                    ..
                } = &event
                {
                    self.state.accounts.update_profile(profile.clone());
                }
                if started && let Some(version) = self.state.launch.version {
                    if let Some(index) = VERSIONS.iter().position(|entry| entry.id == version) {
                        self.state.selected = index;
                    }
                    match self.selection_directory.as_ref() {
                        Some(directory) => {
                            match recently_played::record(
                                directory,
                                &self.state.recently_played,
                                version,
                            ) {
                                Ok(history) => {
                                    self.state.recently_played = history;
                                    self.state.recent_played_error = None;
                                }
                                Err(error) => {
                                    self.state.recently_played = recently_played::prepend(
                                        &self.state.recently_played,
                                        version,
                                    );
                                    self.state.recent_played_error =
                                        Some(format!("Could not save played versions ({error})."));
                                }
                            }
                            self.state.version_selection_error =
                                version_selection::save(directory, version)
                                    .err()
                                    .map(|error| {
                                        format!("Could not save the selected version ({error}).")
                                    });
                        }
                        None => {
                            self.state.recently_played =
                                recently_played::prepend(&self.state.recently_played, version);
                        }
                    }
                }
                self.state.launch.update(event);
                self.presence.update(self.presence_scene());
                if !self.state.launch.active() {
                    self.state.closing_after_game = false;
                }
                if !self.state.launch.active()
                    && let Some(id) = self.close_after_activity.take()
                {
                    return Task::batch([
                        window::close(id),
                        self.background.refresh(self.family()),
                    ]);
                }
                return self.background.refresh(self.family());
            }
            Message::Activate
                if matches!(
                    self.state.focus,
                    Control::SearchMods
                        | Control::ModsKind(_)
                        | Control::ModsResult(_)
                        | Control::ModsBack
                        | Control::InstallVersion(_)
                        | Control::OpenProfiles
                        | Control::ProfileTarget(_)
                        | Control::CloseProfiles
                ) =>
            {
                return self.update_state(Message::Press(self.state.focus));
            }
            Message::Activate if self.state.focus == Control::BrowseQuery => {
                return operation::focus("browse-query");
            }
            Message::Activate if self.state.focus.is_window_control() => {
                return self.window_control(self.state.focus);
            }
            Message::Activate if self.state.focus == Control::StartDownload => {
                return self.home_action();
            }
            Message::Activate if self.state.focus == Control::DownloadAction => {
                return self.download_action();
            }
            Message::Activate if self.state.focus == Control::StartMaximized => {
                return self.start_maximized();
            }
            Message::Activate => self.press(self.state.focus),
            Message::Escape
                if self.state.page == Page::Accounts && self.state.account_menu_open =>
            {
                return self.account_action(Control::CloseAccountMenu);
            }
            Message::Escape
                if self.state.page == Page::Accounts
                    && self.state.offline_form_open
                    && !self.state.account_busy =>
            {
                return self.account_action(Control::CloseOfflineForm);
            }
            Message::Escape
                if self.state.page == Page::Accounts && self.state.sign_in_cancellable =>
            {
                self.cancel_sign_in();
                return Task::none();
            }
            Message::Escape
                if self.state.page == Page::Accounts
                    && self.state.live_sign_in_open
                    && !self.state.account_busy =>
            {
                self.cancel_live_sign_in();
                return Task::none();
            }
            Message::Escape if self.state.profile_chooser => {
                self.state.press(Control::CloseProfiles);
                return Task::none();
            }
            Message::Escape if self.state.modpack_dialog.is_some() => {
                self.state.press(Control::ModpackClose);
                return Task::none();
            }
            Message::Escape => {
                if self.state.version_family.is_some() {
                    self.state.press(Control::CloseVersions);
                }
            }
            Message::WindowOpened(id, size) => {
                self.state.window = Some(id);
                self.state.size = size;
                self.background.size = size;
                self.state.resize(size.width < COMPACT_WIDTH as f32);
                let scale = window::scale_factor(id).map(Message::Rescale);
                if self.read_local_started {
                    return scale;
                }
                self.read_local_started = true;
                self.state.loading_local = true;
                self.presence.start(self.presence_scene());
                let local = Task::perform(
                    async {
                        tokio::task::spawn_blocking(game::read_local)
                            .await
                            .unwrap_or_else(|_| {
                                (
                                    Vec::new(),
                                    Err("Could not read local launcher data.".into()),
                                )
                            })
                    },
                    |(versions, account)| Message::LocalReady(versions, account),
                );
                return Task::batch([scale, local]);
            }
            Message::Resize(size) => {
                self.state.size = size;
                self.background.size = size;
                self.state.resize(size.width < COMPACT_WIDTH as f32);
                return self.background.refresh(self.family());
            }
            Message::Rescale(scale) => {
                self.background.scale = Some(scale);
                return self.background.refresh(self.family());
            }
            Message::BackgroundReady(key, handle) => {
                return self.background.complete(key, handle, self.family());
            }
            Message::CloseRequested(id) => {
                if self.state.account_busy {
                    self.close_after_activity = Some(id);
                    self.cancel_sign_in();
                    return Task::none();
                }
                if self.state.launch.active() {
                    self.state.closing_after_game = true;
                    self.close_after_activity = Some(id);
                    self.state.navigate(Page::Home);
                    return Task::none();
                }
                if self.state.installation.is_active() {
                    self.close_after_activity = Some(id);
                    self.state.installation.cancel();
                    return Task::none();
                }
                return window::close(id);
            }
            Message::Installation(event) => {
                let finished = matches!(event, installation::Event::Finished(_));
                let mut synced = Task::none();
                if let Some((version, runtime)) = self.state.installation.update(event) {
                    self.state.installed.insert(version);
                    self.state.java = Some((version, runtime));
                    // A successful install consumed the pending update.
                    self.state.client_update = None;
                    if self.state.launch.version == Some(version) {
                        self.state.launch = game::Launch::default();
                    }
                    synced = self.sync_mods(Some(version));
                }
                if self.state.focus == Control::DownloadAction
                    && !self.state.installation.has_action()
                {
                    self.state.focus = Control::Details;
                }
                if finished && let Some(id) = self.close_after_activity.take() {
                    return Task::batch([window::close(id), synced]);
                }
                return synced;
            }
            Message::Frame(now) => {
                if let Some(anim) = &mut self.transition {
                    anim.progress = (now.saturating_duration_since(anim.start).as_secs_f32()
                        / DURATION)
                        .min(1.);
                    if anim.progress >= 1. {
                        self.transition = None;
                    }
                }
            }
        }
        if !self.state.motion {
            self.transition = None;
        } else if page != self.state.page {
            self.transition = Some(Transition {
                progress: 0.,
                start: Instant::now(),
            });
        }
        let refresh = if previous != self.family() {
            self.background.refresh(self.family())
        } else {
            Task::none()
        };
        if matches!(
            message,
            Message::ToggleDetails | Message::Focus(_) | Message::Activate | Message::Press(_)
        ) {
            let position = match (self.state.page, self.state.focus) {
                (Page::Home, Control::News | Control::Details) => 1.,
                (Page::Versions, Control::VersionFamily(i)) => {
                    let columns = ui::version_columns(self.state.size);
                    let last_row = (crate::catalog::families().count() - 1) / columns;
                    (i / columns) as f32 / last_row.max(1) as f32
                }
                _ if page != self.state.page
                    || matches!(
                        self.state.focus,
                        Control::VersionPreview | Control::Nav(_) | Control::Profile
                    ) =>
                {
                    0.
                }
                _ => return refresh,
            };
            return Task::batch([
                refresh,
                operation::snap_to("body", RelativeOffset { x: 0., y: position }),
            ]);
        }
        refresh
    }
    fn account_action(&mut self, control: Control) -> Task<Message> {
        use crate::{account, game_directory::GameDirectory};

        if self.state.page != Page::Accounts {
            return Task::none();
        }
        // The creation menu and the offline form only change which transient
        // controls the page offers, so they never touch account data.
        match control {
            Control::CreateAccount => {
                if self.state.account_menu_open {
                    self.state.account_menu_open = false;
                    self.state.focus = Control::CreateAccount;
                    return Task::none();
                }
                self.state.account_menu_open = true;
                // Focus joins the menu at its first entry, so Tab starts
                // there instead of skipping an item.
                self.state.focus = if state::MICROSOFT_SIGN_IN_ENABLED {
                    Control::MicrosoftSignIn
                } else {
                    Control::OfflineProfile
                };
                // The panel is anchored under the button, so bring the button
                // back to the top of the page before it opens.
                return operation::snap_to("body", RelativeOffset::START);
            }
            Control::CloseAccountMenu => {
                self.state.account_menu_open = false;
                if !self.state.tabs().contains(&self.state.focus) {
                    self.state.focus = Control::CreateAccount;
                }
                return Task::none();
            }
            Control::OfflineProfile => {
                self.state.account_menu_open = false;
                self.state.offline_form_open = true;
                self.state.focus = Control::OfflineName;
                // The dialog is a centred overlay, so only the input needs
                // the keyboard focus, not a scrolled page position.
                return operation::focus("offline-name");
            }
            Control::CloseOfflineForm => {
                self.state.offline_form_open = false;
                if !self.state.tabs().contains(&self.state.focus) {
                    self.state.focus = Control::CreateAccount;
                }
                return Task::none();
            }
            _ => {}
        }
        if control == Control::CancelMicrosoftSignIn {
            self.cancel_sign_in();
            return Task::none();
        }
        if control == Control::CancelLiveSignIn {
            self.cancel_live_sign_in();
            return Task::none();
        }
        if control == Control::OpenLiveSignIn {
            if let Err(error) =
                account::microsoft::open_url(&account::microsoft::live_authorize_url())
            {
                self.state.account_status = error.to_string();
            }
            return Task::none();
        }
        if control == Control::CompleteLiveSignIn {
            return self.complete_live_sign_in();
        }
        if control == Control::OpenDeviceVerification {
            if let Some(info) = &self.state.device_code
                && let Err(error) = account::microsoft::open_url(&info.verification_uri)
            {
                self.state.account_status = error.to_string();
            }
            return Task::none();
        }
        if control == Control::CopyDeviceCode {
            if let Some(info) = &self.state.device_code {
                self.state.account_status = "Device code copied to clipboard.".into();
                return iced::clipboard::write(info.user_code.clone());
            }
            return Task::none();
        }
        if matches!(
            control,
            Control::MicrosoftSignIn | Control::MicrosoftDeviceSignIn
        ) {
            // The choice was made, so the menu is no longer needed.
            self.state.account_menu_open = false;
            return if state::MICROSOFT_SIGN_IN_ENABLED {
                self.sign_in(control == Control::MicrosoftDeviceSignIn)
            } else {
                Task::none()
            };
        }
        if !self.state.home_action_enabled() {
            return Task::none();
        }
        let mutation = match control {
            Control::SaveOffline => {
                let name = self.state.account_input.clone();
                if let Err(error) = account::validate_name(&name) {
                    self.state.account_status = format!("Invalid username. {error}.");
                    return Task::none();
                }
                AccountMutation::SaveOffline(name)
            }
            Control::SelectAccount(index) | Control::RemoveAccount(index) => {
                let Some(account) = self.state.accounts.entries.get(index).cloned() else {
                    return Task::none();
                };
                if matches!(control, Control::SelectAccount(_)) {
                    AccountMutation::Select(account)
                } else {
                    AccountMutation::Remove(account)
                }
            }
            _ => return Task::none(),
        };
        self.state.focus = control;
        self.state.account_busy = true;
        self.state.account_status = "Updating saved accounts…".into();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let directory = GameDirectory::discover()?;
                    match mutation {
                        AccountMutation::SaveOffline(name) => {
                            account::save_offline(&directory, &name)
                                .map(|accounts| (accounts, "Offline account saved."))
                                .map_err(Into::into)
                        }
                        AccountMutation::Select(account) => account::select(&directory, &account)
                            .map(|accounts| (accounts, "Active account changed."))
                            .map_err(Into::into),
                        AccountMutation::Remove(account) => account::remove(&directory, &account)
                            .map(|accounts| (accounts, "Account removed.")),
                    }
                })
                .await
                .unwrap_or(Err(account::microsoft::Error::Worker))
            },
            |result| match result {
                Ok((accounts, success)) => Message::AccountsUpdated(Ok(accounts), success),
                Err(error) => Message::AccountsUpdated(Err(error.to_string()), ""),
            },
        )
    }

    fn sign_in(&mut self, device_code: bool) -> Task<Message> {
        use crate::account::microsoft::{Error as MsError, SignInProgress};
        use futures::SinkExt;
        if self.state.account_busy {
            return Task::none();
        }
        self.state.focus = if device_code {
            Control::MicrosoftDeviceSignIn
        } else {
            Control::MicrosoftSignIn
        };
        let client_id = match &self.state.microsoft_client_id {
            Ok(client_id) => client_id.clone(),
            Err(MsError::MissingClientId) if !device_code => return self.start_live_sign_in(),
            Err(error) => {
                self.state.account_status = error.to_string();
                return Task::none();
            }
        };
        if !self.state.home_action_enabled() {
            self.state.account_status =
                "Wait for the current launcher activity to finish, then try Microsoft sign-in again."
                    .into();
            return Task::none();
        }
        let (sender, cancel) = crate::download::cancellation();
        self.sign_in_cancel = Some(sender);
        self.state.account_busy = true;
        self.state.sign_in_cancellable = true;
        self.state.device_code = None;
        self.state.live_sign_in_open = false;
        self.state.live_redirect_input.clear();
        self.state.focus = Control::CancelMicrosoftSignIn;
        self.state.account_status = "Opening Microsoft sign-in…".into();
        Task::run(
            iced::stream::channel(
                8,
                move |mut events: futures::channel::mpsc::Sender<Message>| async move {
                    let mut on_progress = |event| match event {
                        SignInProgress::Stage(stage) => {
                            let _ = events.try_send(Message::AccountProgress(stage));
                        }
                        SignInProgress::DeviceCode(info) => {
                            let _ = events.try_send(Message::DeviceCodePrompt(info));
                        }
                    };
                    let result = if device_code {
                        crate::account::microsoft::sign_in_with_device_code(
                            &client_id,
                            cancel,
                            &mut on_progress,
                        )
                        .await
                    } else {
                        crate::account::microsoft::sign_in(&client_id, cancel, &mut on_progress)
                            .await
                    }
                    .map_err(|error| error.to_string());
                    let _ = events
                        .send(Message::AccountsUpdated(result, "Microsoft account saved."))
                        .await;
                },
            ),
            std::convert::identity,
        )
    }

    fn start_live_sign_in(&mut self) -> Task<Message> {
        if !self.state.home_action_enabled() {
            self.state.account_status =
                "Wait for the current launcher activity to finish, then try Microsoft sign-in again."
                    .into();
            return Task::none();
        }
        self.state.live_sign_in_open = true;
        self.state.live_redirect_input.clear();
        self.state.focus = Control::LiveRedirectInput;
        let url = crate::account::microsoft::live_authorize_url();
        self.state.account_status = match crate::account::microsoft::open_url(&url) {
            Ok(()) => {
                "Sign in in your browser, then paste the redirected address bar URL or code below."
                    .into()
            }
            Err(_) => {
                "Could not open your browser automatically. Click 'Open login page', sign in, and paste the redirected URL or code below."
                    .into()
            }
        };
        operation::focus("live-redirect-input")
    }

    fn cancel_live_sign_in(&mut self) {
        self.state.live_sign_in_open = false;
        self.state.live_redirect_input.clear();
        self.state.account_status = "Microsoft sign-in cancelled.".into();
        // The menu that offered the flow is closed, so focus returns to the
        // button that opens it rather than an entry that no longer exists.
        self.state.focus = Control::CreateAccount;
    }

    fn complete_live_sign_in(&mut self) -> Task<Message> {
        use crate::account::microsoft::{Error as MsError, SignInProgress};
        use futures::SinkExt;
        if self.state.account_busy || !self.state.home_action_enabled() {
            return Task::none();
        }
        let input = std::mem::take(&mut self.state.live_redirect_input);
        match crate::account::microsoft::extract_live_code(&input) {
            Ok(_) => {}
            Err(MsError::Cancelled) => {
                self.state.live_sign_in_open = false;
                self.state.account_status = MsError::Cancelled.to_string();
                self.state.focus = Control::CreateAccount;
                return Task::none();
            }
            Err(_) => {
                self.state.live_redirect_input = input;
                self.state.account_status = format!(
                    "Paste the redirected {}?code=... URL or authorization code.",
                    crate::config::env::get("AVERION_MS_LIVE_REDIRECT_URI")
                );
                self.state.focus = Control::LiveRedirectInput;
                return operation::focus("live-redirect-input");
            }
        }
        let (sender, cancel) = crate::download::cancellation();
        self.sign_in_cancel = Some(sender);
        self.state.account_busy = true;
        self.state.sign_in_cancellable = true;
        self.state.live_sign_in_open = false;
        self.state.focus = Control::CancelMicrosoftSignIn;
        self.state.account_status = "Confirming Microsoft sign-in…".into();
        Task::run(
            iced::stream::channel(
                8,
                move |mut events: futures::channel::mpsc::Sender<Message>| async move {
                    let result = crate::account::microsoft::sign_in_with_live_code(
                        &input,
                        cancel,
                        |event| {
                            if let SignInProgress::Stage(stage) = event {
                                let _ = events.try_send(Message::AccountProgress(stage));
                            }
                        },
                    )
                    .await
                    .map_err(|error| error.to_string());
                    let _ = events
                        .send(Message::AccountsUpdated(result, "Microsoft account saved."))
                        .await;
                },
            ),
            std::convert::identity,
        )
    }

    fn cancel_sign_in(&mut self) {
        if self.state.sign_in_cancellable
            && let Some(sender) = self.sign_in_cancel.take()
        {
            let _ = sender.send(());
            self.state.sign_in_cancellable = false;
            self.state.device_code = None;
            self.state.account_status = "Cancelling Microsoft sign-in…".into();
        }
    }

    fn start_maximized(&mut self) -> Task<Message> {
        self.state.press(Control::StartMaximized);
        let enabled = self.state.start_maximized;
        self.state.maximized = enabled;
        if let Some(directory) = &self.selection_directory
            && let Err(error) = window_preferences::save(directory, enabled)
        {
            logger::error(&format!(
                "could not save the start-maximized setting: {error}"
            ));
        }
        match self.state.window {
            Some(id) => window::maximize(id, enabled),
            None => Task::none(),
        }
    }

    /// Minimizes or maximizes the window. Closing goes through
    /// `CloseRequested` so an install, a sign-in or a running game is not lost.
    fn window_control(&mut self, control: Control) -> Task<Message> {
        let Some(id) = self.state.window else {
            return Task::none();
        };
        match control {
            Control::WindowMinimize => window::minimize(id, true),
            Control::WindowMaximize => {
                self.state.maximized = !self.state.maximized;
                window::maximize(id, self.state.maximized)
            }
            _ => Task::none(),
        }
    }

    fn family(&self) -> &'static str {
        VERSIONS[self.state.selected].cover
    }

    /// The activity Discord should show right now: `None` while the Settings
    /// option is off, the game scene only once Minecraft is actually running.
    fn presence_scene(&self) -> Option<presence::Scene> {
        if !self.state.discord_presence {
            return None;
        }
        Some(
            match self
                .state
                .launch
                .version
                .filter(|_| self.state.launch.running)
            {
                Some(version) => presence::Scene::Game(version),
                None => presence::Scene::Launcher,
            },
        )
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let keys = iced::keyboard::listen().filter_map(ui::input::shortcut);
        let resize = window::events().filter_map(|(id, event)| match event {
            window::Event::Opened { size, .. } => Some(Message::WindowOpened(id, size)),
            window::Event::Resized(size) => Some(Message::Resize(size)),
            window::Event::Rescaled(scale) => Some(Message::Rescale(scale)),
            window::Event::CloseRequested => Some(Message::CloseRequested(id)),
            _ => None,
        });
        if self.transition.is_some() {
            Subscription::batch([keys, resize, iced::window::frames().map(Message::Frame)])
        } else {
            Subscription::batch([keys, resize])
        }
    }
    pub fn view(&self) -> Element<'_, Message> {
        ui::shell(
            &self.state,
            self.transition
                .as_ref()
                .map_or(1., |transition| transition.progress),
            self.background.handle(self.family()),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::microsoft::{Error as SignInError, Stage as SignInStage};

    #[test]
    fn startup_remembers_the_version_selected_by_pointer_or_keyboard() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        let mut launcher = Launcher::with_version_selection(Ok(directory.clone()));
        assert_eq!(launcher.state.selected, 0);
        let saved = directory.root().join("config/selected-version");
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), VERSIONS[0].id);

        for (id, keyboard) in [("1.20.1", false), ("1.21.10", true)] {
            let index = VERSIONS
                .iter()
                .position(|version| version.id == id)
                .unwrap();
            let family = crate::catalog::families()
                .position(|family| family.cover == VERSIONS[index].cover)
                .unwrap();
            let _ = launcher.update(Message::Press(Control::VersionPreview));
            let _ = launcher.update(Message::Press(Control::VersionFamily(family)));
            if keyboard {
                let _ = launcher.update(Message::Focus(false));
                assert_eq!(launcher.state.focus, Control::Version(index));
                let _ = launcher.update(Message::Activate);
            } else {
                let _ = launcher.update(Message::Press(Control::Version(index)));
            }
            assert_eq!(launcher.state.page, Page::Home);
            assert!(launcher.state.version_selection_error.is_none());
            assert_eq!(std::fs::read_to_string(&saved).unwrap(), id);

            launcher = Launcher::with_version_selection(Ok(directory.clone()));
            assert_eq!(launcher.state.selected, index);
            assert!(launcher.state.version_selection_error.is_none());
        }
    }

    #[test]
    fn successful_game_starts_persist_recent_history_and_restore_its_newest_release() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        let mut launcher = Launcher::with_version_selection(Ok(directory.clone()));
        let first = VERSIONS[3].id;
        let second = VERSIONS[1].id;

        for version in [first, second] {
            launcher.state.launch.start(version);
            let _ = launcher.update(Message::Launch(launch::Event::Started {
                log: "test.log".into(),
                profile: None,
            }));
        }

        assert_eq!(launcher.state.recently_played, [second, first]);
        assert_eq!(VERSIONS[launcher.state.selected].id, second);
        assert_eq!(
            std::fs::read_to_string(directory.root().join("config/recently-played")).unwrap(),
            format!("{second}\n{first}\n")
        );
        assert_eq!(
            std::fs::read_to_string(directory.root().join("config/selected-version")).unwrap(),
            second
        );

        let restored = Launcher::with_version_selection(Ok(directory));
        assert_eq!(restored.state.recently_played, [second, first]);
        assert_eq!(VERSIONS[restored.state.selected].id, second);
    }

    #[test]
    fn startup_preserves_unavailable_saved_versions_until_an_explicit_selection() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        directory.prepare_config().unwrap();
        let saved = directory.root().join("config/selected-version");
        std::fs::write(&saved, "99.1").unwrap();

        let mut launcher = Launcher::with_version_selection(Ok(directory));
        assert_eq!(launcher.state.selected, 0);
        assert!(launcher.state.version_selection_error.is_some());
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), "99.1");
        let _ = launcher.update(Message::Press(Control::Version(0)));
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), "99.1");

        let _ = launcher.update(Message::Press(Control::VersionPreview));
        let _ = launcher.update(Message::Press(Control::VersionFamily(0)));
        let _ = launcher.update(Message::Press(Control::Version(0)));
        assert!(launcher.state.version_selection_error.is_none());
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), VERSIONS[0].id);
    }

    #[test]
    fn microsoft_sign_in_controls_are_enabled_and_focusable() {
        let mut launcher = Launcher::default();
        launcher.state.navigate(Page::Accounts);
        launcher.state.microsoft_client_id = Ok("11111111-2222-3333-4444-555555555555".into());
        let _ = launcher.update(Message::Press(Control::CreateAccount));
        assert!(launcher.state.account_menu_open);
        // The menu is modal, so focus stays inside it until it closes.
        assert!(
            !launcher
                .state
                .tabs()
                .contains(&Control::Nav(Page::Accounts))
        );
        assert!(launcher.state.tabs().contains(&Control::MicrosoftSignIn));
        assert!(
            launcher
                .state
                .tabs()
                .contains(&Control::MicrosoftDeviceSignIn)
        );
        let task = launcher.update(Message::Press(Control::MicrosoftDeviceSignIn));
        assert!(!launcher.state.account_menu_open);
        assert_ne!(task.units(), 0);
        assert!(launcher.state.account_busy);
        assert!(launcher.state.sign_in_cancellable);

        let _ = launcher.update(Message::DeviceCodePrompt(
            crate::account::microsoft::DeviceCodeInfo {
                user_code: "ABCD-1234".into(),
                verification_uri: crate::config::env::get("AVERION_TEST_VERIFICATION_URI").into(),
            },
        ));
        assert!(launcher.state.device_code.is_some());
        assert!(launcher.state.tabs().contains(&Control::CopyDeviceCode));
        assert!(
            launcher
                .state
                .tabs()
                .contains(&Control::OpenDeviceVerification)
        );
        // The device-code dialog owns the cycle while the code is on screen.
        assert!(
            !launcher
                .state
                .tabs()
                .contains(&Control::Nav(Page::Accounts))
        );
        assert!(!launcher.state.tabs().contains(&Control::CreateAccount));
        let _ = launcher.update(Message::Press(Control::CancelMicrosoftSignIn));
        assert!(!launcher.state.sign_in_cancellable);
        assert!(launcher.state.device_code.is_none());
    }

    #[test]
    fn microsoft_sign_in_explains_configuration_errors() {
        let mut launcher = Launcher::default();
        launcher.state.navigate(Page::Accounts);
        launcher.state.microsoft_client_id = Err(SignInError::InvalidClientId);

        assert_eq!(launcher.sign_in(false).units(), 0);
        assert_eq!(
            launcher.state.account_status,
            SignInError::InvalidClientId.to_string()
        );
        assert!(
            launcher
                .state
                .account_status
                .contains("AVERION_MICROSOFT_CLIENT_ID")
        );
        let callback = crate::config::env::get("AVERION_MS_CALLBACK_URL");
        let origin = callback.split('{').next().unwrap_or(callback);
        assert!(launcher.state.account_status.contains(origin));
        assert!(!launcher.state.account_busy);

        launcher.state.microsoft_client_id = Err(SignInError::MissingClientId);
        // Without a client id the menu offers the browser flow only.
        let _ = launcher.update(Message::Press(Control::CreateAccount));
        assert!(launcher.state.tabs().contains(&Control::MicrosoftSignIn));
        assert!(
            !launcher
                .state
                .tabs()
                .contains(&Control::MicrosoftDeviceSignIn)
        );
    }

    #[test]
    fn create_account_menu_and_offline_form_are_transient() {
        let mut launcher = Launcher::default();
        launcher.state.navigate(Page::Accounts);

        let _ = launcher.update(Message::Press(Control::CreateAccount));
        assert!(launcher.state.account_menu_open);
        // Focus joins the menu, which replaces the page's own tab order.
        assert_eq!(launcher.state.focus, Control::MicrosoftSignIn);
        assert!(
            !launcher
                .state
                .tabs()
                .contains(&Control::Nav(Page::Accounts))
        );

        let _ = launcher.update(Message::Escape);
        assert!(!launcher.state.account_menu_open);
        assert_eq!(launcher.state.focus, Control::CreateAccount);

        let _ = launcher.update(Message::Press(Control::CreateAccount));
        let _ = launcher.update(Message::Press(Control::OfflineProfile));
        assert!(!launcher.state.account_menu_open);
        assert!(launcher.state.offline_form_open);
        assert_eq!(launcher.state.focus, Control::OfflineName);
        assert!(launcher.state.tabs().contains(&Control::SaveOffline));
        // The offline dialog is modal: the page behind it leaves the cycle.
        assert!(
            !launcher
                .state
                .tabs()
                .contains(&Control::Nav(Page::Accounts))
        );
        assert!(!launcher.state.tabs().contains(&Control::CreateAccount));

        let _ = launcher.update(Message::Escape);
        assert!(!launcher.state.offline_form_open);
        assert_eq!(launcher.state.focus, Control::CreateAccount);

        // A finished save closes the form it was typed into.
        let _ = launcher.update(Message::Press(Control::CreateAccount));
        let _ = launcher.update(Message::Press(Control::OfflineProfile));
        assert!(launcher.state.offline_form_open);
        let _ = launcher.update(Message::AccountsUpdated(
            Ok(Default::default()),
            "Offline account saved.",
        ));
        assert!(!launcher.state.offline_form_open);

        // Navigating away dismisses whatever creation UI is open.
        let _ = launcher.update(Message::Press(Control::CreateAccount));
        let _ = launcher.update(Message::Press(Control::Nav(Page::Home)));
        assert!(!launcher.state.account_menu_open);
        assert!(!launcher.state.offline_form_open);
    }

    #[test]
    fn live_sign_in_form_validates_and_starts_without_client_id() {
        let mut launcher = Launcher::default();
        launcher.state.navigate(Page::Accounts);
        launcher.state.microsoft_client_id = Err(SignInError::MissingClientId);
        launcher.state.live_sign_in_open = true;
        assert!(launcher.state.tabs().contains(&Control::LiveRedirectInput));
        assert!(launcher.state.tabs().contains(&Control::CompleteLiveSignIn));
        // The paste dialog is modal the same way the other detail dialogs are.
        assert!(
            !launcher
                .state
                .tabs()
                .contains(&Control::Nav(Page::Accounts))
        );
        assert!(!launcher.state.tabs().contains(&Control::CreateAccount));

        let _ = launcher.update(Message::Press(Control::CompleteLiveSignIn));
        assert!(!launcher.state.account_busy);
        assert!(launcher.state.live_sign_in_open);

        let _ = launcher.update(Message::LiveRedirectChanged(format!(
            "{}?code=mock-live-code",
            crate::config::env::get("AVERION_MS_LIVE_REDIRECT_URI")
        )));
        let task = launcher.update(Message::Press(Control::CompleteLiveSignIn));
        assert_ne!(task.units(), 0);
        assert!(launcher.state.account_busy);
        assert!(launcher.state.sign_in_cancellable);
        assert!(!launcher.state.live_sign_in_open);
        assert!(launcher.state.live_redirect_input.is_empty());

        let _ = launcher.update(Message::Press(Control::CancelMicrosoftSignIn));
        assert!(!launcher.state.sign_in_cancellable);
    }

    #[test]
    fn microsoft_sign_in_shows_progress_and_startup_failure() {
        let mut launcher = Launcher::default();
        launcher.state.navigate(Page::Accounts);
        launcher.state.microsoft_client_id = Ok("11111111-2222-3333-4444-555555555555".into());
        launcher.state.loading_local = true;

        assert_eq!(launcher.sign_in(false).units(), 0);
        assert!(
            launcher
                .state
                .account_status
                .contains("current launcher activity")
        );
        let _ = launcher.update(Message::LocalReady(vec![], Ok(Default::default())));

        let task = launcher.sign_in(false);
        assert_ne!(task.units(), 0);
        assert_eq!(launcher.state.account_status, "Opening Microsoft sign-in…");
        assert!(launcher.state.account_busy);
        assert_eq!(launcher.state.focus, Control::CancelMicrosoftSignIn);
        let _ = launcher.update(Message::AccountProgress(SignInStage::Browser));
        assert_eq!(launcher.state.account_status, SignInStage::Browser.status());

        let error = SignInError::OpenBrowser.to_string();
        let _ = launcher.update(Message::AccountsUpdated(Err(error.clone()), ""));
        assert_eq!(launcher.state.account_status, error);
        assert!(!launcher.state.account_busy);
        assert!(!launcher.state.sign_in_cancellable);
    }

    #[test]
    fn mods_update_uses_the_existing_installation_workflow() {
        let mut launcher = Launcher::default();
        launcher.state.selected = VERSIONS
            .iter()
            .position(|version| version.id == "1.20")
            .unwrap();
        let _ = launcher.update(Message::LocalReady(
            vec!["1.20"],
            Ok(crate::account::Accounts::default()),
        ));
        let _ = launcher.update(Message::Press(Control::Nav(Page::Mods)));
        let _ = launcher.update(Message::Press(Control::UpdateFabric));
        assert_eq!(launcher.state.page, Page::Home);
        assert!(launcher.state.installed.contains("1.20"));
        assert!(matches!(
            launcher.state.installation,
            installation::Installation::Active {
                request: installation::Request::Selected {
                    version: "1.20",
                    repair: false,
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn transitions_settle_and_reduced_motion_skips_them() {
        let mut launcher = Launcher::default();
        let _ = launcher.update(Message::Activate);
        assert_eq!(launcher.state.page, Page::Versions);
        let start = launcher.transition.as_ref().unwrap().start;
        let _ = launcher.update(Message::Frame(start + std::time::Duration::from_secs(1)));
        assert!(launcher.transition.is_none());
        let _ = launcher.update(Message::Press(Control::Nav(Page::Settings)));
        let _ = launcher.update(Message::Press(Control::Motion));
        let _ = launcher.update(Message::Press(Control::Nav(Page::Home)));
        let _ = launcher.update(Message::Activate);
        let _ = launcher.update(Message::Press(Control::VersionFamily(0)));
        let _ = launcher.update(Message::Press(Control::Version(0)));
        assert!(launcher.transition.is_none());
        assert_eq!(launcher.state.selected, 0);
    }

    #[test]
    fn discord_presence_follows_the_toggle_and_the_game_lifecycle() {
        let mut launcher = Launcher::default();
        assert_eq!(launcher.presence_scene(), Some(presence::Scene::Launcher));

        launcher.state.navigate(Page::Settings);
        assert!(launcher.state.tabs().contains(&Control::Presence));
        let _ = launcher.update(Message::Press(Control::Presence));
        assert!(!launcher.state.discord_presence);
        assert_eq!(launcher.presence_scene(), None);
        let _ = launcher.update(Message::Press(Control::Presence));
        assert!(launcher.state.discord_presence);
        // Enter on the focused toggle follows the same path as a click.
        let _ = launcher.update(Message::Activate);
        assert!(!launcher.state.discord_presence);
        let _ = launcher.update(Message::Activate);
        assert!(launcher.state.discord_presence);

        launcher.state.launch.start("1.20");
        // File validation runs before the game exists, so the launcher scene
        // stays until Minecraft actually starts.
        assert_eq!(launcher.presence_scene(), Some(presence::Scene::Launcher));
        let _ = launcher.update(Message::Launch(launch::Event::Started {
            log: "logs/fixture".into(),
            profile: None,
        }));
        assert_eq!(
            launcher.presence_scene(),
            Some(presence::Scene::Game("1.20"))
        );
        let _ = launcher.update(Message::Launch(launch::Event::Finished(Err(
            launch::Error::Io("closed".into()),
        ))));
        assert_eq!(launcher.presence_scene(), Some(presence::Scene::Launcher));
    }

    #[test]
    fn the_start_maximized_setting_is_applied_and_restored() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        let mut launcher = Launcher::with_version_selection(Ok(directory.clone()));
        assert!(!launcher.state.start_maximized);
        assert!(!launcher.state.maximized);
        launcher.state.navigate(Page::Settings);
        assert!(launcher.state.tabs().contains(&Control::StartMaximized));
        let _ = launcher.update(Message::Press(Control::StartMaximized));
        assert!(launcher.state.start_maximized);
        let _ = launcher.update(Message::Activate);
        assert!(!launcher.state.start_maximized);
        let _ = launcher.update(Message::Activate);
        assert!(launcher.state.start_maximized);

        let restored = Launcher::with_version_selection(Ok(directory));
        assert!(restored.state.start_maximized);
        assert!(restored.state.maximized);
    }

    #[test]
    fn startup_details_can_be_opened_and_dismissed() {
        let mut launcher = Launcher::default();
        assert!(!launcher.state.details_visible());
        let _ = launcher.update(Message::ToggleDetails);
        assert!(launcher.state.details_visible());
        let _ = launcher.update(Message::ToggleDetails);
        assert!(!launcher.state.details_visible());
    }

    #[test]
    fn home_keyboard_download_captures_the_exact_selected_version() {
        let mut launcher = Launcher::default();
        launcher.state.selected = VERSIONS
            .iter()
            .position(|version| version.id == "1.20.1")
            .unwrap();
        let _ = launcher.update(Message::Focus(false));
        assert_eq!(launcher.state.focus, Control::StartDownload);
        let _task = launcher.update(Message::Activate);
        assert_eq!(launcher.state.focus, Control::DownloadAction);
        assert!(matches!(
            &launcher.state.installation,
            installation::Installation::Active {
                request: installation::Request::Selected {
                    version: "1.20.1",
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn the_focus_ring_follows_the_keyboard_and_not_the_pointer() {
        let mut launcher = Launcher::default();
        let _ = launcher.update(Message::Press(Control::Nav(Page::Versions)));
        assert!(!launcher.state.focus_visible);
        let _ = launcher.update(Message::Focus(false));
        assert!(launcher.state.focus_visible);
        let _ = launcher.update(Message::Press(Control::Nav(Page::Home)));
        assert!(!launcher.state.focus_visible);
        let _ = launcher.update(Message::Activate);
        assert!(launcher.state.focus_visible);
    }

    #[test]
    fn home_play_waits_for_an_account_and_prevents_duplicate_launches() {
        let mut launcher = Launcher::default();
        launcher.state.selected = VERSIONS
            .iter()
            .position(|version| version.id == "1.20")
            .unwrap();
        let _ = launcher.update(Message::LocalReady(
            vec!["1.20"],
            Ok(crate::account::Accounts::default()),
        ));
        let _ = launcher.update(Message::Press(Control::StartDownload));
        assert_eq!(launcher.state.page, Page::Home);
        assert_eq!(launcher.state.focus, Control::Profile);
        assert!(!launcher.state.launch.active());
        let _ = launcher.update(Message::Activate);
        assert_eq!(launcher.state.page, Page::Accounts);

        let base = tempfile::tempdir().unwrap();
        let directory = crate::game_directory::GameDirectory::for_test(base.path());
        let accounts = crate::account::save_offline(&directory, "OfflinePlayer").unwrap();
        let _ = launcher.update(Message::AccountsUpdated(
            Ok(accounts),
            "Offline account saved.",
        ));
        let _ = launcher.update(Message::Press(Control::Nav(Page::Home)));
        let _ = launcher.update(Message::Focus(false));
        let _ = launcher.update(Message::Activate);
        assert_eq!(launcher.state.launch.version, Some("1.20"));
        assert!(launcher.state.launch.active());
        assert!(!launcher.state.tabs().contains(&Control::StartDownload));
        let _ = launcher.update(Message::Press(Control::StartDownload));
        assert!(!launcher.state.installation.is_active());
        let _ = launcher.update(Message::Launch(launch::Event::Finished(Err(
            launch::Error::Installation {
                message: "Damaged".into(),
                repairable: true,
            },
        ))));
        assert!(launcher.state.launch.repair);
        assert!(!launcher.state.launch.active());
        assert!(launcher.state.tabs().contains(&Control::StartDownload));
    }

    #[test]
    fn keyboard_cancel_stays_active_until_transfer_cleanup() {
        use crate::download::{Response, Stage};
        use futures::{FutureExt, StreamExt, executor::block_on, io::AsyncRead};
        use std::{
            fs, io,
            pin::{Pin, pin},
            task::{Context, Poll},
        };

        struct Waiting;
        impl AsyncRead for Waiting {
            fn poll_read(
                self: Pin<&mut Self>,
                _: &mut Context<'_>,
                _: &mut [u8],
            ) -> Poll<io::Result<usize>> {
                Poll::Pending
            }
        }

        block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let destination = dir.path().join("artifact");
            let mut launcher = Launcher::default();
            let plan = Arc::from([Download {
                name: "Component".into(),
                destination: destination.clone(),
                expected_size: Some(3),
                checksum: None,
                existing: crate::download::ExistingFile::ReplaceInvalid,
                open: Box::new(|| {
                    async {
                        Ok(Response {
                            body: Box::new(Waiting),
                            total: Some(3),
                        })
                    }
                    .boxed()
                }),
            }]);
            let mut events = pin!(launcher.state.installation.start(plan).unwrap());
            assert!(launcher.state.tabs().contains(&Control::DownloadAction));

            // Cancel as soon as the task reports that staging has begun.
            while let Some(event) = events.next().await {
                let receiving = matches!(&event, installation::Event::Progress(progress)
                    if matches!(progress.stage, Stage::Receiving { received: 0, .. }));
                let _ = launcher.update(Message::Installation(event));
                if receiving {
                    break;
                }
            }
            assert!(!destination.exists());
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            let _ = launcher.update(Message::Focus(false));
            assert_eq!(launcher.state.focus, Control::DownloadAction);
            let _ = launcher.update(Message::Activate);
            assert!(matches!(
                launcher.state.installation,
                installation::Installation::Active { cancel: None, .. }
            ));
            assert!(!launcher.state.tabs().contains(&Control::DownloadAction));

            while let Some(event) = events.next().await {
                let _ = launcher.update(Message::Installation(event));
            }
            assert!(matches!(
                launcher.state.installation,
                installation::Installation::Idle
            ));
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        });
    }
}
