mod account;
mod api;
mod app;
mod browse;
mod catalog;
mod config;
#[cfg(target_os = "linux")]
mod desktop_entry;
pub mod download;
mod game_directory;
mod launch;
mod logger;
mod message;
mod modpacks;
mod mods;
mod mojang;
mod presence;
mod theme;
mod ui;

pub use app::Launcher;
pub use message::Message;

/// Matches the basename of `assets/linux/averion-launcher.desktop` and its `Icon=` key.
#[cfg(target_os = "linux")]
const APPLICATION_ID: &str = "averion-launcher";

fn window_settings() -> iced::window::Settings {
    let maximized = game_directory::GameDirectory::discover()
        .is_ok_and(|directory| app::window_preferences::load(&directory));
    let settings = iced::window::Settings {
        size: iced::Size::new(1120.0, 720.0),
        min_size: Some(iced::Size::new(640.0, 440.0)),
        maximized,
        // The header draws its own minimize, maximize and close controls.
        decorations: false,
        exit_on_close_request: false,
        icon: Some(ui::art::window_icon()),
        ..Default::default()
    };
    // X11 reads the icon above and groups windows by WM_CLASS. Wayland has no
    // per-window icon: the compositor maps this app id to the installed
    // .desktop entry and takes the icon from there.
    #[cfg(target_os = "linux")]
    let settings = iced::window::Settings {
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: APPLICATION_ID.to_owned(),
            ..Default::default()
        },
        ..settings
    };
    settings
}

pub fn run() -> iced::Result {
    // Record panics too: release builds have no console, so the log file is
    // the only place a pre-window failure becomes visible.
    logger::install_panic_hook();
    // Fail before the window opens with a logged, readable message instead of
    // a silent exit.
    if let Err(message) = config::env::load() {
        logger::error(&message);
        eprintln!("{message}");
        std::process::exit(1);
    }
    #[cfg(target_os = "linux")]
    desktop_entry::install();
    let result = iced::application(Launcher::boot, Launcher::update, Launcher::view)
        .font(include_bytes!("../assets/fonts/Minecraft.ttf").as_slice())
        .title("Averion Launcher")
        .theme(theme::dark())
        .subscription(Launcher::subscription)
        .window(window_settings())
        .run();
    if let Err(error) = &result {
        logger::error(&format!("the window could not start: {error:?}"));
    }
    result
}
