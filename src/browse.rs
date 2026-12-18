use crate::{
    api::{Https, modrinth},
    download::{self, Checksum, Download, ExistingFile},
    game_directory::{GameDirectory, checked_subdirectory, is_link},
    modpacks,
};
use futures::FutureExt;
use serde::Deserialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const SEARCH_LIMIT: usize = 4 * 1024 * 1024;
const ICON_LIMIT: usize = 512 * 1024;
const VERSIONS_LIMIT: usize = 8 * 1024 * 1024;
const MAX_HITS: usize = 20;
const MAX_VERSIONS: usize = 40;
const MAX_TITLE: usize = 120;
const MAX_DESCRIPTION: usize = 500;
const MAX_FILENAME: usize = 128;
const MAX_PROFILE_ID: usize = 64;
const SHARED_ASSETS: [&str; 2] = ["resourcepacks", "shaderpacks"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Mod,
    ResourcePack,
    Shader,
    Modpack,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Mod, Kind::ResourcePack, Kind::Shader, Kind::Modpack];

    pub fn at(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mod => "Mods",
            Self::ResourcePack => "Resource Packs",
            Self::Shader => "Shaders",
            Self::Modpack => "Modpacks",
        }
    }

    pub fn is_file(self) -> bool {
        self != Self::Modpack
    }

    fn project_type(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
            Self::Modpack => "modpack",
        }
    }

    fn search_facet(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Mod => Some(("loaders", "fabric")),
            Self::ResourcePack => None,
            Self::Shader => Some(("loaders", "iris")),
            Self::Modpack => Some(("categories", "fabric")),
        }
    }

    fn loader(self) -> Option<&'static str> {
        match self {
            Self::Mod | Self::Modpack => Some("fabric"),
            Self::ResourcePack => None,
            Self::Shader => Some("iris"),
        }
    }

    fn folder(self) -> Option<&'static str> {
        match self {
            Self::Mod => Some("mods"),
            Self::ResourcePack => Some("resourcepacks"),
            Self::Shader => Some("shaderpacks"),
            Self::Modpack => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Profile {
    Version(&'static str),
    Modpack { name: String, minecraft: String },
}

impl Profile {
    pub fn label(&self) -> &str {
        match self {
            Self::Version(id) => id,
            Self::Modpack { name, .. } => name,
        }
    }

    pub fn game_version(&self) -> &str {
        match self {
            Self::Version(id) => id,
            Self::Modpack { minecraft, .. } => minecraft,
        }
    }

    fn base(&self) -> Result<PathBuf, String> {
        let name = self.label();
        if !valid_component(name) {
            return Err("The profile name cannot be used as a folder.".into());
        }
        let root = match self {
            Self::Version(_) => "profiles",
            Self::Modpack { .. } => "modpacks",
        };
        Ok(Path::new(root).join(name))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Hit {
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    /// Validated Modrinth CDN address of the project icon.
    #[serde(skip)]
    pub icon: Option<reqwest::Url>,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    hits: Vec<SearchHit>,
}

#[derive(Debug, Deserialize)]
struct SearchHit {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    icon_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProjectVersion {
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub files: Vec<VersionFile>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub hashes: Hashes,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Hashes {
    #[serde(default)]
    sha512: Option<String>,
    #[serde(default)]
    sha1: Option<String>,
}

pub fn primary_file(version: &ProjectVersion) -> Option<&VersionFile> {
    version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())
}

pub async fn search(
    https: &Https,
    kind: Kind,
    query: &str,
    game: Option<&str>,
) -> Result<Vec<Hit>, String> {
    let url = modrinth::search_url(query, kind.project_type(), kind.search_facet(), game)
        .ok_or("The Modrinth search address is unavailable.")?;
    let bytes = https
        .metadata(url, SEARCH_LIMIT)
        .await
        .map_err(|error| error.to_string())?;
    let response: SearchResponse =
        serde_json::from_slice(&bytes).map_err(|_| "Modrinth returned an unreadable search.")?;
    Ok(response
        .hits
        .into_iter()
        .filter_map(valid_hit)
        .take(MAX_HITS)
        .collect())
}

/// The icons of `hits`, downloaded in parallel and paired with their slug.
pub async fn icons(https: &Https, hits: &[Hit]) -> Vec<(String, Vec<u8>)> {
    let pending = hits.iter().filter_map(|hit| {
        let url = hit.icon.clone()?;
        let slug = hit.slug.clone();
        Some(async move {
            let bytes = https.metadata(url, ICON_LIMIT).await.ok()?;
            Some((slug, bytes))
        })
    });
    futures::future::join_all(pending)
        .await
        .into_iter()
        .flatten()
        .collect()
}

pub async fn versions(
    https: &Https,
    kind: Kind,
    slug: &str,
    game: &str,
) -> Result<Vec<ProjectVersion>, String> {
    let game_json = serde_json::to_string(&[game]).unwrap();
    let loaders_json = kind.loader().map(|loader| format!("[\"{loader}\"]"));
    let url = modrinth::project_versions_url(slug, &game_json, loaders_json.as_deref())
        .ok_or("The Modrinth project address is unavailable.")?;
    let bytes = https
        .metadata(url, VERSIONS_LIMIT)
        .await
        .map_err(|error| error.to_string())?;
    let mut list: Vec<ProjectVersion> = serde_json::from_slice(&bytes)
        .map_err(|_| "Modrinth returned an unreadable version list.")?;
    list.retain(|version| {
        version.version_type == "release"
            && version.game_versions.iter().any(|id| id == game)
            && kind
                .loader()
                .is_none_or(|loader| version.loaders.iter().any(|id| id == loader))
            && primary_file(version).is_some_and(valid_file)
    });
    list.truncate(MAX_VERSIONS);
    Ok(list)
}

pub async fn install(
    https: &Https,
    directory: &GameDirectory,
    kind: Kind,
    profile: &Profile,
    file: &VersionFile,
) -> Result<String, String> {
    if !valid_file(file) {
        return Err("That file cannot be installed.".into());
    }
    let destination = destination(directory, kind, profile, &file.filename)?;
    let url = modrinth::trusted_cdn_url(&file.url)
        .ok_or("This file is not hosted by the Modrinth CDN.")?;
    let checksum = checksum(file)?;
    let plan = Download {
        name: file.filename.clone().into(),
        destination: destination.clone(),
        expected_size: (file.size > 0).then_some(file.size),
        checksum: Some(checksum),
        existing: ExistingFile::ReplaceInvalid,
        open: Box::new({
            let https = https.clone();
            move || {
                let https = https.clone();
                let url = url.clone();
                async move { https.download(url).await }.boxed()
            }
        }),
    };
    // The sender must outlive the run: dropping it would cancel the download.
    let (_keep, cancel) = download::cancellation();
    download::run(std::slice::from_ref(&plan), cancel, |_| async {})
        .await
        .map_err(|error| error.to_string())?;
    if kind == Kind::Modpack {
        modpacks::import(directory, &destination).map_err(|error| error.to_string())?;
        return Ok(format!("{} imported.", file.filename));
    }
    Ok(format!("{} installed.", file.filename))
}

/// The game reads the shared directory, so the selected profile's packs are
/// copied there before every launch; the launcher-owned copies stay untouched.
pub fn sync_assets(directory: &GameDirectory, version: &str) -> io::Result<()> {
    for folder in SHARED_ASSETS {
        let source = directory.root().join("profiles").join(version).join(folder);
        let entries = match fs::read_dir(&source) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let target = checked_subdirectory(directory.root(), Path::new(folder))?;
        for entry in entries {
            let entry = entry?;
            let metadata = fs::symlink_metadata(entry.path())?;
            if !metadata.is_file() || is_link(&metadata) {
                continue;
            }
            crate::mods::copy_if_changed(&entry.path(), &target.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn destination(
    directory: &GameDirectory,
    kind: Kind,
    profile: &Profile,
    filename: &str,
) -> Result<PathBuf, String> {
    if !kind.is_file() {
        let base = checked_subdirectory(directory.root(), Path::new("cache/mrpacks"))
            .map_err(|error| format!("Could not open the download folder ({error})."))?;
        return Ok(base.join(filename));
    }
    let folder = kind.folder().ok_or("That project has no install folder.")?;
    let base = checked_subdirectory(directory.root(), &profile.base()?)
        .map_err(|error| format!("Could not open the profile folder ({error})."))?;
    Ok(base.join(folder).join(filename))
}

fn checksum(file: &VersionFile) -> Result<Checksum, String> {
    if let Some(hash) = file.hashes.sha512.as_deref().and_then(hex::<64>) {
        return Ok(Checksum::Sha512(hash));
    }
    if let Some(hash) = file.hashes.sha1.as_deref().and_then(hex::<20>) {
        return Ok(Checksum::Sha1(hash));
    }
    Err("That file carries no usable checksum.".into())
}

fn hex<const N: usize>(value: &str) -> Option<[u8; N]> {
    if value.len() != N * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut hash = [0; N];
    for (byte, pair) in hash.iter_mut().zip(value.as_bytes().as_chunks::<2>().0) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(hash)
}

fn valid_hit(hit: SearchHit) -> Option<Hit> {
    if !modrinth::valid_slug(&hit.slug) {
        return None;
    }
    let title = clip(hit.title.trim(), MAX_TITLE);
    if title.is_empty() {
        return None;
    }
    Some(Hit {
        slug: hit.slug,
        title,
        description: clip(hit.description.trim(), MAX_DESCRIPTION),
        downloads: hit.downloads,
        icon: hit.icon_url.as_deref().and_then(modrinth::trusted_cdn_url),
    })
}

fn valid_file(file: &VersionFile) -> bool {
    valid_component(&file.filename) && file.filename.len() <= MAX_FILENAME
}

fn valid_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_PROFILE_ID
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\'])
        && !value.chars().any(char::is_control)
}

fn clip(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(json: &str) -> ProjectVersion {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn kinds_map_to_search_facets_and_install_folders() {
        assert_eq!(Kind::Mod.folder(), Some("mods"));
        assert_eq!(Kind::ResourcePack.folder(), Some("resourcepacks"));
        assert_eq!(Kind::Shader.folder(), Some("shaderpacks"));
        assert_eq!(Kind::Modpack.folder(), None);
        assert_eq!(Kind::Mod.search_facet(), Some(("loaders", "fabric")));
        assert_eq!(Kind::Shader.search_facet(), Some(("loaders", "iris")));
        assert_eq!(Kind::ResourcePack.search_facet(), None);
        assert_eq!(Kind::Modpack.loader(), Some("fabric"));
        assert_eq!(Kind::ResourcePack.loader(), None);
        for (index, kind) in Kind::ALL.iter().enumerate() {
            assert_eq!(Kind::at(index), *kind);
            assert_eq!(kind.index(), index);
        }
        assert_eq!(Kind::at(99), Kind::Mod);
    }

    #[test]
    fn a_version_list_keeps_only_releases_that_match_the_profile() {
        let game = "1.21.11";
        let matching = version(
            r#"{"version_number":"1.0","version_type":"release","game_versions":["1.21.11"],"loaders":["fabric"],"files":[{"url":"https://cdn.modrinth.com/a.jar","filename":"a.jar","primary":true,"size":3,"hashes":{"sha512":"00"}}]}"#,
        );
        let other_game = version(
            r#"{"version_number":"1.1","version_type":"release","game_versions":["1.20.1"],"loaders":["fabric"],"files":[{"url":"u","filename":"b.jar","primary":true}]}"#,
        );
        let beta = version(
            r#"{"version_number":"1.2","version_type":"beta","game_versions":["1.21.11"],"loaders":["fabric"],"files":[{"url":"u","filename":"c.jar","primary":true}]}"#,
        );
        let wrong_loader = version(
            r#"{"version_number":"1.3","version_type":"release","game_versions":["1.21.11"],"loaders":["neoforge"],"files":[{"url":"u","filename":"d.jar","primary":true}]}"#,
        );
        let no_file = version(
            r#"{"version_number":"1.4","version_type":"release","game_versions":["1.21.11"],"loaders":["fabric"],"files":[]}"#,
        );

        let mut all = vec![matching, other_game, beta, wrong_loader, no_file];
        all.retain(|version| {
            version.version_type == "release"
                && version.game_versions.iter().any(|id| id == game)
                && Kind::Mod
                    .loader()
                    .is_none_or(|loader| version.loaders.iter().any(|id| id == loader))
                && primary_file(version).is_some_and(valid_file)
        });
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].version_number, "1.0");
    }

    #[test]
    fn the_primary_file_wins_and_falls_back_to_the_first_one() {
        let primary = version(
            r#"{"version_number":"1","files":[{"url":"u","filename":"side.jar","primary":false},{"url":"u","filename":"main.jar","primary":true}]}"#,
        );
        assert_eq!(primary_file(&primary).unwrap().filename, "main.jar");
        let only = version(
            r#"{"version_number":"2","files":[{"url":"u","filename":"only.jar","primary":false}]}"#,
        );
        assert_eq!(primary_file(&only).unwrap().filename, "only.jar");
        assert!(primary_file(&version(r#"{"version_number":"3"}"#)).is_none());
    }

    #[test]
    fn checksums_prefer_sha512_and_reject_unusable_digests() {
        let sha512 = "ab".repeat(64);
        let sha1 = "cd".repeat(20);
        let file = |hashes: &str| {
            version(&format!(
                r#"{{"version_number":"1","files":[{{"url":"u","filename":"a.jar","hashes":{hashes}}}]}}"#
            ))
            .files
            .remove(0)
        };
        assert!(matches!(
            checksum(&file(&format!(r#"{{"sha512":"{sha512}"}}"#))).unwrap(),
            Checksum::Sha512(_)
        ));
        assert!(matches!(
            checksum(&file(&format!(r#"{{"sha1":"{sha1}"}}"#))).unwrap(),
            Checksum::Sha1(_)
        ));
        assert!(checksum(&file(r#"{"sha512":"zz"}"#)).is_err());
        assert!(checksum(&file("{}")).is_err());
    }

    #[test]
    fn profile_folders_are_confined_to_their_own_tree() {
        let version = Profile::Version("1.21.11");
        assert_eq!(version.base().unwrap(), PathBuf::from("profiles/1.21.11"));
        let pack = Profile::Modpack {
            name: "Fabulously Optimized".into(),
            minecraft: "1.21.11".into(),
        };
        assert_eq!(
            pack.base().unwrap(),
            PathBuf::from("modpacks/Fabulously Optimized")
        );
        assert_eq!(pack.game_version(), "1.21.11");
        for name in ["", ".", "..", "a/b", "a\\b"] {
            let bad = Profile::Modpack {
                name: name.into(),
                minecraft: "1.21.11".into(),
            };
            assert!(bad.base().is_err(), "{name}");
        }
    }

    #[test]
    fn search_hits_are_dropped_or_bounded_before_they_are_kept() {
        let hit = |slug: &str, title: &str, description: &str| SearchHit {
            slug: slug.into(),
            title: title.into(),
            description: description.into(),
            downloads: 7,
            icon_url: None,
        };
        assert!(valid_hit(hit("../../etc", "Bad", "")).is_none());
        assert!(valid_hit(hit("good", "", "")).is_none());
        let kept = valid_hit(hit("good", "  Sodium  ", &"d".repeat(900))).unwrap();
        assert_eq!(kept.title, "Sodium");
        assert_eq!(kept.downloads, 7);
        assert_eq!(kept.description.chars().count(), MAX_DESCRIPTION);
    }

    #[test]
    fn only_trusted_cdn_icons_are_kept() {
        let hit = |icon_url: Option<&str>| SearchHit {
            slug: "sodium".into(),
            title: "Sodium".into(),
            description: String::new(),
            downloads: 7,
            icon_url: icon_url.map(str::to_owned),
        };
        let icon = valid_hit(hit(Some("https://cdn.modrinth.com/data/abc/icon.png")))
            .unwrap()
            .icon;
        assert_eq!(
            icon.as_ref().and_then(|url| url.host_str()),
            Some("cdn.modrinth.com")
        );
        assert!(
            valid_hit(hit(Some("https://evil.example/icon.png")))
                .unwrap()
                .icon
                .is_none()
        );
        assert!(valid_hit(hit(None)).unwrap().icon.is_none());
    }

    #[test]
    #[ignore = "queries the live Modrinth search API over HTTPS"]
    fn live_search_returns_hits_for_every_kind() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let https = Https::default();
            for kind in Kind::ALL {
                let hits = search(&https, kind, "", Some("1.21.11"))
                    .await
                    .unwrap_or_else(|error| panic!("{kind:?} search failed: {error}"));
                assert!(!hits.is_empty(), "{kind:?} returned no hits");
            }
            let hits = search(&https, Kind::Mod, "sodium", Some("1.21.11"))
                .await
                .unwrap();
            assert!(hits.iter().any(|hit| hit.slug == "sodium"), "{hits:?}");
            let icons = icons(&https, &hits).await;
            let expected = hits.iter().filter(|hit| hit.icon.is_some()).count();
            assert_eq!(icons.len(), expected, "a project icon failed to download");
            for (_, bytes) in &icons {
                assert!(
                    crate::ui::art::project_icon(bytes).is_some(),
                    "a downloaded icon did not decode"
                );
            }
        });
    }

    #[test]
    fn the_shared_asset_mirror_copies_profile_files_into_the_game_directory() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        directory.prepare().unwrap();
        sync_assets(&directory, "1.21.11").unwrap();

        let source = directory.root().join("profiles/1.21.11/resourcepacks");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("pack.zip"), b"pack").unwrap();
        sync_assets(&directory, "1.21.11").unwrap();

        let target = directory.root().join("resourcepacks");
        assert_eq!(fs::read(target.join("pack.zip")).unwrap(), b"pack");
        fs::remove_file(source.join("pack.zip")).unwrap();
        sync_assets(&directory, "1.21.11").unwrap();
        assert!(target.join("pack.zip").exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_shared_asset_mirror_never_follows_symlinks_out_of_the_profile() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        directory.prepare().unwrap();
        let source = directory.root().join("profiles/1.21.11/shaderpacks");
        fs::create_dir_all(&source).unwrap();
        std::os::unix::fs::symlink("/etc/hostname", source.join("link.zip")).unwrap();

        sync_assets(&directory, "1.21.11").unwrap();
        assert!(!directory.root().join("shaderpacks/link.zip").exists());
    }
}
