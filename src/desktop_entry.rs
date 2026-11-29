//! Linux desktop integration: Wayland compositors take a window's icon from the
//! `.desktop` entry named after its app id, so the launcher installs one for the
//! current user. Everything here is best effort; failure only costs the icon.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::APPLICATION_ID;

const ICONS: [(u32, &[u8]); 3] = [
    (
        48,
        include_bytes!("../assets/linux/icons/48x48/averion-launcher.png"),
    ),
    (
        128,
        include_bytes!("../assets/linux/icons/128x128/averion-launcher.png"),
    ),
    (
        256,
        include_bytes!("../assets/linux/icons/256x256/averion-launcher.png"),
    ),
];

/// Installs or refreshes the per-user desktop entry and icons.
pub fn install() {
    let Some(data_home) = data_home() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    // Ignored on purpose: a read-only home must not stop the launcher.
    let _ = write_all(&data_home, &exe);
}

fn data_home() -> Option<PathBuf> {
    let from_env = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    from_env("XDG_DATA_HOME").or_else(|| from_env("HOME").map(|home| home.join(".local/share")))
}

fn write_all(data_home: &Path, exe: &Path) -> io::Result<()> {
    for (size, bytes) in ICONS {
        let dir = data_home.join(format!("icons/hicolor/{size}x{size}/apps"));
        write_if_changed(&dir.join(format!("{APPLICATION_ID}.png")), bytes)?;
    }
    write_if_changed(
        &data_home.join(format!("applications/{APPLICATION_ID}.desktop")),
        entry(exe).as_bytes(),
    )
}

/// Writes only when the content differs, so normal starts touch nothing.
fn write_if_changed(path: &Path, content: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|existing| existing == content) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

fn entry(exe: &Path) -> String {
    // The Exec value is a quoted string: `"`, `` ` ``, `$` and `\` take a backslash
    // (itself doubled by the desktop-file string rules), and `%` is doubled
    // because it introduces field codes.
    let mut exec = String::new();
    for c in exe.to_string_lossy().chars() {
        match c {
            '\\' => exec.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                exec.push_str("\\\\");
                exec.push(c);
            }
            '%' => exec.push_str("%%"),
            _ => exec.push(c),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=Averion Launcher\n\
         Comment=A native Minecraft Java Edition launcher\n\
         Exec=\"{exec}\"\nIcon={APPLICATION_ID}\nTerminal=false\nCategories=Game;\n\
         StartupWMClass={APPLICATION_ID}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_quotes_the_executable_path() {
        let text = entry(Path::new("/home/a b/50%/averion-launcher"));
        assert!(text.contains("Exec=\"/home/a b/50%%/averion-launcher\"\n"));
        assert!(text.contains("Icon=averion-launcher\n"));
    }

    #[test]
    fn files_are_written_once_and_refreshed_when_the_path_changes() {
        let dir = tempfile::tempdir().unwrap();
        write_all(dir.path(), Path::new("/one")).unwrap();
        let desktop = dir.path().join("applications/averion-launcher.desktop");
        assert!(
            fs::read_to_string(&desktop)
                .unwrap()
                .contains("Exec=\"/one\"")
        );
        assert!(
            dir.path()
                .join("icons/hicolor/128x128/apps/averion-launcher.png")
                .is_file()
        );
        write_all(dir.path(), Path::new("/two")).unwrap();
        assert!(
            fs::read_to_string(&desktop)
                .unwrap()
                .contains("Exec=\"/two\"")
        );
    }
}
