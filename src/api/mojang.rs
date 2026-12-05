use super::client::{Error, Https, parse_trusted_url};
use reqwest::Url;

pub(crate) const MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub(crate) const JAVA_RUNTIME_CATALOG_URL: &str = "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
pub(crate) const METADATA_HOSTS: &[&str] = &["piston-meta.mojang.com", "launchermeta.mojang.com"];
pub(crate) const CLIENT_HOSTS: &[&str] = &["piston-data.mojang.com", "launcher.mojang.com"];
pub(crate) const ASSET_HOST: &str = "resources.download.minecraft.net";
pub(crate) const TEXTURE_HOST: &str = "textures.minecraft.net";

pub(crate) fn manifest_url() -> Option<Url> {
    parse_trusted_url(MANIFEST_URL, METADATA_HOSTS)
}

pub(crate) fn java_runtime_catalog_url() -> Option<Url> {
    parse_trusted_url(JAVA_RUNTIME_CATALOG_URL, METADATA_HOSTS)
}

pub(crate) fn asset_object_url(hash: &str) -> Option<Url> {
    let prefix = hash.get(..2)?;
    let url = format!("https://{ASSET_HOST}/{prefix}/{hash}");
    parse_trusted_url(&url, &[ASSET_HOST])
}

pub(crate) fn player_lookup_url(name: &str) -> Option<Url> {
    Url::parse(&format!(
        "https://api.minecraftservices.com/minecraft/profile/lookup/name/{name}"
    ))
    .ok()
}

pub(crate) fn session_profile_url(id: &str) -> Option<Url> {
    Url::parse(&format!(
        "https://sessionserver.mojang.com/session/minecraft/profile/{id}"
    ))
    .ok()
}

pub(crate) fn skin_texture_url(digest: &str) -> Option<Url> {
    Url::parse(&format!("https://{TEXTURE_HOST}/texture/{digest}")).ok()
}

pub(crate) async fn fetch_metadata(
    https: &Https,
    url: Url,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    https.metadata(url, limit).await
}
