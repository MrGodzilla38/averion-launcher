use super::client::parse_trusted_url;
use reqwest::Url;

pub(crate) const API_HOST: &str = "api.github.com";
pub(crate) const WEB_HOST: &str = "github.com";
pub(crate) const RELEASE_ASSET_HOST: &str = "release-assets.githubusercontent.com";
pub(crate) const AVERION_CLIENT_RELEASES_URL: &str =
    "https://api.github.com/repos/MrGodzilla38/averion-client/releases";
pub(crate) const AVERION_CLIENT_ASSETS_URL: &str =
    "https://github.com/MrGodzilla38/averion-client/releases/download";

pub(crate) fn releases_page_url(page: u32, per_page: u32) -> Option<Url> {
    let mut url = parse_trusted_url(AVERION_CLIENT_RELEASES_URL, &[API_HOST])?;
    url.query_pairs_mut()
        .append_pair("per_page", &per_page.to_string())
        .append_pair("page", &page.to_string());
    Some(url)
}

pub(crate) fn latest_releases_url(per_page: u32) -> Option<Url> {
    let mut url = parse_trusted_url(AVERION_CLIENT_RELEASES_URL, &[API_HOST])?;
    url.query_pairs_mut()
        .append_pair("per_page", &per_page.to_string());
    Some(url)
}

pub(crate) fn trusted_asset_url(value: &str) -> Option<Url> {
    parse_trusted_url(value, &[WEB_HOST])
}

pub(crate) fn is_release_asset_target(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(RELEASE_ASSET_HOST)
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
}
