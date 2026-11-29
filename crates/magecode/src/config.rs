//! Where MageCode's own files live.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::Context;

/// `~/.config/magecode/keymap.toml` on Linux. It doesn't have to exist.
pub fn keymap_file() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("magecode").join("keymap.toml"))
}

/// Writes `template` to `path` unless something is there already.
pub fn create_if_missing(path: &Path, template: &str) -> anyhow::Result<()> {
    let context = || format!("cannot create {}", path.display());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(context)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file.write_all(template.as_bytes()).with_context(context),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error).with_context(context),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_the_file_with_its_folders_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/keymap.toml");
        create_if_missing(&path, "first").unwrap();
        create_if_missing(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    }
}
