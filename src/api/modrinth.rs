use super::client::parse_trusted_url;
use crate::config::env;
use reqwest::Url;

const SLUG_LIMIT: usize = 64;

pub(crate) fn search_url(
    query: &str,
    project_type: &str,
    facet: Option<(&str, &str)>,
    game_version: Option<&str>,
) -> Option<Url> {
    let base = env::get("AVERION_MODRINTH_API_URL");
    // Every facet must be its own JSON group; a flat list makes /search answer 400.
    let mut groups = vec![vec![format!("project_type:{project_type}")]];
    if let Some((field, value)) = facet {
        groups.push(vec![format!("{field}:{value}")]);
    }
    if let Some(version) = game_version {
        groups.push(vec![format!("versions:{version}")]);
    }
    let facets = serde_json::to_string(&groups).ok()?;
    let mut url = parse_trusted_url(
        &format!("{base}v2/search"),
        &[env::host("AVERION_MODRINTH_API_URL")],
    )?;
    url.query_pairs_mut()
        .append_pair("query", query)
        .append_pair("limit", "20")
        .append_pair("facets", &facets);
    Some(url)
}

pub(crate) fn project_versions_url(
    project: &str,
    game_versions_json: &str,
    loaders_json: Option<&str>,
) -> Option<Url> {
    if !valid_slug(project) {
        return None;
    }
    let base = env::get("AVERION_MODRINTH_API_URL");
    let mut url = parse_trusted_url(
        &format!("{base}v2/project/{project}/version"),
        &[env::host("AVERION_MODRINTH_API_URL")],
    )?;
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("game_versions", game_versions_json)
            .append_pair("include_changelog", "false");
        if let Some(loaders) = loaders_json {
            query.append_pair("loaders", loaders);
        }
    }
    Some(url)
}

pub(crate) fn version_url(id: &str) -> Option<Url> {
    if !valid_slug(id) {
        return None;
    }
    let base = env::get("AVERION_MODRINTH_API_URL");
    parse_trusted_url(
        &format!("{base}v2/version/{id}"),
        &[env::host("AVERION_MODRINTH_API_URL")],
    )
}

pub(crate) fn trusted_cdn_url(value: &str) -> Option<Url> {
    parse_trusted_url(value, &[env::host("AVERION_MODRINTH_CDN_URL")])
}

pub(crate) fn valid_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= SLUG_LIMIT
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        && value.bytes().any(|byte| byte.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_url_carries_the_query_and_the_project_type_facet() {
        let url = search_url("sodium", "mod", Some(("loaders", "fabric")), None).unwrap();
        assert_eq!(url.host_str(), Some("api.modrinth.com"));
        let query = url.query().unwrap();
        assert!(query.contains("query=sodium"));
        assert!(query.contains("project_type%3Amod"));
        assert!(query.contains("loaders%3Afabric"));
    }

    #[test]
    fn search_facets_are_json_groups_and_carry_the_profile_version() {
        let url = search_url("", "mod", Some(("loaders", "fabric")), Some("1.21.11")).unwrap();
        let facets = url
            .query_pairs()
            .find(|(key, _)| key == "facets")
            .map(|(_, value)| value.into_owned())
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Vec<Vec<String>>>(&facets).unwrap(),
            vec![
                vec!["project_type:mod".to_owned()],
                vec!["loaders:fabric".to_owned()],
                vec!["versions:1.21.11".to_owned()],
            ]
        );
        assert!(url.query_pairs().all(|(key, _)| key != "loaders"));
    }

    #[test]
    fn search_url_accepts_an_empty_query_for_browsing() {
        let url = search_url("", "shader", None, None).unwrap();
        assert!(url.query().unwrap().contains("project_type%3Ashader"));
        assert!(!url.query().unwrap().contains("loaders"));
        assert!(!url.query().unwrap().contains("versions"));
    }

    #[test]
    fn version_urls_reject_project_ids_that_could_leave_the_project_path() {
        assert!(
            project_versions_url("fabric-api", r#"["1.21.11"]"#, Some(r#"["fabric"]"#)).is_some()
        );
        assert!(project_versions_url("../..", r#"["1.21.11"]"#, None).is_none());
        assert!(project_versions_url("sodium?x=1", r#"["1.21.11"]"#, None).is_none());
        assert!(project_versions_url("", r#"["1.21.11"]"#, None).is_none());
        assert!(project_versions_url(&"a".repeat(65), r#"["1.21.11"]"#, None).is_none());
    }

    #[test]
    fn version_urls_only_filter_by_loader_when_one_is_given() {
        let with = project_versions_url("sodium", r#"["1.21.11"]"#, Some(r#"["fabric"]"#)).unwrap();
        assert!(with.query().unwrap().contains("loaders="));
        let without = project_versions_url("sodium", r#"["1.21.11"]"#, None).unwrap();
        assert!(!without.query().unwrap().contains("loaders="));
    }

    #[test]
    fn single_version_urls_stay_on_the_trusted_api_host() {
        let url = version_url("j3mBjGqM").unwrap();
        assert_eq!(url.host_str(), Some("api.modrinth.com"));
        assert_eq!(url.path(), "/v2/version/j3mBjGqM");
        assert!(url.query().is_none());
        assert!(version_url("../..").is_none());
        assert!(version_url("").is_none());
        assert!(version_url("sodium/x").is_none());
        assert!(version_url(&"a".repeat(65)).is_none());
    }
}
