use crate::game_directory::GameDirectory;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

#[cfg(test)]
use std::io::Write;

const FILE_LIMIT: u64 = 4 * 1024 * 1024;
const MAX_MODS: usize = 256;
const MAX_BUILDS: usize = 64;
const MAX_TARGETS: usize = 64;
const MAX_ID: usize = 64;
const MAX_NAME: usize = 64;
const MAX_FILE: usize = 128;
const MAX_VERSION: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Build {
    file: String,
    minecraft: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Mod {
    id: String,
    name: String,
    builds: Vec<Build>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registry {
    mods: Vec<Mod>,
}

impl Registry {
    fn validate(&self) -> bool {
        if self.mods.len() > MAX_MODS {
            return false;
        }
        for (index, entry) in self.mods.iter().enumerate() {
            if !valid_id(&entry.id)
                || !valid_name(&entry.name)
                || crate::mojang::is_managed_mod(&entry.id)
                || self.mods[..index].iter().any(|other| other.id == entry.id)
                || entry.builds.is_empty()
                || entry.builds.len() > MAX_BUILDS
            {
                return false;
            }
            let mut targets: Vec<&str> = Vec::new();
            for build in &entry.builds {
                if !valid_file(&build.file)
                    || build.minecraft.is_empty()
                    || build.minecraft.len() > MAX_TARGETS
                {
                    return false;
                }
                for version in &build.minecraft {
                    if !valid_version(version) || targets.contains(&version.as_str()) {
                        return false;
                    }
                    targets.push(version);
                }
            }
        }
        true
    }
}

pub(crate) fn load(directory: &GameDirectory) -> io::Result<Registry> {
    let path = directory.mods_registry_file();
    let mut bytes = Vec::new();
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !crate::game_directory::is_link(&metadata) => {
            fs::File::open(&path)?
                .take(FILE_LIMIT + 1)
                .read_to_end(&mut bytes)?;
        }
        Ok(_) => return Err(ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Registry::default()),
        Err(error) => return Err(error),
    }
    let invalid = || {
        io::Error::new(
            ErrorKind::InvalidData,
            "The saved mod list could not be read",
        )
    };
    if bytes.len() > FILE_LIMIT as usize {
        return Err(invalid());
    }
    let registry: Registry = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if !registry.validate() {
        return Err(invalid());
    }
    Ok(registry)
}

#[cfg(test)]
fn write(directory: &GameDirectory, registry: &Registry) -> io::Result<()> {
    directory.prepare_config()?;
    let path = directory.mods_registry_file();
    let document = serde_json::to_vec(registry).map_err(|_| ErrorKind::InvalidData)?;
    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    let mut stage = tempfile::Builder::new()
        .prefix(".averion-")
        .suffix(".part")
        .tempfile_in(parent)?;
    stage.write_all(&document)?;
    stage.write_all(b"\n")?;
    stage.as_file().sync_all()?;
    stage.persist(&path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
pub fn add(
    directory: &GameDirectory,
    source: &Path,
    id: &str,
    name: &str,
    minecraft: &[&str],
) -> io::Result<Registry> {
    if !valid_id(id)
        || minecraft.is_empty()
        || minecraft.len() > MAX_TARGETS
        || !minecraft.iter().all(|version| valid_version(version))
    {
        return Err(reject("The mod version selection is invalid"));
    }
    let name = name.trim();
    if !valid_name(name) {
        return Err(reject("Enter a mod name of 1 to 64 characters"));
    }
    if crate::mojang::is_managed_mod(id) {
        return Err(reject("Averion installs and updates this mod itself"));
    }
    let file = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if !valid_file(file) {
        return Err(reject("The mod file must be a JAR"));
    }
    let metadata = fs::symlink_metadata(source)?;
    if !metadata.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }

    let mut registry = load(directory)?;
    let index = match registry.mods.iter().position(|entry| entry.id == id) {
        Some(index) => index,
        None => {
            registry.mods.push(Mod {
                id: id.to_owned(),
                name: name.to_owned(),
                builds: Vec::new(),
            });
            registry.mods.len() - 1
        }
    };
    if registry.mods[index].builds.len() >= MAX_BUILDS {
        return Err(reject("This mod already has the maximum number of files"));
    }
    if registry.mods[index].builds.iter().any(|build| {
        build
            .minecraft
            .iter()
            .any(|version| minecraft.contains(&version.as_str()))
    }) {
        return Err(reject(
            "This mod already covers one of those Minecraft versions",
        ));
    }
    let target = stored(directory, id).join(file);
    crate::game_directory::checked_subdirectory(directory.root(), &Path::new("mods").join(id))?;
    copy_if_changed(source, &target)?;

    registry.mods[index].name = name.to_owned();
    registry.mods[index].builds.push(Build {
        file: file.to_owned(),
        minecraft: minecraft
            .iter()
            .map(|version| (*version).to_owned())
            .collect(),
    });
    write(directory, &registry)?;
    sync_all(directory, &installed_versions(directory))?;
    Ok(registry)
}

pub(crate) fn sync(directory: &GameDirectory, minecraft: &str) -> io::Result<()> {
    if !valid_version(minecraft) {
        return Err(ErrorKind::InvalidInput.into());
    }
    apply(&load(directory)?, directory, minecraft)
}

pub(crate) fn sync_all(directory: &GameDirectory, versions: &[&str]) -> io::Result<()> {
    let registry = load(directory)?;
    if registry.mods.is_empty() {
        return Ok(());
    }
    for version in versions {
        apply(&registry, directory, version)?;
    }
    Ok(())
}

fn apply(registry: &Registry, directory: &GameDirectory, minecraft: &str) -> io::Result<()> {
    if !valid_version(minecraft) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let wanted: Vec<(&Mod, &Build)> = registry
        .mods
        .iter()
        .filter_map(|entry| {
            entry
                .builds
                .iter()
                .find(|build| build.minecraft.iter().any(|version| version == minecraft))
                .map(|build| (entry, build))
        })
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let folder = directory.prepare_user_mods(minecraft)?;
    for (entry, build) in wanted {
        let source = stored(directory, &entry.id).join(&build.file);
        let metadata = fs::symlink_metadata(&source).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("The stored file for {} is unavailable", entry.name),
            )
        })?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                ErrorKind::NotFound,
                format!("The stored file for {} is unavailable", entry.name),
            ));
        }
        copy_if_changed(&source, &folder.join(&build.file))?;
    }
    Ok(())
}

#[cfg(test)]
fn installed_versions(directory: &GameDirectory) -> Vec<&'static str> {
    crate::catalog::VERSIONS
        .iter()
        .map(|version| version.id)
        .filter(|id| crate::mojang::has_installation_record(directory, id))
        .collect()
}

fn stored(directory: &GameDirectory, id: &str) -> PathBuf {
    directory.root().join("mods").join(id)
}

pub(crate) fn copy_if_changed(source: &Path, destination: &Path) -> io::Result<()> {
    let expected = fs::metadata(source)?.len();
    match fs::metadata(destination) {
        Ok(current) if current.len() == expected => return Ok(()),
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::copy(source, destination).map(|_| ())
}

#[cfg(test)]
fn reject(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

fn bounded(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max
}

fn valid_id(value: &str) -> bool {
    bounded(value, MAX_ID)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub(crate) fn valid_version(value: &str) -> bool {
    bounded(value, MAX_VERSION)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_file(value: &str) -> bool {
    bounded(value, MAX_FILE)
        && value.ends_with(".jar")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub(crate) fn valid_name(value: &str) -> bool {
    let trimmed = value.trim();
    bounded(trimmed, MAX_NAME) && !trimmed.chars().any(char::is_control)
}

pub(crate) fn valid_component(value: &str) -> bool {
    bounded(value, MAX_NAME)
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\'])
        && !value.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> (tempfile::TempDir, GameDirectory) {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        directory.prepare().unwrap();
        (base, directory)
    }

    fn jar(base: &Path, name: &str, content: &[u8]) -> PathBuf {
        let path = base.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn an_empty_directory_loads_an_empty_registry() {
        let (_base, directory) = fixture();
        assert_eq!(load(&directory).unwrap(), Registry::default());
    }

    #[test]
    fn registry_round_trips_and_rejects_damaged_documents() {
        let (base, directory) = fixture();
        let source = jar(base.path(), "example.jar", b"jar");
        let added = add(&directory, &source, "example", "Example", &["1.21.11"]).unwrap();
        assert_eq!(load(&directory).unwrap(), added);
        assert!(
            fs::read_to_string(directory.mods_registry_file())
                .unwrap()
                .contains("\"id\":\"example\"")
        );

        let path = directory.mods_registry_file();
        fs::write(&path, b"not json").unwrap();
        assert!(load(&directory).is_err());
        fs::write(&path, b"{\"mods\":[{\"id\":\"sodium\",\"name\":\"Sodium\",\"builds\":[{\"file\":\"sodium.jar\",\"minecraft\":[\"1.21.11\"]}]}]}").unwrap();
        assert!(load(&directory).is_err());
        fs::write(&path, b"{\"mods\":[{\"id\":\"example\",\"name\":\"Example\",\"builds\":[{\"file\":\"../../evil.jar\",\"minecraft\":[\"1.21.11\"]}]}]}").unwrap();
        assert!(load(&directory).is_err());
    }

    #[test]
    fn managed_mods_cannot_enter_the_user_registry() {
        let (base, directory) = fixture();
        for id in [
            "fabric-api",
            "averion_client",
            "sodium",
            "lithium",
            "ferritecore",
        ] {
            let source = jar(base.path(), &format!("{id}.jar"), b"jar");
            let error = add(&directory, &source, id, id, &["1.21.11"]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);
        }
        assert_eq!(load(&directory).unwrap(), Registry::default());
    }

    #[test]
    fn a_mod_gains_one_build_per_minecraft_version() {
        let (base, directory) = fixture();
        let first = jar(base.path(), "example-1.21.jar", b"one");
        let second = jar(base.path(), "example-1.20.jar", b"two");
        add(&directory, &first, "example", "Example", &["1.21.11"]).unwrap();
        add(&directory, &second, "example", "Example", &["1.20.1"]).unwrap();
        let registry = load(&directory).unwrap();
        assert_eq!(registry.mods.len(), 1);
        assert_eq!(registry.mods[0].builds.len(), 2);

        let conflict = jar(base.path(), "example-again.jar", b"three");
        let error = add(&directory, &conflict, "example", "Example", &["1.20.1"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        assert_eq!(load(&directory).unwrap(), registry);
    }

    #[test]
    fn only_the_build_matching_the_profile_is_copied() {
        let (base, directory) = fixture();
        let modern = jar(base.path(), "example-1.21.jar", b"modern");
        let legacy = jar(base.path(), "example-1.20.jar", b"legacy");
        add(&directory, &modern, "example", "Example", &["1.21.11"]).unwrap();
        add(&directory, &legacy, "example", "Example", &["1.20.1"]).unwrap();

        sync(&directory, "1.21.11").unwrap();
        sync(&directory, "1.20.1").unwrap();
        sync(&directory, "1.16.5").unwrap();

        assert_eq!(
            fs::read(directory.user_mods("1.21.11").join("example-1.21.jar")).unwrap(),
            b"modern"
        );
        assert_eq!(
            fs::read(directory.user_mods("1.20.1").join("example-1.20.jar")).unwrap(),
            b"legacy"
        );
        assert_eq!(
            fs::read_dir(directory.user_mods("1.21.11"))
                .unwrap()
                .count(),
            1
        );
        assert!(!directory.user_mods("1.16.5").exists());
    }

    #[test]
    fn adding_a_mod_updates_every_installed_profile() {
        let (base, directory) = fixture();
        for version in ["1.21.11", "1.20.1"] {
            let path = directory.version_path(version);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("averion.json"), b"damaged").unwrap();
        }
        let modern = jar(base.path(), "example-1.21.jar", b"modern");
        let legacy = jar(base.path(), "example-1.20.jar", b"legacy");
        add(&directory, &modern, "example", "Example", &["1.21.11"]).unwrap();
        assert_eq!(
            fs::read_dir(directory.user_mods("1.21.11"))
                .unwrap()
                .count(),
            1
        );
        assert!(!directory.user_mods("1.20.1").exists());

        add(&directory, &legacy, "example", "Example", &["1.20.1"]).unwrap();
        assert_eq!(
            fs::read_dir(directory.user_mods("1.20.1")).unwrap().count(),
            1
        );
        assert_eq!(
            fs::read_dir(directory.user_mods("1.21.11"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn a_missing_stored_jar_is_reported_instead_of_skipped() {
        let (base, directory) = fixture();
        let source = jar(base.path(), "example.jar", b"jar");
        add(&directory, &source, "example", "Example", &["1.21.11"]).unwrap();
        fs::remove_file(stored(&directory, "example").join("example.jar")).unwrap();
        let error = sync(&directory, "1.21.11").unwrap_err();
        assert!(error.to_string().contains("Example"));
    }

    #[test]
    fn an_unchanged_profile_file_is_left_alone() {
        let (base, directory) = fixture();
        let source = jar(base.path(), "example.jar", b"jar");
        add(&directory, &source, "example", "Example", &["1.21.11"]).unwrap();
        sync(&directory, "1.21.11").unwrap();
        let destination = directory.user_mods("1.21.11").join("example.jar");
        let stamp = fs::metadata(&destination).unwrap().modified().unwrap();
        sync(&directory, "1.21.11").unwrap();
        assert_eq!(
            fs::metadata(&destination).unwrap().modified().unwrap(),
            stamp
        );
    }
}
