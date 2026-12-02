use crate::windows_path::{InvalidWindowsPath, normalize_absolute};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PhysicalFileSource {
    absolute_path: String,
}

impl PhysicalFileSource {
    pub fn new(path: &str) -> Result<Self, InvalidWindowsPath> {
        Ok(Self {
            absolute_path: normalize_absolute(path)?,
        })
    }

    pub fn absolute_path(&self) -> &str {
        &self.absolute_path
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SourceItem {
    PhysicalFile(PhysicalFileSource),
}

impl SourceItem {
    pub fn identity_path(&self) -> &str {
        match self {
            Self::PhysicalFile(file) => file.absolute_path(),
        }
    }
}
