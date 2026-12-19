use std::collections::{HashMap, HashSet};

use super::installation::Installation;
use crate::{
    browse::{Kind, Profile},
    catalog::{VERSIONS, families, patches},
    message::{Control, ModpackDialog, Page, VersionsTab},
};

pub(crate) const MICROSOFT_SIGN_IN_ENABLED: bool = true;

/// Logical size of the window, used to scale the Home hero.
const STARTUP_SIZE: iced::Size = iced::Size::new(1120., 720.);

pub struct State {
    pub page: Page,
    pub selected: usize,
    pub version_selection_error: Option<String>,
    pub recent_played_error: Option<String>,
    pub recently_played: Vec<&'static str>,
    pub focus: Control,
    pub focus_visible: bool,
    pub compact: bool,
    pub size: iced::Size,
    pub window: Option<iced::window::Id>,
    pub maximized: bool,
    pub start_maximized: bool,
    pub version_family: Option<usize>,
    pub versions_tab: VersionsTab,
    pub modpack_dialog: Option<ModpackDialog>,
    pub modpacks: Vec<crate::modpacks::Modpack>,
    pub modpack_name: String,
    pub modpack_version: usize,
    pub modpack_path: String,
    pub modpack_status: String,
    pub browse_kind: Kind,
    pub browse_query: String,
    pub browse_hits: Vec<crate::browse::Hit>,
    /// The already decoded project icons of `browse_hits`, keyed by slug.
    pub browse_icons: HashMap<String, iced::widget::image::Handle>,
    pub browse_status: String,
    pub browse_detail: Option<crate::browse::Hit>,
    pub browse_versions: Vec<crate::browse::ProjectVersion>,
    pub browse_versions_status: String,
    pub browse_profile: Option<Profile>,
    pub browse_dependencies: Vec<crate::browse::ResolvedDependency>,
    pub browse_pending: Option<crate::browse::ProjectVersion>,
    pub profile_chooser: bool,
    pub motion: bool,
    pub discord_presence: bool,
    pub installation: Installation,
    pub installed: HashSet<&'static str>,
    /// Runtime resolved by the last successful install, keyed by its version.
    pub java: Option<(&'static str, crate::mojang::Runtime)>,
    pub loading_local: bool,
    pub closing_after_game: bool,
    pub launch: super::game::Launch,
    pub client_update: Option<crate::mojang::ClientUpdate>,
    pub accounts: crate::account::Accounts,
    pub(crate) skin: super::profile_skin::Preview,
    pub account_input: String,
    pub account_status: String,
    pub mods_status: String,
    pub account_busy: bool,
    /// The single Create account menu: Microsoft sign-in and offline profiles.
    pub account_menu_open: bool,
    /// The offline username form revealed by the Create account menu.
    pub offline_form_open: bool,
    pub sign_in_cancellable: bool,
    pub device_code: Option<crate::account::microsoft::DeviceCodeInfo>,
    pub live_sign_in_open: bool,
    pub live_redirect_input: String,
    pub microsoft_client_id: Result<String, crate::account::microsoft::Error>,
    details_visible: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            page: Page::Home,
            selected: 0,
            version_selection_error: None,
            recent_played_error: None,
            recently_played: Vec::new(),
            focus: Control::VersionPreview,
            focus_visible: false,
            compact: false,
            size: STARTUP_SIZE,
            window: None,
            maximized: false,
            start_maximized: false,
            version_family: None,
            versions_tab: VersionsTab::Versions,
            modpack_dialog: None,
            modpacks: Vec::new(),
            modpack_name: String::new(),
            modpack_version: 0,
            modpack_path: String::new(),
            modpack_status: String::new(),
            browse_kind: Kind::default(),
            browse_query: String::new(),
            browse_hits: Vec::new(),
            browse_icons: HashMap::new(),
            browse_status: String::new(),
            browse_detail: None,
            browse_versions: Vec::new(),
            browse_versions_status: String::new(),
            browse_profile: None,
            browse_dependencies: Vec::new(),
            browse_pending: None,
            profile_chooser: false,
            motion: true,
            discord_presence: true,
            installation: Installation::default(),
            installed: HashSet::new(),
            java: None,
            loading_local: false,
            closing_after_game: false,
            launch: super::game::Launch::default(),
            client_update: None,
            accounts: crate::account::Accounts::default(),
            skin: super::profile_skin::Preview::default(),
            account_input: String::new(),
            account_status: String::new(),
            mods_status: String::new(),
            account_busy: false,
            account_menu_open: false,
            offline_form_open: false,
            sign_in_cancellable: false,
            device_code: None,
            live_sign_in_open: false,
            live_redirect_input: String::new(),
            microsoft_client_id: crate::account::microsoft::client_id(),
            details_visible: false,
        }
    }
}

impl State {
    pub fn details_visible(&self) -> bool {
        self.details_visible
    }
    pub fn toggle_details(&mut self) {
        self.details_visible = !self.details_visible;
    }

    pub fn home_action_enabled(&self) -> bool {
        !self.loading_local
            && !self.installation.is_active()
            && !self.launch.active()
            && !self.account_busy
    }

    /// Up to three prior successful game starts, newest first, excluding the
    /// currently selected release because it is already shown in the hero.
    pub fn home_versions(&self) -> Vec<usize> {
        self.recently_played
            .iter()
            .filter(|id| **id != VERSIONS[self.selected].id)
            .filter_map(|id| VERSIONS.iter().position(|version| version.id == *id))
            .take(3)
            .collect()
    }

    pub fn installed_versions(&self) -> Vec<&'static str> {
        VERSIONS
            .iter()
            .map(|version| version.id)
            .filter(|id| self.installed.contains(id))
            .collect()
    }

    pub fn profiles(&self) -> Vec<Profile> {
        let mut list: Vec<Profile> = self
            .installed_versions()
            .into_iter()
            .map(Profile::Version)
            .collect();
        list.extend(self.modpacks.iter().map(|pack| Profile::Modpack {
            name: pack.name.clone(),
            minecraft: pack.minecraft.clone(),
        }));
        list
    }

    pub fn tabs(&self) -> Vec<Control> {
        if self.profile_chooser {
            let mut order: Vec<Control> = (0..self.profiles().len())
                .map(Control::ProfileTarget)
                .collect();
            order.push(Control::CloseProfiles);
            return order;
        }
        // The modpack creation dialog is modal and owns the Tab cycle while it
        // is open, the same way the family popup and the account dialogs do.
        if let Some(dialog) = self.modpack_dialog {
            let mut order = Vec::with_capacity(4);
            let ready = self.home_action_enabled();
            match dialog {
                ModpackDialog::Choose => {
                    if ready {
                        order.extend([Control::ModpackCustom, Control::ModpackUpload]);
                    }
                }
                ModpackDialog::Custom => {
                    if ready {
                        order.extend([Control::ModpackName, Control::CreateModpack]);
                    }
                }
                ModpackDialog::Upload => {
                    if ready {
                        order.extend([Control::ModpackPath, Control::ImportModpack]);
                    }
                }
            }
            order.push(Control::ModpackClose);
            return order;
        }
        if let Some(family) = self.version_family {
            let cover = families().nth(family).unwrap().cover;
            return std::iter::once(Control::CloseVersions)
                .chain(patches(cover).map(|(i, _)| Control::Version(i)))
                .collect();
        }
        // The Create account menu is modal, so focus stays inside it until it
        // closes, mirroring the version family popup.
        if self.account_menu_open {
            let mut menu = Vec::with_capacity(4);
            if MICROSOFT_SIGN_IN_ENABLED {
                menu.push(Control::MicrosoftSignIn);
                if self.microsoft_client_id.is_ok() {
                    menu.push(Control::MicrosoftDeviceSignIn);
                }
            }
            menu.push(Control::OfflineProfile);
            menu.push(Control::CloseAccountMenu);
            return menu;
        }
        // Each detail dialog owns the Tab cycle while it is open, the same way
        // the menu and the version family popup do.
        if self.offline_form_open {
            let mut form = Vec::with_capacity(3);
            if self.home_action_enabled() {
                form.extend([Control::OfflineName, Control::SaveOffline]);
            }
            form.push(Control::CloseOfflineForm);
            return form;
        }
        if self.device_code.is_some() {
            return vec![
                Control::OpenDeviceVerification,
                Control::CopyDeviceCode,
                Control::CancelMicrosoftSignIn,
            ];
        }
        if self.live_sign_in_open {
            return vec![
                Control::OpenLiveSignIn,
                Control::LiveRedirectInput,
                Control::CompleteLiveSignIn,
                Control::CancelLiveSignIn,
            ];
        }
        let mut order = Vec::with_capacity(18);
        order.extend(Page::NAVIGATION.map(Control::Nav));
        match self.page {
            Page::Home => {
                order.push(Control::VersionPreview);
                if self.home_action_enabled() {
                    order.push(Control::StartDownload);
                }
                if self.installation.has_action() && !self.launch.active() {
                    order.push(Control::DownloadAction);
                }
                order.extend([Control::Details, Control::News]);
                order.extend(self.home_versions().into_iter().map(Control::HomeVersion));
            }
            Page::Versions => {
                order.extend([Control::VersionsTab, Control::ModpackTab]);
                if self.versions_tab == VersionsTab::Modpack {
                    if self.home_action_enabled() {
                        order.push(Control::NewModpack);
                    }
                } else {
                    order.extend((0..families().count()).map(Control::VersionFamily));
                }
            }
            Page::Mods => {
                order.extend(
                    Kind::ALL
                        .iter()
                        .enumerate()
                        .map(|(index, _)| Control::ModsKind(index)),
                );
                order.extend([
                    Control::BrowseQuery,
                    Control::SearchMods,
                    Control::OpenProfiles,
                ]);
                if self.browse_detail.is_some() {
                    order.push(Control::ModsBack);
                    if self.browse_profile.is_some() {
                        order.extend((0..self.browse_versions.len()).map(Control::InstallVersion));
                    }
                    if self.browse_pending.is_some() {
                        order.extend(
                            (0..self.browse_dependencies.len()).map(Control::BrowseDependency),
                        );
                        order.push(Control::BrowseConfirm);
                    }
                } else {
                    order.extend((0..self.browse_hits.len()).map(Control::ModsResult));
                }
            }
            Page::Settings => {
                order.extend([Control::StartMaximized, Control::Motion, Control::Presence])
            }
            // The browser sign-in has no dialog, so the page keeps its own
            // cancel button in the tab order while it runs.
            Page::Accounts if self.sign_in_cancellable => {
                order.push(Control::CancelMicrosoftSignIn);
            }
            Page::Accounts => {
                order.push(Control::CreateAccount);
                if self.home_action_enabled() {
                    self.push_account_tiles(&mut order);
                }
            }
            _ => {}
        }
        order.extend([
            Control::WindowMinimize,
            Control::WindowMaximize,
            Control::WindowClose,
        ]);
        order
    }
    fn push_account_tiles(&self, order: &mut Vec<Control>) {
        for index in 0..self.accounts.entries.len() {
            if !self.accounts.is_active(index) {
                order.push(Control::SelectAccount(index));
            }
            order.push(Control::RemoveAccount(index));
        }
    }
    pub fn cycle(&mut self, backwards: bool) {
        let order = self.tabs();
        let index = order
            .iter()
            .position(|item| *item == self.focus)
            .unwrap_or(0);
        let next = if backwards {
            (index + order.len() - 1) % order.len()
        } else {
            (index + 1) % order.len()
        };
        self.focus = order[next];
    }
    /// Focus the page would rest on when nothing else holds it.
    fn resting_focus(&self) -> Control {
        if let Some(dialog) = self.modpack_dialog {
            return match (dialog, self.home_action_enabled()) {
                (ModpackDialog::Choose, _) => Control::ModpackCustom,
                (ModpackDialog::Custom, true) => Control::ModpackName,
                (ModpackDialog::Upload, true) => Control::ModpackPath,
                (_, false) => Control::ModpackClose,
            };
        }
        match self.page {
            Page::Home => Control::VersionPreview,
            Page::Versions if self.versions_tab == VersionsTab::Modpack => {
                if self.home_action_enabled() {
                    Control::NewModpack
                } else {
                    Control::ModpackTab
                }
            }
            Page::Versions => Control::VersionFamily(
                families()
                    .position(|family| family.cover == VERSIONS[self.selected].cover)
                    .unwrap(),
            ),
            Page::Settings => Control::StartMaximized,
            Page::Mods => Control::ModsKind(self.browse_kind.index()),
            Page::Accounts => Control::Nav(Page::Accounts),
            page => Control::Nav(page),
        }
    }

    pub fn resize(&mut self, compact: bool) {
        if compact != self.compact {
            self.compact = compact;
            if !self.tabs().contains(&self.focus) {
                self.focus = self.resting_focus();
            }
        }
    }
    pub fn navigate(&mut self, page: Page) {
        self.page = page;
        self.version_family = None;
        // Leaving Accounts dismisses its transient creation UI.
        self.account_menu_open = false;
        self.offline_form_open = false;
        // The modpack dialog belongs to the Versions page only.
        self.modpack_dialog = None;
        self.profile_chooser = false;
        self.focus = self.resting_focus();
    }
    pub fn press(&mut self, control: Control) {
        let modal = self.version_family.is_some() || self.profile_chooser;
        if modal && !self.tabs().contains(&control) {
            return;
        }
        match control {
            Control::Nav(page) if Page::NAVIGATION.contains(&page) => self.navigate(page),
            Control::Nav(_) => {}
            Control::Profile => self.navigate(Page::Accounts),
            Control::News => self.navigate(Page::News),
            Control::VersionFamily(i) => {
                if self.page == Page::Versions
                    && let Some(family) = families().nth(i)
                {
                    self.version_family = Some(i);
                    self.focus = if VERSIONS[self.selected].cover == family.cover {
                        Control::Version(self.selected)
                    } else {
                        Control::Version(patches(family.cover).next().unwrap().0)
                    };
                }
            }
            Control::CloseVersions => {
                if let Some(family) = self.version_family.take() {
                    self.focus = Control::VersionFamily(family);
                }
            }
            Control::Version(i) => {
                if self.version_family.is_none() {
                    return;
                }
                self.selected = i;
                self.navigate(Page::Home);
            }
            Control::HomeVersion(i) if i < VERSIONS.len() => {
                self.selected = i;
                self.navigate(Page::Home);
                self.focus = Control::HomeVersion(i);
            }
            Control::Details => {
                self.focus = control;
                self.toggle_details();
            }
            Control::Motion => {
                self.focus = control;
                self.motion = !self.motion;
            }
            Control::StartMaximized => {
                self.focus = control;
                self.start_maximized = !self.start_maximized;
            }
            Control::Presence => {
                self.focus = control;
                self.discord_presence = !self.discord_presence;
            }
            Control::VersionPreview => self.navigate(Page::Versions),
            Control::VersionsTab | Control::ModpackTab => {
                self.versions_tab = if control == Control::VersionsTab {
                    VersionsTab::Versions
                } else {
                    VersionsTab::Modpack
                };
                self.focus = control;
            }
            Control::NewModpack => {
                if self.page == Page::Versions && self.versions_tab == VersionsTab::Modpack {
                    self.modpack_dialog = Some(ModpackDialog::Choose);
                    self.focus = self.resting_focus();
                }
            }
            Control::ModpackCustom => {
                self.modpack_dialog = Some(ModpackDialog::Custom);
                self.focus = self.resting_focus();
            }
            Control::ModpackUpload => {
                self.modpack_dialog = Some(ModpackDialog::Upload);
                self.focus = self.resting_focus();
            }
            Control::ModpackBack => {
                self.modpack_dialog = Some(ModpackDialog::Choose);
                self.focus = self.resting_focus();
            }
            Control::ModpackClose => {
                self.modpack_dialog = None;
                self.focus = self.resting_focus();
            }
            Control::ModsKind(index) if self.page == Page::Mods => {
                self.browse_kind = Kind::at(index);
                self.browse_hits.clear();
                self.browse_icons.clear();
                self.browse_detail = None;
                self.browse_versions.clear();
                self.browse_versions_status.clear();
                self.browse_status.clear();
                self.browse_dependencies.clear();
                self.browse_pending = None;
                self.focus = control;
            }
            Control::BrowseQuery | Control::SearchMods if self.page == Page::Mods => {
                self.focus = control;
            }
            Control::ModsResult(index)
                if self.page == Page::Mods
                    && self.browse_detail.is_none()
                    && index < self.browse_hits.len() =>
            {
                self.focus = control;
                self.browse_detail = Some(self.browse_hits[index].clone());
                self.browse_versions.clear();
                self.browse_versions_status.clear();
                self.browse_dependencies.clear();
                self.browse_pending = None;
            }
            Control::ModsBack if self.page == Page::Mods && self.browse_detail.is_some() => {
                self.browse_detail = None;
                self.browse_versions.clear();
                self.browse_versions_status.clear();
                self.browse_dependencies.clear();
                self.browse_pending = None;
                self.focus = Control::ModsKind(self.browse_kind.index());
            }
            Control::InstallVersion(index)
                if self.page == Page::Mods
                    && self.browse_profile.is_some()
                    && index < self.browse_versions.len() =>
            {
                self.focus = control;
            }
            Control::BrowseDependency(index)
                if self.page == Page::Mods
                    && self.browse_pending.is_some()
                    && index < self.browse_dependencies.len() =>
            {
                self.focus = control;
                if let Some(entry) = self.browse_dependencies.get_mut(index)
                    && entry.class != crate::browse::DependencyKind::Required
                {
                    entry.selected = !entry.selected;
                }
            }
            Control::BrowseConfirm if self.page == Page::Mods && self.browse_pending.is_some() => {
                self.focus = control;
            }
            Control::OpenProfiles if self.page == Page::Mods => {
                self.profile_chooser = true;
                self.focus = Control::ProfileTarget(0);
            }
            Control::ProfileTarget(index)
                if self.profile_chooser && index < self.profiles().len() =>
            {
                self.browse_profile = self.profiles().get(index).cloned();
                self.browse_dependencies.clear();
                self.browse_pending = None;
                self.profile_chooser = false;
                self.focus = Control::OpenProfiles;
            }
            Control::CloseProfiles if self.profile_chooser => {
                self.profile_chooser = false;
                self.focus = Control::OpenProfiles;
            }
            Control::WindowMinimize | Control::WindowMaximize | Control::WindowClose => {}
            Control::StartDownload
            | Control::DownloadAction
            | Control::OfflineName
            | Control::SaveOffline
            | Control::CreateAccount
            | Control::CloseAccountMenu
            | Control::OfflineProfile
            | Control::CloseOfflineForm
            | Control::MicrosoftSignIn
            | Control::MicrosoftDeviceSignIn
            | Control::OpenDeviceVerification
            | Control::CopyDeviceCode
            | Control::LiveRedirectInput
            | Control::OpenLiveSignIn
            | Control::CompleteLiveSignIn
            | Control::CancelLiveSignIn
            | Control::CancelMicrosoftSignIn
            | Control::SelectAccount(_)
            | Control::RemoveAccount(_)
            | Control::UpdateFabric
            | Control::OpenModsFolder
            | Control::BrowseMods
            | Control::ModpackName
            | Control::CreateModpack
            | Control::ModpackPath
            | Control::ImportModpack
            | Control::ModsKind(_)
            | Control::BrowseQuery
            | Control::SearchMods
            | Control::ModsResult(_)
            | Control::ModsBack
            | Control::InstallVersion(_)
            | Control::BrowseDependency(_)
            | Control::BrowseConfirm
            | Control::OpenProfiles
            | Control::CloseProfiles
            | Control::ProfileTarget(_) => {}
            Control::HomeVersion(_) => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::State;

    #[test]
    fn the_versions_page_switches_between_the_browser_and_modpacks() {
        use crate::message::{Control, Page, VersionsTab};
        let mut state = State::default();
        state.press(Control::Nav(Page::Versions));
        assert_eq!(state.versions_tab, VersionsTab::Versions);
        assert!(state.tabs().contains(&Control::VersionFamily(0)));

        state.press(Control::ModpackTab);
        assert_eq!(state.versions_tab, VersionsTab::Modpack);
        assert_eq!(state.focus, Control::ModpackTab);
        assert!(state.tabs().contains(&Control::NewModpack));
        assert!(
            !state
                .tabs()
                .iter()
                .any(|control| matches!(control, Control::VersionFamily(_)))
        );

        state.press(Control::VersionsTab);
        assert_eq!(state.versions_tab, VersionsTab::Versions);
        assert!(
            state
                .tabs()
                .iter()
                .any(|control| matches!(control, Control::VersionFamily(_)))
        );
    }

    #[test]
    fn the_modpack_dialog_is_modal_and_follows_the_creation_flow() {
        use crate::message::{Control, ModpackDialog, Page};
        let mut state = State::default();
        state.press(Control::Nav(Page::Versions));
        state.press(Control::ModpackTab);

        state.press(Control::NewModpack);
        assert_eq!(state.modpack_dialog, Some(ModpackDialog::Choose));
        assert_eq!(
            state.tabs(),
            vec![
                Control::ModpackCustom,
                Control::ModpackUpload,
                Control::ModpackClose
            ]
        );

        state.press(Control::ModpackCustom);
        assert_eq!(state.modpack_dialog, Some(ModpackDialog::Custom));
        assert_eq!(
            state.tabs(),
            vec![
                Control::ModpackName,
                Control::CreateModpack,
                Control::ModpackClose
            ]
        );

        state.press(Control::ModpackBack);
        assert_eq!(state.modpack_dialog, Some(ModpackDialog::Choose));

        state.press(Control::ModpackUpload);
        assert_eq!(state.modpack_dialog, Some(ModpackDialog::Upload));
        assert_eq!(
            state.tabs(),
            vec![
                Control::ModpackPath,
                Control::ImportModpack,
                Control::ModpackClose
            ]
        );

        state.press(Control::ModpackClose);
        assert_eq!(state.modpack_dialog, None);
        assert!(state.tabs().contains(&Control::NewModpack));

        state.press(Control::NewModpack);
        state.press(Control::Nav(Page::Home));
        assert_eq!(state.modpack_dialog, None);
    }

    #[test]
    fn version_entry_points_share_route_focus_and_selection() {
        use crate::message::{Control, Page};
        for entry in [Control::VersionPreview, Control::Nav(Page::Versions)] {
            let mut state = State::default();
            let initial = state.selected;
            assert_eq!(initial, 0);
            let initial_family = 0;
            let nether_family = super::families()
                .position(|family| family.cover == "1.16")
                .unwrap();
            state.press(entry);
            assert_eq!(
                (state.page, state.focus),
                (Page::Versions, Control::VersionFamily(initial_family))
            );
            let patch = super::VERSIONS
                .iter()
                .position(|version| version.id == "1.16.5")
                .unwrap();
            state.press(Control::VersionFamily(nether_family));
            assert!(state.tabs().contains(&Control::Version(patch)));
            assert!(!state.tabs().contains(&Control::Version(initial)));
            state.press(Control::CloseVersions);
            assert_eq!(state.focus, Control::VersionFamily(nether_family));
            assert_eq!(state.selected, initial);
            state.press(Control::VersionFamily(nether_family));
            state.press(Control::Version(patch));
            assert_eq!(
                (state.page, state.focus, state.selected),
                (Page::Home, Control::VersionPreview, patch)
            );
            assert_eq!(super::VERSIONS[state.selected].cover, "1.16");
            state.press(Control::Version(0));
            assert_eq!(state.selected, patch);
        }
    }

    #[test]
    fn compact_layout_keeps_every_page_reachable() {
        use crate::message::{Control, Page};
        let mut state = State::default();
        state.navigate(Page::News);
        state.resize(true);
        assert!(state.tabs().contains(&Control::Nav(Page::News)));
        state.cycle(true);
        assert!(state.tabs().contains(&state.focus));
        state.navigate(Page::Settings);
        assert!(state.tabs().contains(&Control::Motion));
        state.press(Control::Motion);
        assert!(!state.motion);
    }

    #[test]
    fn accounts_are_reachable_from_the_sidebar_without_a_profile_header_control() {
        use crate::message::{Control, Page};

        let mut state = State::default();
        for compact in [false, true] {
            state.navigate(Page::Home);
            state.resize(compact);
            let tabs = state.tabs();
            assert!(!tabs.contains(&Control::Profile));
            assert!(tabs.contains(&Control::Nav(Page::Accounts)));
            state.press(Control::Nav(Page::Accounts));
            assert_eq!(
                (state.page, state.focus),
                (Page::Accounts, Control::Nav(Page::Accounts))
            );
            state.press(Control::Nav(Page::Accounts));
            assert_eq!(
                (state.page, state.focus),
                (Page::Accounts, Control::Nav(Page::Accounts))
            );
        }
    }

    #[test]
    fn details_start_hidden() {
        assert!(!State::default().details_visible());
    }

    #[test]
    fn toggles_alternate_details_visibility() {
        let mut state = State::default();
        for expected in [true, false, true, false] {
            state.toggle_details();
            assert_eq!(state.details_visible(), expected);
        }
    }

    #[test]
    fn the_mods_page_offers_every_category_search_and_the_profile_target() {
        use crate::message::{Control, Page};
        let mut state = State::default();
        state.navigate(Page::Mods);
        let tabs = state.tabs();
        for index in 0..crate::browse::Kind::ALL.len() {
            assert!(tabs.contains(&Control::ModsKind(index)));
        }
        for control in [
            Control::BrowseQuery,
            Control::SearchMods,
            Control::OpenProfiles,
        ] {
            assert!(tabs.contains(&control), "{control:?}");
        }
        assert!(!tabs.contains(&Control::ModsBack));
        assert_eq!(state.resting_focus(), Control::ModsKind(0));

        state.press(Control::ModsKind(2));
        assert_eq!(state.browse_kind, crate::browse::Kind::Shader);
        assert_eq!(state.resting_focus(), Control::ModsKind(2));
    }

    #[test]
    fn the_profile_chooser_is_modal_and_gates_the_version_list() {
        use crate::browse::{Hit, Kind, Profile, ProjectVersion, VersionFile};
        use crate::message::{Control, Page};

        let mut state = State::default();
        state.navigate(Page::Mods);
        state.installed.insert(super::VERSIONS[0].id);
        state.browse_hits.push(Hit {
            slug: "sodium".into(),
            title: "Sodium".into(),
            description: String::new(),
            downloads: 1,
            icon: None,
        });

        state.press(Control::ModsResult(0));
        assert_eq!(
            state.browse_detail.as_ref().map(|hit| hit.slug.as_str()),
            Some("sodium")
        );
        assert!(state.browse_versions.is_empty());
        assert!(state.browse_versions_status.is_empty());

        state.press(Control::InstallVersion(0));
        assert_eq!(state.focus, Control::ModsResult(0));

        state.press(Control::OpenProfiles);
        assert!(state.profile_chooser);
        let chooser = state.tabs();
        assert!(chooser.contains(&Control::ProfileTarget(0)));
        assert_eq!(*chooser.last().unwrap(), Control::CloseProfiles);
        assert!(!chooser.contains(&Control::Nav(Page::Home)));
        state.press(Control::ModsKind(1));
        assert_eq!(state.browse_kind, Kind::Mod);
        state.press(Control::Nav(Page::Home));
        assert_eq!(state.page, Page::Mods);
        assert!(state.profile_chooser);

        state.press(Control::ProfileTarget(0));
        assert!(!state.profile_chooser);
        assert_eq!(
            state.browse_profile,
            Some(Profile::Version(super::VERSIONS[0].id))
        );
        assert_eq!(state.focus, Control::OpenProfiles);

        state.browse_versions.push(ProjectVersion {
            project_id: "sodium".into(),
            version_number: "1.0".into(),
            game_versions: vec![super::VERSIONS[0].id.into()],
            loaders: vec!["fabric".into()],
            version_type: "release".into(),
            dependencies: Vec::new(),
            files: vec![VersionFile {
                url: "https://cdn.modrinth.com/a.jar".into(),
                filename: "a.jar".into(),
                primary: true,
                size: 1,
                hashes: Default::default(),
            }],
        });
        assert!(state.tabs().contains(&Control::InstallVersion(0)));
        state.press(Control::InstallVersion(0));
        assert_eq!(state.focus, Control::InstallVersion(0));

        state.press(Control::OpenProfiles);
        assert!(state.profile_chooser);
        state.navigate(Page::Home);
        assert!(!state.profile_chooser);
        state.navigate(Page::Mods);
        assert!(state.browse_detail.is_some());
    }

    #[test]
    fn a_new_category_search_clears_the_open_project() {
        use crate::browse::{Hit, Kind};
        use crate::message::{Control, Page};
        let mut state = State::default();
        state.navigate(Page::Mods);
        state.browse_hits.push(Hit {
            slug: "sodium".into(),
            title: "Sodium".into(),
            description: String::new(),
            downloads: 1,
            icon: None,
        });
        state.press(Control::ModsResult(0));
        assert!(state.browse_detail.is_some());

        state.press(Control::ModsKind(3));
        assert_eq!(state.browse_kind, Kind::Modpack);
        assert!(state.browse_hits.is_empty());
        assert!(state.browse_detail.is_none());
        assert!(state.browse_versions.is_empty());
        assert!(state.browse_versions_status.is_empty());
    }
}
