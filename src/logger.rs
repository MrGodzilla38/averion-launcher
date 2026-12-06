//! Best-effort file logging for failures a release build cannot display.
//!
//! Release executables on Windows carry `windows_subsystem = "windows"`, so
//! `stderr` reaches nobody: a startup failure used to look like "double-click
//! does nothing". Failures are appended to `launcher-logs/launcher.log` inside
//! the data directory (`.averion` under `%APPDATA%` on Windows, the home
//! directory on Linux). Logging never breaks startup — every step here
//! ignores its own errors.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    panic::PanicHookInfo,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::game_directory::GameDirectory;

const FILE: &str = "launcher.log";

/// Appends a timestamped error line to the launcher log.
pub(crate) fn error(message: &str) {
    append(&format!("ERROR {message}"));
}

/// Routes panics into the launcher log in addition to the default hook, so a
/// failure before the window opens is at least recorded somewhere readable.
pub(crate) fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        append(&format!("PANIC {}", describe(info)));
        default(info);
    }));
}

fn describe(info: &PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("non-string panic payload");
    match info.location() {
        Some(location) => format!("at {location}: {message}"),
        None => message.to_owned(),
    }
}

fn append(line: &str) {
    if let Some(path) = log_file() {
        let _ = write_line(&path, line);
    }
}

fn log_file() -> Option<PathBuf> {
    let directory = GameDirectory::discover().ok()?.launcher_logs();
    fs::create_dir_all(&directory).ok()?;
    Some(directory.join(FILE))
}

fn write_line(path: &Path, line: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "[{}] {line}", timestamp())
}

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    civil(seconds)
}

/// `seconds` since the Unix epoch as `YYYY-MM-DD HH:MM:SS UTC`.
fn civil(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let time = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        time / 3_600,
        (time % 3_600) / 60,
        time % 60
    )
}

/// Days since 1970-01-01 to a Gregorian calendar date. This is Howard
/// Hinnant's public-domain `civil_from_days`; it keeps log timestamps readable
/// without adding a date-time dependency solely for the log line.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn civil_formats_known_dates() {
        assert_eq!(civil(0), "1970-01-01 00:00:00 UTC");
        // 20793 days = 2026-12-06; 45296 s = 12:34:56.
        assert_eq!(civil(20_793 * 86_400 + 45_296), "2026-12-06 12:34:56 UTC");
        // A leap day: 2024-02-29 is day 19782 since the epoch.
        assert_eq!(civil(19_782 * 86_400), "2024-02-29 00:00:00 UTC");
    }

    #[test]
    fn write_line_appends_a_timestamped_entry() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join(FILE);
        write_line(&path, "ERROR first").expect("write");
        write_line(&path, "ERROR second").expect("write");
        let text = fs::read_to_string(&path).expect("read back");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with('['), "{}", lines[0]);
        assert!(lines[0].ends_with(" ERROR first"), "{}", lines[0]);
        assert!(lines[0].contains("UTC]"), "{}", lines[0]);
        assert!(lines[1].ends_with(" ERROR second"), "{}", lines[1]);
    }
}
