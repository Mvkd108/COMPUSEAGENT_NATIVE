use std::collections::HashSet;
use std::fmt;

use compuse_contracts::text::ordinal_ignore_case_key;
use compuse_contracts::{CorrelationId, UtcInstant};

use crate::limits::{MAX_SOURCE_COUNT, MIN_SOURCE_COUNT};
use crate::{SourceItem, TargetSelector};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferEffect {
    Copy,
    Move,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropFilesRequest {
    correlation_id: CorrelationId,
    sources: Vec<SourceItem>,
    effect: TransferEffect,
    target: TargetSelector,
    deadline: Option<UtcInstant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropFilesRequestError {
    SourceCount,
    DuplicateSource { index: usize },
}

impl DropFilesRequest {
    pub fn new(
        correlation_id: CorrelationId,
        sources: Vec<SourceItem>,
        effect: TransferEffect,
        target: TargetSelector,
        deadline: Option<UtcInstant>,
    ) -> Result<Self, DropFilesRequestError> {
        if !(MIN_SOURCE_COUNT..=MAX_SOURCE_COUNT).contains(&sources.len()) {
            return Err(DropFilesRequestError::SourceCount);
        }
        let mut seen = HashSet::with_capacity(sources.len());
        for (index, source) in sources.iter().enumerate() {
            if !seen.insert(ordinal_ignore_case_key(source.identity_path())) {
                return Err(DropFilesRequestError::DuplicateSource { index });
            }
        }
        Ok(Self {
            correlation_id,
            sources,
            effect,
            target,
            deadline,
        })
    }

    pub fn correlation_id(&self) -> CorrelationId {
        self.correlation_id
    }

    pub fn sources(&self) -> &[SourceItem] {
        &self.sources
    }

    pub fn effect(&self) -> TransferEffect {
        self.effect
    }

    pub fn target(&self) -> &TargetSelector {
        &self.target
    }

    pub fn deadline(&self) -> Option<UtcInstant> {
        self.deadline
    }
}

impl fmt::Display for DropFilesRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceCount => {
                formatter.write_str("a drop_files request requires 1 to 1024 source items")
            }
            Self::DuplicateSource { index } => {
                write!(
                    formatter,
                    "source {index} duplicates an earlier physical-file path"
                )
            }
        }
    }
}

impl std::error::Error for DropFilesRequestError {}
