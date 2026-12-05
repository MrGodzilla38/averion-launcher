use super::client::parse_trusted_url;
use reqwest::Url;

pub(crate) const META_HOST: &str = "meta.fabricmc.net";
pub(crate) const MAVEN_HOST: &str = "maven.fabricmc.net";
pub(crate) const MAVEN_URL: &str = "https://maven.fabricmc.net/";

pub(crate) fn loader_versions_url(game: &str) -> Option<Url> {
    parse_trusted_url(
        &format!("https://{META_HOST}/v2/versions/loader/{game}"),
        &[META_HOST],
    )
}

pub(crate) fn loader_profile_url(game: &str, loader: &str) -> Option<Url> {
    parse_trusted_url(
        &format!("https://{META_HOST}/v2/versions/loader/{game}/{loader}/profile/json"),
        &[META_HOST],
    )
}

pub(crate) fn library_url(base: &str, path: &str) -> Option<Url> {
    parse_trusted_url(&format!("{base}{path}"), &[MAVEN_HOST])
}

pub(crate) fn library_checksum_url(url: &Url) -> Option<Url> {
    parse_trusted_url(&format!("{url}.sha256"), &[MAVEN_HOST])
}
