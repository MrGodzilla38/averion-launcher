use super::client::parse_trusted_url;
use crate::config::env;
use reqwest::Url;

pub(crate) fn releases_page_url(page: u32, per_page: u32) -> Option<Url> {
    let releases = env::get("AVERION_GITHUB_RELEASES_URL");
    let mut url = parse_trusted_url(releases, &[env::host("AVERION_GITHUB_RELEASES_URL")])?;
    url.query_pairs_mut()
        .append_pair("per_page", &per_page.to_string())
        .append_pair("page", &page.to_string());
    Some(url)
}

pub(crate) fn latest_releases_url(per_page: u32) -> Option<Url> {
    let releases = env::get("AVERION_GITHUB_RELEASES_URL");
    let mut url = parse_trusted_url(releases, &[env::host("AVERION_GITHUB_RELEASES_URL")])?;
    url.query_pairs_mut()
        .append_pair("per_page", &per_page.to_string());
    Some(url)
}

pub(crate) fn trusted_asset_url(value: &str) -> Option<Url> {
    parse_trusted_url(value, &[env::host("AVERION_GITHUB_WEB_URL")])
}

pub(crate) fn is_release_asset_target(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(env::host("AVERION_GITHUB_RELEASE_ASSET_URL"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
}
