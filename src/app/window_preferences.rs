use std::{
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    path::PathBuf,
};

use crate::game_directory::{GameDirectory, is_link};

fn path(directory: &GameDirectory) -> PathBuf {
    directory.root().join("config/start-maximized")
}

pub(crate) fn load(directory: &GameDirectory) -> bool {
    let mut value = String::new();
    let _ = File::open(path(directory)).and_then(|file| file.take(3).read_to_string(&mut value));
    value.trim() == "on"
}

pub(crate) fn save(directory: &GameDirectory, start_maximized: bool) -> io::Result<()> {
    directory.prepare_config()?;
    let path = path(directory);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !is_link(&metadata) => {}
        Ok(_) => return Err(ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = tempfile::NamedTempFile::new_in(directory.root().join("config"))?;
    file.write_all(if start_maximized { b"on" } else { b"off" })?;
    file.as_file().sync_all()?;
    file.persist(&path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_unreadable_files_open_a_normal_window() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        assert!(!load(&directory));
        fs::create_dir_all(directory.root().join("config")).unwrap();
        fs::write(path(&directory), "??").unwrap();
        assert!(!load(&directory));
    }

    #[test]
    fn the_saved_preference_round_trips() {
        let base = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        save(&directory, true).unwrap();
        assert!(load(&directory));
        save(&directory, false).unwrap();
        assert!(!load(&directory));
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_symlinked_preference_file() {
        let base = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let directory = GameDirectory::for_test(base.path());
        fs::create_dir_all(directory.root().join("config")).unwrap();
        let target = outside.path().join("target");
        fs::write(&target, "user file").unwrap();
        std::os::unix::fs::symlink(&target, path(&directory)).unwrap();
        assert!(save(&directory, true).is_err());
        assert_eq!(fs::read_to_string(target).unwrap(), "user file");
    }
}
