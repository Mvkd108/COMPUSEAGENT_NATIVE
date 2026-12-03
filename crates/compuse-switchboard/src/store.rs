use std::io::Write;
use std::path::{Path, PathBuf};

use crate::board::Switchboard;
use crate::event::{SessionState, Signal, valid_session};

pub struct Spool {
    directory: PathBuf,
}

impl Spool {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    fn path_for(&self, signal: &Signal) -> Option<PathBuf> {
        valid_session(&signal.session)
            .then(|| self.directory.join(format!("{}.json", signal.key())))
    }

    pub fn record(&self, signal: &Signal) -> std::io::Result<()> {
        let path = self.path_for(signal).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid session id")
        })?;
        if signal.state == SessionState::Ended {
            return match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(existing) = serde_json::from_str::<Signal>(&text)
            && existing.at_ms > signal.at_ms
        {
            return Ok(());
        }
        create_private_directory(&self.directory)?;
        let staging =
            self.directory
                .join(format!(".{}.{}.partial", signal.key(), std::process::id()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&staging)?;
        file.write_all(
            serde_json::to_string(signal)
                .map_err(std::io::Error::other)?
                .as_bytes(),
        )?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&staging, &path)
    }

    pub fn load(&self, board: &mut Switchboard) -> std::io::Result<usize> {
        let entries = match std::fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error),
        };
        let mut loaded = 0;
        for entry in entries {
            let path = entry?.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Ok(signal) = serde_json::from_str::<Signal>(&text) {
                board.apply(signal);
                loaded += 1;
            }
        }
        Ok(loaded)
    }

    pub fn prune(&self, cutoff_ms: u64) -> std::io::Result<usize> {
        let entries = match std::fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error),
        };
        let mut removed = 0;
        for entry in entries {
            let path = entry?.path();
            let stale = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<Signal>(&text).ok())
                .is_none_or(|signal| signal.at_ms < cutoff_ms);
            if stale && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

pub fn create_private_directory(directory: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(directory)
}
