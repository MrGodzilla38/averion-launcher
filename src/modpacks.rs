use crate::{
    api::{Https, modrinth},
    browse::hex,
    download::{self, Checksum, Download},
    game_directory::{GameDirectory, checked_subdirectory},
    mods::{valid_component, valid_name, valid_version},
};
use futures::FutureExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, ZipArchive};

const FILE_LIMIT: u64 = 1024 * 1024;
const MANIFEST_LIMIT: u64 = 1024 * 1024;
const MAX_MODPACKS: usize = 128;
const MAX_ENTRIES: usize = 4096;
const MAX_EXTRACTED_BYTES: u64 = 256 * 1024 * 1024;
const MANIFEST: &str = "modrinth.index.json";
const OVERRIDES: [&str; 2] = ["overrides/", "client-overrides/"];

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
struct Document {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    game: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    files: Vec<IndexFile>,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct IndexFile {
    path: String,
    #[serde(default)]
    hashes: Hashes,
    #[serde(default)]
    env: Option<Env>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default, rename = "fileSize")]
    file_size: u64,
    #[serde(default)]
    preserve: bool,
}

#[derive(Default, Deserialize)]
struct Hashes {
    #[serde(default)]
    sha1: Option<String>,
    #[serde(default)]
    sha512: Option<String>,
}

#[derive(Deserialize)]
struct Env {
    #[serde(default)]
    client: Option<String>,
}

struct Pack {
    name: String,
    minecraft: String,
    files: Vec<IndexFile>,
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
    if !valid_name(name) || !valid_component(name.trim()) {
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

pub(crate) async fn install(
    https: &Https,
    directory: &GameDirectory,
    archive: &Path,
) -> Result<Vec<Modpack>, String> {
    let pack = read_pack(archive).map_err(|error| error.to_string())?;
    let mut packs = load(directory).map_err(|error| error.to_string())?;
    if packs.len() >= MAX_MODPACKS {
        return Err("The modpack list is full".into());
    }
    if packs
        .iter()
        .any(|other| other.name.eq_ignore_ascii_case(&pack.name))
    {
        return Err("A modpack with that name already exists".into());
    }
    let destination = checked_subdirectory(
        directory.root(),
        &Path::new("modpacks").join(pack.name.trim()),
    )
    .map_err(|error| format!("Could not open the modpack folder ({error})."))?;
    let entries = plan(https, &pack, &destination)?;
    let (downloads, checks) = entries;
    if !downloads.is_empty() {
        let (_keep, cancel) = download::cancellation();
        download::run_verified(&downloads, None, &cancel, &|_: download::Progress| {
            futures::future::ready(()).boxed()
        })
        .await
        .map_err(|error| error.to_string())?;
        let mut buffer = vec![0; 64 * 1024];
        for (path, checksum, size, name) in &checks {
            let verified =
                download::verify_existing(path, Some(*size), Some(checksum), &cancel, &mut buffer)
                    .map_err(|failure| failure.to_string())?;
            if verified != Some(true) {
                return Err(format!("{name} failed checksum verification."));
            }
        }
    }
    apply_overrides(archive, &destination).map_err(|error| error.to_string())?;
    insert(
        &mut packs,
        Modpack {
            name: pack.name,
            minecraft: pack.minecraft,
            loader: Loader::Fabric,
            imported: true,
        },
    )
    .map_err(|error| error.to_string())?;
    write(directory, &packs).map_err(|error| error.to_string())?;
    Ok(packs)
}

type SecondaryCheck = (PathBuf, Checksum, u64, String);

fn plan(
    https: &Https,
    pack: &Pack,
    destination: &Path,
) -> Result<(Vec<Download>, Vec<SecondaryCheck>), String> {
    let mut downloads = Vec::new();
    let mut checks = Vec::new();
    let mut paths: Vec<String> = Vec::new();
    for file in &pack.files {
        if file.preserve || file.downloads.is_empty() {
            continue;
        }
        if file.env.as_ref().and_then(|env| env.client.as_deref()) == Some("unsupported") {
            continue;
        }
        if paths.contains(&file.path) {
            return Err(format!("The pack names {} twice.", file.path));
        }
        paths.push(file.path.clone());
        let relative = safe_relative(&file.path)
            .ok_or_else(|| format!("The pack names an unusable path ({}).", file.path))?;
        if file.file_size == 0 {
            return Err(format!("The pack names an empty file ({}).", file.path));
        }
        let primary = checksum(&file.hashes)?;
        let secondary = secondary(&file.hashes, &primary);
        let url = file
            .downloads
            .iter()
            .find_map(|value| modrinth::trusted_cdn_url(value))
            .ok_or_else(|| format!("{} is not hosted by the Modrinth CDN.", file.path))?;
        let target = destination.join(relative);
        if let Some(checksum) = secondary {
            checks.push((target.clone(), checksum, file.file_size, file.path.clone()));
        }
        downloads.push(Download {
            name: file.path.clone().into(),
            destination: target,
            expected_size: Some(file.file_size),
            checksum: Some(primary),
            existing: download::ExistingFile::ReplaceInvalid,
            open: Box::new({
                let https = https.clone();
                move || {
                    let https = https.clone();
                    let url = url.clone();
                    async move { https.download(url).await }.boxed()
                }
            }),
        });
    }
    Ok((downloads, checks))
}

fn checksum(hashes: &Hashes) -> Result<Checksum, String> {
    if let Some(hash) = hashes.sha512.as_deref().and_then(hex::<64>) {
        return Ok(Checksum::Sha512(hash));
    }
    if let Some(hash) = hashes.sha1.as_deref().and_then(hex::<20>) {
        return Ok(Checksum::Sha1(hash));
    }
    Err("The pack names a file without a usable checksum.".into())
}

fn secondary(hashes: &Hashes, primary: &Checksum) -> Option<Checksum> {
    match primary {
        Checksum::Sha512(_) => hashes
            .sha1
            .as_deref()
            .and_then(hex::<20>)
            .map(Checksum::Sha1),
        _ => hashes
            .sha512
            .as_deref()
            .and_then(hex::<64>)
            .map(Checksum::Sha512),
    }
}

fn read_pack(path: &Path) -> io::Result<Pack> {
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
        ZipArchive::new(file).map_err(|_| invalid("The file is not a Modrinth modpack"))?;
    let entry = archive
        .by_name(MANIFEST)
        .map_err(|_| invalid("The file is not a Modrinth modpack"))?;
    let mut bytes = Vec::new();
    entry
        .take(MANIFEST_LIMIT)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid("The modpack manifest could not be read"))?;
    let document: Document =
        serde_json::from_slice(&bytes).map_err(|_| invalid("The modpack manifest is invalid"))?;
    if document.format_version != 1 || document.game != "minecraft" {
        return Err(invalid("The modpack manifest is not supported"));
    }
    if document
        .dependencies
        .get("fabric-loader")
        .is_none_or(|value| !valid_version(value))
    {
        return Err(reject("Only Fabric modpacks can be imported"));
    }
    let Some(minecraft) = document
        .dependencies
        .get("minecraft")
        .map(String::as_str)
        .filter(|value| valid_version(value))
    else {
        return Err(invalid("The modpack does not name a Minecraft version"));
    };
    let name = if valid_name(&document.name) && valid_component(document.name.trim()) {
        document.name.trim().to_owned()
    } else {
        path.file_stem()
            .and_then(|value| value.to_str())
            .filter(|value| valid_name(value) && valid_component(value))
            .map(|value| value.trim().to_owned())
            .ok_or_else(|| invalid("The modpack does not carry a usable name"))?
    };
    Ok(Pack {
        name,
        minecraft: minecraft.to_owned(),
        files: document.files,
    })
}

fn apply_overrides(archive: &Path, destination: &Path) -> io::Result<()> {
    let file = fs::File::open(archive)?;
    if !file.metadata()?.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut zip =
        ZipArchive::new(file).map_err(|_| invalid("The file is not a Modrinth modpack"))?;
    if zip.len() > MAX_ENTRIES
        || zip
            .has_overlapping_files()
            .map_err(|_| invalid("The modpack archive is unsafe"))?
    {
        return Err(invalid("The modpack archive is unsafe"));
    }
    let mut buffer = vec![0; 64 * 1024];
    for prefix in OVERRIDES {
        let mut seen: Vec<String> = Vec::new();
        let mut total = 0_u64;
        for index in 0..zip.len() {
            let mut entry = zip
                .by_index(index)
                .map_err(|_| invalid("The modpack archive is unreadable"))?;
            let name = std::str::from_utf8(entry.name_raw())
                .map_err(|_| invalid("The modpack archive is unreadable"))?
                .to_owned();
            let stripped = name.strip_suffix('/').unwrap_or(&name);
            let Some(relative) = stripped.strip_prefix(prefix) else {
                continue;
            };
            if entry.is_dir() || relative.is_empty() {
                continue;
            }
            let path = safe_relative(relative)
                .ok_or_else(|| invalid("The modpack contains an unsafe path"))?;
            let unix_type = entry.unix_mode().unwrap_or_default() & 0o170000;
            if unix_type == 0o040000 {
                continue;
            }
            let proper_type = matches!(unix_type, 0 | 0o100000);
            if entry.is_symlink()
                || !proper_type
                || entry.encrypted()
                || !matches!(
                    entry.compression(),
                    CompressionMethod::Stored | CompressionMethod::Deflated
                )
            {
                return Err(invalid("The modpack contains an unsafe entry"));
            }
            let key = relative.to_ascii_lowercase();
            if seen.contains(&key) {
                return Err(invalid("The modpack contains a duplicate path"));
            }
            seen.push(key);
            total = total
                .checked_add(entry.size())
                .filter(|&bytes| bytes <= MAX_EXTRACTED_BYTES)
                .ok_or_else(|| invalid("The modpack overrides are too large"))?;
            let parent = path.parent().unwrap_or(Path::new(""));
            let folder = checked_subdirectory(destination, parent)?;
            let target = folder.join(path.file_name().ok_or(ErrorKind::InvalidInput)?);
            let expected = entry.size();
            let mut stage = tempfile::Builder::new()
                .prefix(".averion-")
                .suffix(".part")
                .tempfile_in(&folder)?;
            let mut written = 0_u64;
            loop {
                let count = entry.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                written += count as u64;
                if written > expected {
                    return Err(invalid("The modpack overrides are damaged"));
                }
                stage.write_all(&buffer[..count])?;
            }
            if written != expected {
                return Err(invalid("The modpack overrides are damaged"));
            }
            stage.as_file().sync_all()?;
            stage.persist(&target).map_err(|error| error.error)?;
        }
        if total > MAX_EXTRACTED_BYTES {
            return Err(invalid("The modpack overrides are too large"));
        }
    }
    Ok(())
}

fn safe_relative(value: &str) -> Option<PathBuf> {
    if value.is_empty() || value.len() > 1024 || value.starts_with('/') || value.contains('\\') {
        return None;
    }
    let mut path = PathBuf::new();
    for part in value.split('/') {
        if part.is_empty()
            || part.len() > 255
            || part == "."
            || part == ".."
            || part.ends_with('.')
            || part.ends_with(' ')
            || part.bytes().any(|byte| {
                byte < 0x20
                    || byte == 0x7f
                    || matches!(byte, b'*' | b'?' | b'<' | b'>' | b'|' | b'"' | b':' | 0)
            })
        {
            return None;
        }
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix)
                    .is_some_and(|digit| digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit())
            })
        {
            return None;
        }
        path.push(part);
    }
    Some(path)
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
                && valid_component(&pack.name)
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

fn reject(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use std::io::Cursor;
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

    const FABRIC_MANIFEST: &str = r#"{"formatVersion":1,"game":"minecraft","versionId":"1.0.0","name":"Imported Pack","dependencies":{"minecraft":"1.20.1","fabric-loader":"0.16.9"}}"#;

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
        let path = pack(base.path(), "downloaded.mrpack", FABRIC_MANIFEST);
        let packs = block_on(install(&Https::default(), &directory, &path)).unwrap();
        assert_eq!(packs.len(), 2);
        assert_eq!(packs[1].name, "Imported Pack");
        assert_eq!(packs[1].minecraft, "1.20.1");
        assert!(packs[1].imported);
        assert_eq!(load(&directory).unwrap(), packs);
        assert!(directory.root().join("modpacks/Imported Pack").is_dir());
    }

    #[test]
    fn import_rejects_foreign_files_and_non_fabric_packs() {
        let (base, directory) = fixture();
        let text = base.path().join("notes.txt");
        fs::write(&text, "hello").unwrap();
        assert!(block_on(install(&Https::default(), &directory, &text)).is_err());
        assert!(
            block_on(install(
                &Https::default(),
                &directory,
                &base.path().join("missing.mrpack")
            ))
            .is_err()
        );

        let quasar = pack(
            base.path(),
            "quasar.mrpack",
            r#"{"formatVersion":1,"game":"minecraft","name":"Quasar","dependencies":{"minecraft":"1.21.11"}}"#,
        );
        let error = block_on(install(&Https::default(), &directory, &quasar)).unwrap_err();
        assert!(error.contains("Fabric"));

        let broken = pack(base.path(), "broken.mrpack", "not json");
        assert!(block_on(install(&Https::default(), &directory, &broken)).is_err());
        assert!(load(&directory).unwrap().is_empty());
        assert!(!directory.root().join("modpacks").join("Quasar").exists());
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

    #[test]
    fn overrides_are_extracted_into_the_pack_folder() {
        let (base, directory) = fixture();
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(FABRIC_MANIFEST.as_bytes()).unwrap();
        zip.start_file("overrides/config/options.txt", options)
            .unwrap();
        zip.write_all(b"gamma:4").unwrap();
        zip.start_file("client-overrides/resourcepacks/pack.txt", options)
            .unwrap();
        zip.write_all(b"pack").unwrap();
        let path = base.path().join("overrides.mrpack");
        fs::write(&path, zip.finish().unwrap().into_inner()).unwrap();

        let packs = block_on(install(&Https::default(), &directory, &path)).unwrap();
        let root = directory.root().join("modpacks").join(&packs[0].name);
        assert_eq!(
            fs::read_to_string(root.join("config/options.txt")).unwrap(),
            "gamma:4"
        );
        assert_eq!(
            fs::read_to_string(root.join("resourcepacks/pack.txt")).unwrap(),
            "pack"
        );
        assert!(!root.join(MANIFEST).exists());
    }

    #[test]
    fn pack_paths_cannot_escape_the_pack_folder() {
        assert!(safe_relative("config/options.txt").is_some());
        assert!(safe_relative("resourcepacks/Pack.zip").is_some());
        assert!(safe_relative("../evil.txt").is_none());
        assert!(safe_relative("config/../../evil.txt").is_none());
        assert!(safe_relative("/etc/passwd").is_none());
        assert!(safe_relative("a\\b.txt").is_none());
        assert!(safe_relative("").is_none());
        assert!(safe_relative("CON.txt").is_none());
        assert!(safe_relative("dir/..").is_none());
    }
}
