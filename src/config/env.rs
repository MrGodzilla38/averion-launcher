//! Single source for every endpoint URL, host allowlist and client ID.
//!
//! The source tree must not hardcode URLs: they live in the `.env` file at
//! the project root (or beside the installed executable) and are read once.
//! A missing file or key fails with a message that names the path searched
//! and the keys required, with no fallback values in code.

use std::{
    collections::HashMap,
    env as process_env, fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// Microsoft sign-in client ID key; optional, sign-in reports a readable
/// configuration error without it.
pub(crate) const MICROSOFT_CLIENT_ID: &str = "AVERION_MICROSOFT_CLIENT_ID";
/// Discord presence client ID key; optional, presence stays off without it.
pub(crate) const DISCORD_CLIENT_ID: &str = "AVERION_DISCORD_CLIENT_ID";

/// Keys that must exist with a non-empty value before anything runs.
/// Client IDs are excluded because both features degrade gracefully.
const REQUIRED: &[&str] = &[
    // Mojang metadata and downloads.
    "AVERION_VERSION_MANIFEST_URL",
    "AVERION_JAVA_RUNTIME_CATALOG_URL",
    "AVERION_METADATA_HOSTS",
    "AVERION_CLIENT_HOSTS",
    "AVERION_LIBRARY_HOSTS",
    "AVERION_ASSET_BASE_URL",
    "AVERION_PLAYER_LOOKUP_URL",
    "AVERION_SESSION_PROFILE_URL",
    "AVERION_SKIN_TEXTURE_URL",
    // Fabric.
    "AVERION_FABRIC_META_URL",
    "AVERION_FABRIC_MAVEN_URL",
    // GitHub releases for Averion Client.
    "AVERION_GITHUB_RELEASES_URL",
    "AVERION_GITHUB_ASSETS_URL",
    "AVERION_GITHUB_WEB_URL",
    "AVERION_GITHUB_RELEASE_ASSET_URL",
    // Modrinth.
    "AVERION_MODRINTH_API_URL",
    "AVERION_MODRINTH_CDN_URL",
    "AVERION_MODRINTH_BROWSE_URL",
    // Microsoft sign-in.
    "AVERION_MS_AUTHORIZE_URL",
    "AVERION_MS_LIVE_AUTHORIZE_URL",
    "AVERION_MS_LIVE_REDIRECT_URI",
    "AVERION_MS_TOKEN_URL",
    "AVERION_MS_LIVE_TOKEN_URL",
    "AVERION_MS_DEVICE_CODE_URL",
    "AVERION_MS_XBOX_URL",
    "AVERION_MS_XSTS_URL",
    "AVERION_MS_MC_AUTH_URL",
    "AVERION_MS_ENTITLEMENTS_URL",
    "AVERION_MS_PROFILE_URL",
    "AVERION_MS_XBOX_RELYING_PARTY",
    "AVERION_MS_MC_RELYING_PARTY",
    "AVERION_MS_VERIFICATION_HOSTS",
    "AVERION_MS_CALLBACK_URL",
    // Test fixtures; tests must run from a copied .env.example.
    "AVERION_TEST_SERVER_URL",
    "AVERION_TEST_VERIFICATION_URI",
    "AVERION_TEST_UNTRUSTED_HOST",
    "AVERION_TEST_CLIENT_URL",
    "AVERION_TEST_LIBRARY_URL",
    "AVERION_TEST_LIBRARY_UNTRUSTED_URL",
    "AVERION_TEST_INDEX_URL",
    "AVERION_TEST_VERSION_URL",
    "AVERION_TEST_RUNTIME_URL",
    "AVERION_TEST_UNTRUSTED_URL",
    "AVERION_TEST_INSECURE_URL",
    "AVERION_TEST_INSECURE_INDEX_URL",
    "AVERION_TEST_URL_SUBDOMAIN",
    "AVERION_TEST_URL_USERINFO",
    "AVERION_TEST_URL_PASSWORD",
    "AVERION_TEST_URL_PORT",
    "AVERION_TEST_URL_QUERY",
    "AVERION_TEST_URL_FRAGMENT",
];

/// Keys whose value is a comma-separated allowlist; must be in `REQUIRED`.
const LISTS: &[&str] = &[
    "AVERION_METADATA_HOSTS",
    "AVERION_CLIENT_HOSTS",
    "AVERION_LIBRARY_HOSTS",
    "AVERION_MS_VERIFICATION_HOSTS",
];

struct Values {
    path: PathBuf,
    entries: HashMap<&'static str, &'static str>,
    lists: HashMap<&'static str, &'static [&'static str]>,
    hosts: HashMap<&'static str, &'static str>,
}

static VALUES: OnceLock<Result<Values, String>> = OnceLock::new();

/// Loads `.env` up front so the launcher can print a readable error and exit
/// instead of panicking on first use. Accessors below panic with the same
/// message when they are reached first, which is how tests fail.
pub(crate) fn load() -> Result<(), String> {
    match VALUES.get_or_init(read) {
        Ok(_) => Ok(()),
        Err(message) => Err(message.clone()),
    }
}

/// Value of `key` from `.env`; panics with an explanatory message when the
/// file or key is missing.
pub(crate) fn get(key: &str) -> &'static str {
    let values = values();
    values
        .entries
        .get(key)
        .copied()
        .unwrap_or_else(|| panic!("{key} is not defined in {}", values.path.display()))
}

/// Optional `.env` value; `None` when absent or empty.
pub(crate) fn optional(key: &str) -> Option<&'static str> {
    values()
        .entries
        .get(key)
        .copied()
        .filter(|value| !value.is_empty())
}

/// Comma-separated allowlist from `.env` as a static slice.
pub(crate) fn list(key: &str) -> &'static [&'static str] {
    values()
        .lists
        .get(key)
        .copied()
        .unwrap_or_else(|| panic!("{key} is not a comma-separated key in .env"))
}

/// Host parsed from the URL stored under `key`.
pub(crate) fn host(key: &str) -> &'static str {
    values()
        .hosts
        .get(key)
        .copied()
        .unwrap_or_else(|| panic!("{key} in .env is not a URL with a host"))
}

/// A client ID: the process environment wins over `.env`, matching the
/// documented precedence; empty means "not configured".
pub(crate) fn client_id(key: &str) -> Option<String> {
    process_env::var(key)
        .ok()
        .or_else(|| optional(key).map(str::to_owned))
        .filter(|value| !value.is_empty())
}

fn values() -> &'static Values {
    match VALUES.get_or_init(read) {
        Ok(values) => values,
        Err(message) => panic!("{message}"),
    }
}

fn read() -> Result<Values, String> {
    let path = locate()?;
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("Averion could not read {}: {error}", path.display()))?;
    let entries = parse(&text, &path)?;
    let missing: Vec<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|key| entries.get(key).is_none_or(|value| value.is_empty()))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "Averion could not find {} in {}. Copy .env.example to .env and fill in every value.",
            missing.join(", "),
            path.display()
        ));
    }
    let mut lists: HashMap<&'static str, &'static [&'static str]> = HashMap::new();
    for key in LISTS {
        let parts: Vec<&'static str> = entries[*key]
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        lists.insert(*key, Box::leak(parts.into_boxed_slice()));
    }
    let mut hosts = HashMap::new();
    for (key, value) in &entries {
        if let Ok(url) = reqwest::Url::parse(value)
            && let Some(host) = url.host_str()
        {
            hosts.insert(*key, leak(host));
        }
    }
    Ok(Values {
        path,
        entries,
        lists,
        hosts,
    })
}

/// Parses `KEY=VALUE` lines; values are leaked so accessors can return
/// `&'static str` without repeated allocation.
fn parse(text: &str, path: &Path) -> Result<HashMap<&'static str, &'static str>, String> {
    let mut entries = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!(
                "Averion could not parse {}: expected KEY=VALUE, found \"{line}\"",
                path.display()
            ));
        };
        entries.insert(leak(key.trim()), leak(unquote(value.trim())));
    }
    Ok(entries)
}

/// `.env` next to the working directory first (development and tests), then
/// next to the executable (installed launchers started from anywhere).
fn locate() -> Result<PathBuf, String> {
    let mut searched = Vec::new();
    if let Ok(directory) = process_env::current_dir() {
        let candidate = directory.join(".env");
        searched.push(candidate.display().to_string());
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    if let Ok(executable) = process_env::current_exe()
        && let Some(directory) = executable.parent()
    {
        let candidate = directory.join(".env");
        searched.push(candidate.display().to_string());
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "Averion could not find a .env file (searched {}). Copy .env.example to .env.",
        searched.join(" and ")
    ))
}

fn unquote(value: &str) -> &str {
    let quoted = value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')));
    if quoted {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

fn leak(value: &str) -> &'static str {
    Box::leak(value.to_owned().into_boxed_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_file_defines_every_required_key() {
        let text = fs::read_to_string(".env.example").expect(".env.example must exist");
        let keys: Vec<&str> = text
            .lines()
            .filter_map(|line| line.trim().split_once('=').map(|(key, _)| key.trim()))
            .collect();
        for key in REQUIRED {
            assert!(keys.contains(key), ".env.example is missing {key}");
        }
        for key in LISTS {
            assert!(REQUIRED.contains(key), "{key} must be required");
        }
    }

    #[test]
    fn parsing_rejects_broken_lines_and_keeps_values_intact() {
        let path = Path::new(".env.example");
        assert!(parse("KEY without separator", path).is_err());
        let values = parse("# comment\nexport A= http://x \nB=\"quoted\"\n", path).unwrap();
        assert_eq!(values.get("A"), Some(&"http://x"));
        assert_eq!(values.get("B"), Some(&"quoted"));
    }
}
