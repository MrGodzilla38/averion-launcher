use crate::game_directory::is_link;
use std::{
    fs,
    future::Future,
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

pub(crate) const CACHE_TAG: &[u8] = b"Averion cache v1\n";

pub(crate) struct Entry<'a> {
    pub path: &'a Path,
    pub max_age: Option<Duration>,
    pub limit: usize,
    pub force_refresh: bool,
    pub replace_prefixes: &'a [&'a str],
}

pub(crate) async fn load<T, E>(
    entry: Entry<'_>,
    validate: impl Fn(&[u8]) -> Result<T, E>,
    fetch: impl Future<Output = Result<Vec<u8>, E>>,
    too_large: impl FnOnce() -> E,
    io_map: impl FnOnce(io::Error) -> E,
) -> Result<T, E> {
    if !entry.force_refresh
        && let Some(bytes) = read(entry.path, entry.max_age, entry.limit).map_err(io_map)?
        && let Ok(value) = validate(&bytes)
    {
        return Ok(value);
    }

    let bytes = fetch.await?;
    if bytes.len() > entry.limit {
        return Err(too_large());
    }
    let value = validate(&bytes)?;
    let _ = write_replacing(entry.path, &bytes, entry.replace_prefixes);
    Ok(value)
}

pub(crate) fn open_owned(path: &Path) -> io::Result<Option<(fs::File, fs::Metadata)>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(file) if file.is_file() && !is_link(&file) => file,
        Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut file = fs::File::open(path)?;
    let mut tag = [0; CACHE_TAG.len()];
    match file.read_exact(&mut tag) {
        Ok(()) if tag == CACHE_TAG => Ok(Some((file, metadata))),
        Ok(()) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
            Err(io::ErrorKind::AlreadyExists.into())
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn read(
    path: &Path,
    max_age: Option<Duration>,
    limit: usize,
) -> io::Result<Option<Vec<u8>>> {
    let Some((file, info)) = open_owned(path)? else {
        return Ok(None);
    };
    if info.len() > (limit + CACHE_TAG.len()) as u64
        || max_age.is_some_and(|limit| {
            !info
                .modified()
                .is_ok_and(|time| time.elapsed().is_ok_and(|age| age < limit))
        })
    {
        return Ok(None);
    }

    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() <= limit).then_some(bytes))
}

pub(crate) fn write_replacing(
    path: &Path,
    bytes: &[u8],
    replace_prefixes: &[&str],
) -> io::Result<()> {
    let owned_existing = open_owned(path)?.is_some();
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    if !replace_prefixes.is_empty() {
        remove_prefixed(parent, replace_prefixes)?;
    }
    if owned_existing && path.exists() {
        fs::remove_file(path)?;
    }
    let mut stage = tempfile::Builder::new()
        .prefix(".averion-")
        .suffix(".part")
        .tempfile_in(parent)?;
    stage.write_all(CACHE_TAG)?;
    stage.write_all(bytes)?;
    stage.as_file().sync_all()?;
    stage.persist_noclobber(path).map_err(|error| error.error)?;
    Ok(())
}

pub(crate) fn remove_prefixed(dir: &Path, prefixes: &[&str]) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let candidate = entry.path();
        let Some(name) = candidate.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !prefixes.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        if open_owned(&candidate).is_ok_and(|opened| opened.is_some()) {
            let _ = fs::remove_file(&candidate);
        }
    }
    Ok(())
}

pub(crate) fn read_image(
    path: &Path,
    max_age: Option<Duration>,
    limit: usize,
) -> io::Result<Option<Vec<u8>>> {
    let info = match fs::symlink_metadata(path) {
        Ok(file) if file.is_file() && !is_link(&file) => file,
        Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if info.len() > limit as u64
        || max_age.is_some_and(|limit| {
            !info
                .modified()
                .is_ok_and(|time| time.elapsed().is_ok_and(|age| age < limit))
        })
    {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() <= limit).then_some(bytes))
}

pub(crate) fn write_image_replacing(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    match fs::symlink_metadata(path) {
        Ok(file) if file.is_file() && !is_link(&file) => {
            fs::remove_file(path)?;
        }
        Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut stage = tempfile::Builder::new()
        .prefix(".averion-")
        .suffix(".part")
        .tempfile_in(parent)?;
    stage.write_all(bytes)?;
    stage.as_file().sync_all()?;
    stage.persist_noclobber(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_replacing_deletes_old_prefixed_entries_and_writes_new_cache() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("fabric-profile-1.20-0.15.0.cache");
        let new = dir.path().join("fabric-profile-1.20-0.16.0.cache");
        let unrelated = dir.path().join("other.cache");

        write_replacing(&old, b"old-data", &[]).unwrap();
        write_replacing(&unrelated, b"keep-me", &[]).unwrap();
        assert!(old.exists());

        write_replacing(&new, b"new-data", &["fabric-profile-1.20-"]).unwrap();
        assert!(!old.exists());
        assert!(new.exists());
        assert!(unrelated.exists());
        assert_eq!(read(&new, None, 1024).unwrap().unwrap(), b"new-data");
    }

    #[test]
    fn image_cache_replaces_existing_png_and_rejects_oversized_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("player.png");
        write_image_replacing(&path, b"png-v1").unwrap();
        assert_eq!(read_image(&path, None, 16).unwrap().unwrap(), b"png-v1");
        write_image_replacing(&path, b"png-v2-longer").unwrap();
        assert_eq!(
            read_image(&path, None, 32).unwrap().unwrap(),
            b"png-v2-longer"
        );
        assert!(read_image(&path, None, 4).unwrap().is_none());
    }
}
