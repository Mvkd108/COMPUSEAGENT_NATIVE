use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::element::Role;
use crate::observation::Snapshot;
use crate::policy::Risk;
use crate::trace::ActionOutcome;

const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const RECEIPT_DOMAIN: &[u8] = b"compuse-receipt-v1\n";
const TARGET_DOMAIN: &[u8] = b"compuse-target-v1\n";
const SNAPSHOT_DOMAIN: &[u8] = b"compuse-snapshot-v1\n";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub sequence: u64,
    pub previous: String,
    pub application: String,
    pub action: String,
    pub risk: String,
    pub target: Option<String>,
    pub confirmed: bool,
    pub outcome: String,
    pub before: String,
    pub after: Option<String>,
    pub digest: String,
}

#[derive(Serialize)]
struct Body<'a> {
    sequence: u64,
    previous: &'a str,
    application: &'a str,
    action: &'a str,
    risk: &'a str,
    target: Option<&'a str>,
    confirmed: bool,
    outcome: &'a str,
    before: &'a str,
    after: Option<&'a str>,
}

impl Receipt {
    fn body(&self) -> Body<'_> {
        Body {
            sequence: self.sequence,
            previous: &self.previous,
            application: &self.application,
            action: &self.action,
            risk: &self.risk,
            target: self.target.as_deref(),
            confirmed: self.confirmed,
            outcome: &self.outcome,
            before: &self.before,
            after: self.after.as_deref(),
        }
    }

    fn computed_digest(&self) -> String {
        let body = serde_json::to_vec(&self.body()).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(RECEIPT_DOMAIN);
        hasher.update(&body);
        hex(&hasher.finalize())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackRecord {
    pub approved: u32,
    pub verified: u32,
    pub declined: u32,
    pub failed: u32,
}

pub struct ActionRecord<'a> {
    pub application: &'a str,
    pub action: &'a str,
    pub risk: Risk,
    pub target: Option<(Role, &'a str)>,
    pub confirmed: bool,
    pub outcome: ActionOutcome,
    pub before: &'a str,
    pub after: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainError {
    Sequence(u64),
    Link(u64),
    Digest(u64),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptLog {
    receipts: Vec<Receipt>,
}

impl ReceiptLog {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let log: Self = match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(std::io::Error::other)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error),
        };
        log.verify()
            .map_err(|error| std::io::Error::other(format!("receipt chain broken: {error:?}")))?;
        Ok(log)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let staging = path.with_extension("partial");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&staging)?;
        std::io::Write::write_all(&mut file, format!("{text}\n").as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&staging, path)
    }

    pub fn receipts(&self) -> &[Receipt] {
        &self.receipts
    }

    pub fn head(&self) -> &str {
        self.receipts
            .last()
            .map_or(GENESIS, |receipt| receipt.digest.as_str())
    }

    pub fn append(&mut self, record: &ActionRecord<'_>) -> &Receipt {
        let mut receipt = Receipt {
            sequence: self.receipts.len() as u64,
            previous: self.head().to_owned(),
            application: record.application.to_lowercase(),
            action: record.action.to_owned(),
            risk: record.risk.as_str().to_owned(),
            target: record
                .target
                .map(|(role, name)| target_digest(record.application, record.action, role, name)),
            confirmed: record.confirmed,
            outcome: outcome_token(record.outcome).to_owned(),
            before: record.before.to_owned(),
            after: record.after.map(str::to_owned),
            digest: String::new(),
        };
        receipt.digest = receipt.computed_digest();
        self.receipts.push(receipt);
        &self.receipts[self.receipts.len() - 1]
    }

    pub fn verify(&self) -> Result<(), ChainError> {
        let mut previous = GENESIS;
        for (index, receipt) in self.receipts.iter().enumerate() {
            let expected = index as u64;
            if receipt.sequence != expected {
                return Err(ChainError::Sequence(expected));
            }
            if receipt.previous != previous {
                return Err(ChainError::Link(expected));
            }
            if receipt.digest != receipt.computed_digest() {
                return Err(ChainError::Digest(expected));
            }
            previous = &receipt.digest;
        }
        Ok(())
    }

    pub fn track_record(
        &self,
        application: &str,
        action: &str,
        target: Option<(Role, &str)>,
    ) -> TrackRecord {
        let application = application.to_lowercase();
        let target = target.map(|(role, name)| target_digest(&application, action, role, name));
        let mut record = TrackRecord::default();
        for receipt in self.receipts.iter().filter(|receipt| {
            receipt.application == application
                && receipt.action == action
                && receipt.target == target
        }) {
            match receipt.outcome.as_str() {
                "declined" => record.declined += 1,
                "failed" | "stale" => record.failed += 1,
                outcome => {
                    if receipt.confirmed {
                        record.approved += 1;
                    }
                    if outcome == "verified" {
                        record.verified += 1;
                    }
                }
            }
        }
        record
    }
}

pub fn outcome_token(outcome: ActionOutcome) -> &'static str {
    match outcome {
        ActionOutcome::Verified => "verified",
        ActionOutcome::Unverified => "unverified",
        ActionOutcome::Stale => "stale",
        ActionOutcome::Declined => "declined",
        ActionOutcome::Failed => "failed",
    }
}

fn target_digest(application: &str, action: &str, role: Role, name: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(TARGET_DOMAIN);
    for part in [
        application.to_lowercase().as_str(),
        action,
        role.as_str(),
        name.trim(),
    ] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hex(&hasher.finalize())
}

pub fn snapshot_digest(snapshot: &Snapshot) -> String {
    let mut hasher = Sha256::new();
    hasher.update(SNAPSHOT_DOMAIN);
    let mut field = |bytes: &[u8]| {
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    field(snapshot.application().as_bytes());
    for element in snapshot.elements() {
        let raw = &element.raw;
        field(raw.handle.as_bytes());
        field(raw.role.as_str().as_bytes());
        if raw.is_password {
            field(b"password");
            continue;
        }
        field(raw.name.as_bytes());
        field(raw.value.as_deref().unwrap_or("").as_bytes());
        let states = [
            Some(raw.states.enabled),
            raw.states.checked,
            raw.states.selected,
            raw.states.expanded,
        ];
        let encoded: Vec<u8> = states
            .iter()
            .map(|state| match state {
                None => 0,
                Some(false) => 1,
                Some(true) => 2,
            })
            .collect();
        field(&encoded);
    }
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}
