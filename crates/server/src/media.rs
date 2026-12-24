// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Photos, sounds and videos from devices, in one folder per device under `media.path`.
//!
//! The folders of a tenant are together in one of its own. Another tenant may add a device whose identifier was in
//! use before, and must not get the old files with it.

use std::fs::File;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, Result, bail};

pub struct MediaStore {
    root: PathBuf,
}

/// Whether a name is one plain part of a path, so that it cannot lead out of a folder.
fn is_plain(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(part)), None) if part == name)
        && !name.contains(['\\', '\0'])
}

impl MediaStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn path(&self, tenant: i64, unique_id: &str, name: &str) -> Result<PathBuf> {
        if !is_plain(unique_id) || !is_plain(name) {
            bail!("Invalid media path");
        }
        Ok(self.root.join(tenant.to_string()).join(unique_id).join(name))
    }

    /// Stores a file that a device sent and returns its name, which is the current time.
    pub fn write_received(&self, tenant: i64, unique_id: &str, data: &[u8], extension: &str) -> Result<String> {
        let name = format!("{}.{extension}", chrono::Local::now().format("%Y%m%d%H%M%S"));
        self.write(tenant, unique_id, &name, data)?;
        Ok(name)
    }

    /// Stores a file. Readers see the old content or the new one, never a part.
    pub fn write(&self, tenant: i64, unique_id: &str, name: &str, data: &[u8]) -> Result<()> {
        let path = self.path(tenant, unique_id, name)?;
        let folder = path.parent().context("Invalid media path")?;
        std::fs::create_dir_all(folder).with_context(|| format!("cannot create {}", folder.display()))?;
        let temporary = folder.join(format!(".{name}.part"));
        let result = (|| {
            let mut file = File::create(&temporary)?;
            file.write_all(data)?;
            file.sync_data()?;
            std::fs::rename(&temporary, &path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result.with_context(|| format!("cannot write {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_below_its_folder_only() {
        let folder = tempfile::tempdir().unwrap();
        let store = MediaStore::new(folder.path());
        let name = store.write_received(1, "123", b"data", "jpg").unwrap();
        assert!(name.len() == 18 && name.ends_with(".jpg"));
        assert_eq!(std::fs::read(store.path(1, "123", &name).unwrap()).unwrap(), b"data");
        assert!(!store.path(2, "123", &name).unwrap().exists());
        for (id, name) in
            [("..", "a"), ("a", ".."), ("a/b", "c"), ("", "c"), ("a", "/etc/passwd"), ("a\\b", "c"), (".", "c")]
        {
            assert!(store.write(1, id, name, b"").is_err(), "{id} {name}");
        }
    }
}
