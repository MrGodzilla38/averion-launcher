use super::client::parse_trusted_url;
use crate::config::env;
use reqwest::Url;

pub(crate) fn loader_versions_url(game: &str) -> Option<Url> {
    let base = env::get("AVERION_FABRIC_META_URL");
    parse_trusted_url(
        &format!("{base}v2/versions/loader/{game}"),
        &[env::host("AVERION_FABRIC_META_URL")],
    )
}

pub(crate) fn loader_profile_url(game: &str, loader: &str) -> Option<Url> {
    let base = env::get("AVERION_FABRIC_META_URL");
    parse_trusted_url(
        &format!("{base}v2/versions/loader/{game}/{loader}/profile/json"),
        &[env::host("AVERION_FABRIC_META_URL")],
    )
}

pub(crate) fn library_url(base: &str, path: &str) -> Option<Url> {
    parse_trusted_url(
        &format!("{base}{path}"),
        &[env::host("AVERION_FABRIC_MAVEN_URL")],
    )
}

pub(crate) fn library_checksum_url(url: &Url) -> Option<Url> {
    parse_trusted_url(
        &format!("{url}.sha256"),
        &[env::host("AVERION_FABRIC_MAVEN_URL")],
    )
}
