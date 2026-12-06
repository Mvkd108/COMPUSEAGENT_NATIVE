use std::path::{Path, PathBuf};

use compuse_agent::site_of;
use compuse_companion::{Artifact, Brief};

pub trait Fetcher {
    fn fetch(&mut self, url: &str, folder: &Path) -> Result<PathBuf, String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrepareError {
    Folder(String),
    Fetch { site: String, reason: String },
    OutsideFolder { site: String },
}

impl std::fmt::Display for PrepareError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Folder(reason) => write!(formatter, "job folder problem: {reason}"),
            Self::Fetch { site, reason } => {
                write!(formatter, "could not fetch from {site}: {reason}")
            }
            Self::OutsideFolder { site } => {
                write!(
                    formatter,
                    "the file from {site} did not land in the job folder"
                )
            }
        }
    }
}

impl std::error::Error for PrepareError {}

pub fn links_to_fetch(brief: &Brief) -> Vec<(String, String)> {
    brief
        .artifacts
        .iter()
        .filter_map(|artifact| match artifact {
            Artifact::Link(url) => site_of(url).map(|site| (url.clone(), site)),
            Artifact::File(_) => None,
        })
        .collect()
}

pub fn prepare(
    brief: &Brief,
    folder: &Path,
    fetcher: &mut dyn Fetcher,
) -> Result<Brief, PrepareError> {
    let root = folder
        .canonicalize()
        .map_err(|error| PrepareError::Folder(error.to_string()))?;
    let mut prepared = brief.clone();
    for artifact in &mut prepared.artifacts {
        let Artifact::Link(url) = artifact else {
            continue;
        };
        let Some(site) = site_of(url) else {
            continue;
        };
        let file = fetcher
            .fetch(url, &root)
            .map_err(|reason| PrepareError::Fetch {
                site: site.clone(),
                reason,
            })?;
        let inside = file
            .canonicalize()
            .ok()
            .filter(|file| file.parent() == Some(root.as_path()));
        let name = inside
            .as_ref()
            .and_then(|file| file.file_name())
            .and_then(|name| name.to_str())
            .ok_or_else(|| PrepareError::OutsideFolder { site: site.clone() })?;
        *artifact = Artifact::File(name.to_owned());
    }
    Ok(prepared)
}
