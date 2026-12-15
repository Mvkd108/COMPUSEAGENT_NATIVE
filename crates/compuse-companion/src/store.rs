use std::io;
use std::path::{Path, PathBuf};

use crate::world::{Item, World};

#[derive(Clone, Debug)]
pub struct WorldStore {
    path: PathBuf,
}

impl WorldStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> io::Result<World> {
        self.load_with(|bytes| Ok(bytes.to_vec()))
    }

    pub fn load_with(
        &self,
        decode: impl FnOnce(&[u8]) -> io::Result<Vec<u8>>,
    ) -> io::Result<World> {
        match std::fs::read(&self.path) {
            Ok(raw) => {
                let plain = decode(&raw)?;
                serde_json::from_slice(&plain)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(World::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, world: &World) -> io::Result<()> {
        self.save_with(world, |bytes| Ok(bytes.to_vec()))
    }

    pub fn save_with(
        &self,
        world: &World,
        encode: impl FnOnce(&[u8]) -> io::Result<Vec<u8>>,
    ) -> io::Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            compuse_switchboard::create_private_directory(parent)?;
        }
        let redacted = world.redacted_clone();
        let plain = serde_json::to_vec_pretty(&redacted)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let bytes = encode(&plain)?;
        let temp = self.path.with_extension("json.tmp");
        write_private_file(&temp, &bytes)?;
        std::fs::rename(&temp, &self.path)
    }
}

pub fn search_items<'a>(world: &'a World, query: &str, limit: usize) -> Vec<&'a Item> {
    if limit == 0 {
        return Vec::new();
    }
    let tokens: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| part.len() >= 2)
        .map(str::to_lowercase)
        .collect();
    let trimmed = query.trim().to_lowercase();
    let mut scored: Vec<(usize, u64, &Item)> = world
        .items()
        .filter_map(|item| {
            if trimmed.is_empty() {
                return Some((1, item.created_ms, item));
            }
            let haystack = format!(
                "{} {} {} {} {}",
                item.summary,
                item.counterpart.as_deref().unwrap_or(""),
                item.app,
                item.container,
                item.evidence.join(" ")
            )
            .to_lowercase();
            let mut score = 0usize;
            if haystack.contains(&trimmed) {
                score += 5;
            }
            for token in &tokens {
                if haystack.contains(token.as_str()) {
                    score += 1;
                }
            }
            (score > 0).then_some((score, item.created_ms, item))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, item)| item)
        .collect()
}

fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)
    }
}
