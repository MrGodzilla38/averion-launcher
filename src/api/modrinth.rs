use super::client::parse_trusted_url;
use crate::config::env;
use reqwest::Url;

const SLUG_LIMIT: usize = 64;

pub(crate) fn search_url(
    query: &str,
    project_type: &str,
    facet: Option<(&str, &str)>,
) -> Option<Url> {
    let base = env::get("AVERION_MODRINTH_API_URL");
    let mut facets = vec![format!("\"project_type:{project_type}\"")];
    if let Some((field, value)) = facet {
        facets.push(format!("\"{field}:{value}\""));
    }
    let mut url = parse_trusted_url(
        &format!("{base}v2/search"),
        &[env::host("AVERION_MODRINTH_API_URL")],
    )?;
    url.query_pairs_mut()
        .append_pair("query", query)
        .append_pair("limit", "20")
        .append_pair("facets", &format!("[{}]", facets.join(",")));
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
        let url = search_url("sodium", "mod", Some(("loaders", "fabric"))).unwrap();
        assert_eq!(url.host_str(), Some("api.modrinth.com"));
        let query = url.query().unwrap();
        assert!(query.contains("query=sodium"));
        assert!(query.contains("project_type%3Amod"));
        assert!(query.contains("loaders%3Afabric"));
    }

    #[test]
    fn search_url_accepts_an_empty_query_for_browsing() {
        let url = search_url("", "shader", None).unwrap();
        assert!(url.query().unwrap().contains("project_type%3Ashader"));
        assert!(!url.query().unwrap().contains("loaders"));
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
}
