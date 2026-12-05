use super::client::parse_trusted_url;
use crate::config::env;
use reqwest::Url;

pub(crate) fn project_versions_url(project: &str, game_versions_json: &str) -> Option<Url> {
    let base = env::get("AVERION_MODRINTH_API_URL");
    let mut url = parse_trusted_url(
        &format!("{base}v2/project/{project}/version"),
        &[env::host("AVERION_MODRINTH_API_URL")],
    )?;
    url.query_pairs_mut()
        .append_pair("loaders", r#"["fabric"]"#)
        .append_pair("game_versions", game_versions_json)
        .append_pair("include_changelog", "false");
    Some(url)
}

pub(crate) fn trusted_cdn_url(value: &str) -> Option<Url> {
    parse_trusted_url(value, &[env::host("AVERION_MODRINTH_CDN_URL")])
}
