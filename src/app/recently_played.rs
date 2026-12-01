use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    path::PathBuf,
};

use crate::{catalog::VERSIONS, game_directory::GameDirectory};

const MAX_ENTRIES: usize = 20;
const MAX_ID_BYTES: usize = 32;

fn path(directory: &GameDirectory) -> PathBuf {
    directory.root().join("config/recently-played")
}

fn validate(ids: &[&'static str]) -> io::Result<()> {
    if ids.len() > MAX_ENTRIES
        || ids
            .iter()
            .any(|id| id.len() > MAX_ID_BYTES || !VERSIONS.iter().any(|version| version.id == *id))
        || ids.iter().collect::<HashSet<_>>().len() != ids.len()
    {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(())
}

pub(super) fn load(directory: &GameDirectory) -> io::Result<Vec<&'static str>> {
    let path = path(directory);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || crate::game_directory::is_link(&metadata) {
        return Err(ErrorKind::InvalidInput.into());
    }

    let max_bytes = MAX_ENTRIES * (MAX_ID_BYTES + 1);
    let mut bytes = Vec::new();
    File::open(&path)?
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(ErrorKind::InvalidData.into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| ErrorKind::InvalidData)?;
    let mut ids = Vec::new();
    for line in text.lines() {
        let id = VERSIONS
            .iter()
            .find(|version| version.id == line)
            .map(|version| version.id)
            .ok_or(ErrorKind::InvalidData)?;
        ids.push(id);
    }
    validate(&ids)?;
    Ok(ids)
}

pub(super) fn record(
    directory: &GameDirectory,
    history: &[&'static str],
    version: &'static str,
) -> io::Result<Vec<&'static str>> {
    validate(history)?;
    if !VERSIONS.iter().any(|entry| entry.id == version) {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut updated = prepend(history, version);
    let saved = load(directory)?;
    for id in saved.iter() {
        if !updated.contains(id) && updated.len() < MAX_ENTRIES {
            updated.push(id);
        }
    }
    save(directory, &updated)?;
    Ok(updated)
}

pub(super) fn prepend(history: &[&'static str], version: &'static str) -> Vec<&'static str> {
    let mut updated = Vec::with_capacity(MAX_ENTRIES);
    updated.push(version);
    for id in history {
        if *id != version && updated.len() < MAX_ENTRIES {
            updated.push(id);
        }
    }
    updated
}

fn save(directory: &GameDirectory, ids: &[&'static str]) -> io::Result<()> {
    validate(ids)?;
    directory.prepare_config()?;
    let path = path(directory);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if !metadata.is_file() || crate::game_directory::is_link(&metadata) => {
            return Err(ErrorKind::InvalidInput.into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    for id in ids {
        writeln!(temporary, "{id}")?;
    }
    temporary.as_file().sync_all()?;
    temporary.persist(&path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_unique_recent_versions_newest_first_and_restores_them() {
        let root = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(root.path());
        let history = record(&directory, &[], "1.21.11").unwrap();
        let history = record(&directory, &history, "26.3").unwrap();
        let history = record(&directory, &history, "1.21.11").unwrap();
        assert_eq!(history, ["1.21.11", "26.3"]);
        assert_eq!(load(&directory).unwrap(), history);
    }

    #[test]
    fn rejects_unknown_versions_and_non_regular_history_files() {
        let root = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(root.path());
        directory.prepare_config().unwrap();
        let path = path(&directory);
        fs::write(&path, "99.1\n").unwrap();
        assert_eq!(load(&directory).unwrap_err().kind(), ErrorKind::InvalidData);

        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(
            load(&directory).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }

    #[test]
    fn selected_release_is_omitted_from_the_prior_play_list() {
        let mut state = crate::app::state::State::default();
        state.recently_played = vec!["26.3", "26.2", "26.1.2", "1.21.11", "1.20.6"];
        assert_eq!(state.home_versions(), [1, 2, 5]);
    }
}
