use super::client::{Error, Https, parse_trusted_url};
use crate::config::env;
use reqwest::Url;

pub(crate) fn manifest_url() -> Option<Url> {
    parse_trusted_url(
        env::get("AVERION_VERSION_MANIFEST_URL"),
        env::list("AVERION_METADATA_HOSTS"),
    )
}

pub(crate) fn java_runtime_catalog_url() -> Option<Url> {
    parse_trusted_url(
        env::get("AVERION_JAVA_RUNTIME_CATALOG_URL"),
        env::list("AVERION_METADATA_HOSTS"),
    )
}

pub(crate) fn asset_object_url(hash: &str) -> Option<Url> {
    let prefix = hash.get(..2)?;
    let url = format!("{}{prefix}/{hash}", env::get("AVERION_ASSET_BASE_URL"));
    parse_trusted_url(&url, &[env::host("AVERION_ASSET_BASE_URL")])
}

pub(crate) fn player_lookup_url(name: &str) -> Option<Url> {
    Url::parse(&format!("{}{name}", env::get("AVERION_PLAYER_LOOKUP_URL"))).ok()
}

pub(crate) fn session_profile_url(id: &str) -> Option<Url> {
    Url::parse(&format!("{}{id}", env::get("AVERION_SESSION_PROFILE_URL"))).ok()
}

pub(crate) fn skin_texture_url(digest: &str) -> Option<Url> {
    Url::parse(&format!("{}{digest}", env::get("AVERION_SKIN_TEXTURE_URL"))).ok()
}

pub(crate) async fn fetch_metadata(
    https: &Https,
    url: Url,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    https.metadata(url, limit).await
}
