use std::path::{Path, PathBuf};

use compuse_companion::{Artifact, Brief};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedArtifact {
    pub source: String,
    pub local_path: PathBuf,
    pub byte_len: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrepareResult {
    Ready(Vec<PreparedArtifact>),
    Failed(String),
}

pub trait Preparer {
    fn prepare(&mut self, brief: &Brief, workspace: &Path) -> PrepareResult;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LocalFilePreparer;

impl Preparer for LocalFilePreparer {
    fn prepare(&mut self, brief: &Brief, workspace: &Path) -> PrepareResult {
        let mut prepared = Vec::new();
        for artifact in &brief.artifacts {
            let Artifact::File(source) = artifact else {
                continue;
            };
            let src = Path::new(source);
            let metadata = match std::fs::metadata(src) {
                Ok(meta) if meta.is_file() => meta,
                Ok(_) => return PrepareResult::Failed(format!("{source} is not a regular file")),
                Err(error) => {
                    return PrepareResult::Failed(format!("cannot read {source}: {error}"));
                }
            };
            let Some(name) = src.file_name() else {
                return PrepareResult::Failed(format!("{source} has no file name"));
            };
            let dest = workspace.join(name);
            if dest.exists() {
                return PrepareResult::Failed(format!(
                    "destination {} already exists",
                    dest.display()
                ));
            }
            if let Err(error) = std::fs::copy(src, &dest) {
                return PrepareResult::Failed(format!("could not stage {source}: {error}"));
            }
            let observed = match std::fs::metadata(&dest) {
                Ok(meta) if meta.is_file() && meta.len() == metadata.len() => meta.len(),
                _ => {
                    return PrepareResult::Failed(format!(
                        "staged file {} failed size verification",
                        dest.display()
                    ));
                }
            };
            prepared.push(PreparedArtifact {
                source: source.clone(),
                local_path: dest,
                byte_len: observed,
            });
        }
        PrepareResult::Ready(prepared)
    }
}
