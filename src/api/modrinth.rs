use super::client::parse_trusted_url;
use reqwest::Url;

pub(crate) const API_HOST: &str = "api.modrinth.com";
pub(crate) const CDN_HOST: &str = "cdn.modrinth.com";
pub(crate) const BROWSE_URL: &str = "https://modrinth.com/mods";

pub(crate) fn project_versions_url(project: &str, game_versions_json: &str) -> Option<Url> {
    let mut url = parse_trusted_url(
        &format!("https://{API_HOST}/v2/project/{project}/version"),
        &[API_HOST],
    )?;
    url.query_pairs_mut()
        .append_pair("loaders", r#"["fabric"]"#)
        .append_pair("game_versions", game_versions_json)
        .append_pair("include_changelog", "false");
    Some(url)
}

pub(crate) fn trusted_cdn_url(value: &str) -> Option<Url> {
    parse_trusted_url(value, &[CDN_HOST])
}
