#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    Versions,
    Mods,
    Accounts,
    Settings,
    News,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VersionsTab {
    #[default]
    Versions,
    Modpack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModpackDialog {
    Choose,
    Custom,
    Upload,
}

impl Page {
    /// Sidebar order. The first four sit above the separator, the rest below it.
    pub const NAVIGATION: [Self; 6] = [
        Self::Home,
        Self::Versions,
        Self::Mods,
        Self::Accounts,
        Self::Settings,
        Self::News,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Versions => "Versions",
            Self::Mods => "Mods",
            Self::Accounts => "Accounts",
            Self::Settings => "Settings",
            Self::News => "News",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Nav(Page),
    Profile,
    VersionPreview,
    VersionFamily(usize),
    CloseVersions,
    Version(usize),
    HomeVersion(usize),
    StartDownload,
    DownloadAction,
    UpdateFabric,
    OpenModsFolder,
    BrowseMods,
    ModsKind(usize),
    BrowseQuery,
    SearchMods,
    ModsResult(usize),
    ModsBack,
    InstallVersion(usize),
    BrowseDependency(usize),
    BrowseConfirm,
    OpenProfiles,
    CloseProfiles,
    ProfileTarget(usize),
    VersionsTab,
    ModpackTab,
    NewModpack,
    ModpackClose,
    ModpackCustom,
    ModpackUpload,
    ModpackBack,
    ModpackName,
    CreateModpack,
    ModpackPath,
    ImportModpack,
    OfflineName,
    SaveOffline,
    CreateAccount,
    CloseAccountMenu,
    OfflineProfile,
    CloseOfflineForm,
    MicrosoftSignIn,
    MicrosoftDeviceSignIn,
    OpenDeviceVerification,
    CopyDeviceCode,
    LiveRedirectInput,
    OpenLiveSignIn,
    CompleteLiveSignIn,
    CancelLiveSignIn,
    CancelMicrosoftSignIn,
    SelectAccount(usize),
    RemoveAccount(usize),
    Details,
    Motion,
    StartMaximized,
    Presence,
    News,
    WindowMinimize,
    WindowMaximize,
    WindowClose,
}

impl Control {
    /// Header controls that talk to the window instead of page state.
    pub fn is_window_control(self) -> bool {
        matches!(
            self,
            Self::WindowMinimize | Self::WindowMaximize | Self::WindowClose
        )
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    ToggleDetails,
    Press(Control),
    Focus(bool),
    Activate,
    Escape,
    DragWindow,
    CloseRequested(iced::window::Id),
    Installation(crate::app::installation::Event),
    LocalReady(Vec<&'static str>, Result<crate::account::Accounts, String>),
    ClientUpdate(Option<crate::mojang::ClientUpdate>),
    ModsOpened(Result<(), String>),
    ModsSynced(Result<(), String>),
    ModpackNameChanged(String),
    ModpackPathChanged(String),
    ModpackVersion(&'static str),
    ModpacksUpdated(Result<Vec<crate::modpacks::Modpack>, String>, &'static str),
    BrowseQueryChanged(String),
    BrowseResults(
        crate::browse::Kind,
        String,
        Result<Vec<crate::browse::Hit>, String>,
    ),
    BrowseIcons(crate::browse::Kind, String, Vec<(String, Vec<u8>)>),
    BrowseVersions(String, Result<Vec<crate::browse::ProjectVersion>, String>),
    BrowseDependencies(
        crate::browse::Profile,
        crate::browse::ProjectVersion,
        Result<Vec<crate::browse::ResolvedDependency>, String>,
    ),
    BrowseInstalled(crate::browse::Kind, Result<String, String>),
    BrowseModpacks(Result<Vec<crate::modpacks::Modpack>, String>),
    OfflineNameChanged(String),
    LiveRedirectChanged(String),
    AccountProgress(crate::account::microsoft::Stage),
    DeviceCodePrompt(crate::account::microsoft::DeviceCodeInfo),
    AccountsUpdated(Result<crate::account::Accounts, String>, &'static str),
    ProfileSkinReady(
        u64,
        Result<crate::ui::art::skin::Portrait, crate::account::skin::Error>,
    ),
    Launch(crate::launch::Event),
    WindowOpened(iced::window::Id, iced::Size),
    Resize(iced::Size),
    Rescale(f32),
    BackgroundReady(
        crate::app::background::Key,
        Option<iced::widget::image::Handle>,
    ),
    Frame(std::time::Instant),
}
