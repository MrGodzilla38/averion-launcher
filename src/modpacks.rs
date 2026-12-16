use crate::{
    game_directory::GameDirectory,
    mods::{valid_name, valid_version},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    io::{ErrorKind, Read, Write},
    path::Path,
};

const FILE_LIMIT: u64 = 1024 * 1024;
const MANIFEST_LIMIT: u64 = 1024 * 1024;
const MAX_MODPACKS: usize = 128;
const MANIFEST: &str = "modrinth.index.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    Fabric,
}

impl Loader {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modpack {
    pub(crate) name: String,
    pub(crate) minecraft: String,
    pub(crate) loader: Loader,
    pub(crate) imported: bool,
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    game: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

pub(crate) fn load(directory: &GameDirectory) -> io::Result<Vec<Modpack>> {
    let path = directory.modpack_file();
    let mut bytes = Vec::new();
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !crate::game_directory::is_link(&metadata) => {
            fs::File::open(&path)?
                .take(FILE_LIMIT + 1)
                .read_to_end(&mut bytes)?;
        }
        Ok(_) => return Err(ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    }
    let invalid = || {
        io::Error::new(
            ErrorKind::InvalidData,
            "The saved modpack list could not be read",
        )
    };
    if bytes.len() > FILE_LIMIT as usize {
        return Err(invalid());
    }
    let packs: Vec<Modpack> = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if !validate(&packs) {
        return Err(invalid());
    }
    Ok(packs)
}

pub(crate) fn create(
    directory: &GameDirectory,
    name: &str,
    minecraft: &str,
) -> io::Result<Vec<Modpack>> {
    if !valid_name(name) {
        return Err(reject("Enter a modpack name of 1 to 64 characters"));
    }
    if !valid_version(minecraft) {
        return Err(reject("Choose a Minecraft version for the modpack"));
    }
    let mut packs = load(directory)?;
    insert(
        &mut packs,
        Modpack {
            name: name.trim().to_owned(),
            minecraft: minecraft.to_owned(),
            loader: Loader::Fabric,
            imported: false,
        },
    )?;
    write(directory, &packs)?;
    Ok(packs)
}

pub(crate) fn import(directory: &GameDirectory, path: &Path) -> io::Result<Vec<Modpack>> {
    let (name, minecraft) = manifest(path)?;
    let mut packs = load(directory)?;
    insert(
        &mut packs,
        Modpack {
            name,
            minecraft,
            loader: Loader::Fabric,
            imported: true,
        },
    )?;
    write(directory, &packs)?;
    Ok(packs)
}

fn insert(packs: &mut Vec<Modpack>, pack: Modpack) -> io::Result<()> {
    if packs.len() >= MAX_MODPACKS {
        return Err(reject("The modpack list is full"));
    }
    if packs
        .iter()
        .any(|other| other.name.eq_ignore_ascii_case(&pack.name))
    {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "A modpack with that name already exists",
        ));
    }
    packs.push(pack);
    Ok(())
}

fn validate(packs: &[Modpack]) -> bool {
    packs.len() <= MAX_MODPACKS
        && packs.iter().enumerate().all(|(index, pack)| {
            valid_name(&pack.name)
                && valid_version(&pack.minecraft)
                && packs[..index]
                    .iter()
                    .all(|other| !other.name.eq_ignore_ascii_case(&pack.name))
        })
}

fn write(directory: &GameDirectory, packs: &[Modpack]) -> io::Result<()> {
    directory.prepare_config()?;
    let path = directory.modpack_file();
    let document = serde_json::to_vec(packs).map_err(|_| ErrorKind::InvalidData)?;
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

fn manifest(path: &Path) -> io::Result<(String, String)> {
    if path
        .extension()
        .and_then(|value| value.to_str())
        .is_none_or(|value| !value.eq_ignore_ascii_case("mrpack"))
    {
        return Err(reject("Choose a Modrinth .mrpack file"));
    }
    let file = fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut archive =
        zip::ZipArchive::new(file).map_err(|_| invalid("The file is not a Modrinth modpack"))?;
    let entry = archive
        .by_name(MANIFEST)
        .map_err(|_| invalid("The file is not a Modrinth modpack"))?;
    let mut bytes = Vec::new();
    entry
        .take(MANIFEST_LIMIT)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid("The modpack manifest could not be read"))?;
    let manifest: Manifest =
        serde_json::from_slice(&bytes).map_err(|_| invalid("The modpack manifest is invalid"))?;
    if manifest.format_version != 1 || manifest.game != "minecraft" {
        return Err(invalid("The modpack manifest is not supported"));
    }
    if manifest
        .dependencies
        .get("fabric-loader")
        .is_none_or(|value| value.is_empty())
    {
        return Err(reject("Only Fabric modpacks can be imported"));
    }
    let Some(minecraft) = manifest
        .dependencies
        .get("minecraft")
        .map(String::as_str)
        .filter(|value| valid_version(value))
    else {
        return Err(invalid("The modpack does not name a Minecraft version"));
    };
    let name = if valid_name(&manifest.name) {
        manifest.name.trim().to_owned()
    } else {
        path.file_stem()
            .and_then(|value| value.to_str())
            .filter(|value| valid_name(value))
            .map(|value| value.trim().to_owned())
            .ok_or_else(|| invalid("The modpack does not carry a usable name"))?
    };
    Ok((name, minecraft.to_owned()))
}

fn reject(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, path::PathBuf};
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

    fn fixture() -> (tempfile::TempDir, GameDirectory) {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        directory.prepare().unwrap();
        (base, directory)
    }

    fn pack(base: &Path, name: &str, manifest: &str) -> PathBuf {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(manifest.as_bytes()).unwrap();
        let path = base.join(name);
        fs::write(&path, zip.finish().unwrap().into_inner()).unwrap();
        path
    }

    #[test]
    fn a_created_modpack_survives_a_reload() {
        let (_base, directory) = fixture();
        let packs = create(&directory, "Vanilla Plus", "1.21.11").unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].name, "Vanilla Plus");
        assert_eq!(packs[0].minecraft, "1.21.11");
        assert_eq!(packs[0].loader, Loader::Fabric);
        assert!(!packs[0].imported);
        assert_eq!(load(&directory).unwrap(), packs);
        assert!(directory.modpack_file().exists());
    }

    #[test]
    fn names_are_required_unique_and_bounded() {
        let (_base, directory) = fixture();
        create(&directory, "  ", "1.21.11").unwrap_err();
        create(&directory, "Pack", "").unwrap_err();
        create(&directory, "Pack", "1.21.11").unwrap();
        let error = create(&directory, "pack", "1.20.1").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert_eq!(load(&directory).unwrap().len(), 1);
        let long = "x".repeat(65);
        create(&directory, &long, "1.21.11").unwrap_err();
    }

    #[test]
    fn an_imported_modpack_is_read_from_the_manifest_and_listed_alongside_custom_ones() {
        let (base, directory) = fixture();
        create(&directory, "Custom", "1.21.11").unwrap();
        let path = pack(
            base.path(),
            "downloaded.mrpack",
            r#"{"formatVersion":1,"game":"minecraft","versionId":"1.0.0","name":"Imported Pack","dependencies":{"minecraft":"1.20.1","fabric-loader":"0.16.9"}}"#,
        );
        let packs = import(&directory, &path).unwrap();
        assert_eq!(packs.len(), 2);
        assert_eq!(packs[1].name, "Imported Pack");
        assert_eq!(packs[1].minecraft, "1.20.1");
        assert!(packs[1].imported);
        assert_eq!(load(&directory).unwrap(), packs);
    }

    #[test]
    fn import_rejects_foreign_files_and_non_fabric_packs() {
        let (base, directory) = fixture();
        let text = base.path().join("notes.txt");
        fs::write(&text, "hello").unwrap();
        assert!(import(&directory, &text).is_err());
        assert!(import(&directory, &base.path().join("missing.mrpack")).is_err());

        let quasar = pack(
            base.path(),
            "quasar.mrpack",
            r#"{"formatVersion":1,"game":"minecraft","name":"Quasar","dependencies":{"minecraft":"1.21.11"}}"#,
        );
        let error = import(&directory, &quasar).unwrap_err();
        assert!(error.to_string().contains("Fabric"));

        let broken = pack(base.path(), "broken.mrpack", "not json");
        assert!(import(&directory, &broken).is_err());
        assert!(load(&directory).unwrap().is_empty());
    }

    #[test]
    fn modpacks_never_touch_the_global_mod_registry() {
        let (_base, directory) = fixture();
        create(&directory, "Isolated", "1.21.11").unwrap();
        assert!(!directory.mods_registry_file().exists());
        assert_eq!(
            crate::mods::load(&directory).unwrap(),
            crate::mods::Registry::default()
        );
    }

    #[test]
    fn damaged_documents_are_rejected() {
        let (_base, directory) = fixture();
        create(&directory, "Pack", "1.21.11").unwrap();
        fs::write(directory.modpack_file(), b"not json").unwrap();
        assert!(load(&directory).is_err());
        fs::write(
            directory.modpack_file(),
            b"[{\"name\":\"Pack\",\"minecraft\":\"../../etc\",\"loader\":\"fabric\",\"imported\":false}]",
        )
        .unwrap();
        assert!(load(&directory).is_err());
    }
}
