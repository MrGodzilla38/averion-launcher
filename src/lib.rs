mod account;
mod api;
mod app;
mod catalog;
mod config;
#[cfg(target_os = "linux")]
mod desktop_entry;
pub mod download;
mod game_directory;
mod launch;
mod message;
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
    let settings = iced::window::Settings {
        size: iced::Size::new(1120.0, 720.0),
        min_size: Some(iced::Size::new(640.0, 440.0)),
        maximized: true,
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
    // Fail before the window opens with a readable message instead of a
    // panic on first URL access.
    if let Err(message) = config::env::load() {
        eprintln!("{message}");
        std::process::exit(1);
    }
    #[cfg(target_os = "linux")]
    desktop_entry::install();
    iced::application(Launcher::boot, Launcher::update, Launcher::view)
        .font(include_bytes!("../assets/fonts/Minecraft.ttf").as_slice())
        .title("Averion Launcher")
        .theme(theme::dark())
        .subscription(Launcher::subscription)
        .window(window_settings())
        .run()
}
