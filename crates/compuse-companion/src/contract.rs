use serde::{Deserialize, Serialize};

use crate::world::Artifact;

pub const CONTRACT_PREFIX: &str = "compuse-contract: ";
pub const MAX_CONTRACT_BYTES: usize = 2048;
const MAX_ACCEPTANCE: usize = 8;
const MAX_FIELD_CHARS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Request,
    Counter,
    Declinecounter,
    Reply,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING-KEBAB-CASE")]
pub enum PartStat {
    Accepted,
    Declined,
    Completed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Acceptance {
    FileExtension(String),
    NameContains(String),
    LinkHost(String),
}

impl Acceptance {
    pub fn met_by(&self, artifact: &Artifact) -> bool {
        match (self, artifact) {
            (Self::FileExtension(wanted), Artifact::File(name)) => {
                name.rsplit_once('.').is_some_and(|(_, extension)| {
                    extension.eq_ignore_ascii_case(wanted.trim_start_matches('.'))
                })
            }
            (Self::NameContains(part), Artifact::File(name) | Artifact::Link(name)) => {
                name.to_lowercase().contains(&part.to_lowercase())
            }
            (Self::LinkHost(host), Artifact::Link(link)) => {
                link_host(link).is_some_and(|found| found.eq_ignore_ascii_case(host))
            }
            _ => false,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::FileExtension(extension) => {
                format!("a .{} file", extension.trim_start_matches('.'))
            }
            Self::NameContains(part) => format!("a name containing {part:?}"),
            Self::LinkHost(host) => format!("a link on {host}"),
        }
    }
}

fn link_host(link: &str) -> Option<&str> {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    rest.split(['/', '?', '#', ':'])
        .next()
        .filter(|host| !host.is_empty())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contract {
    pub method: Method,
    pub uid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliverable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance: Vec<Acceptance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partstat: Option<PartStat>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terms {
    pub uid: String,
    pub acceptance: Vec<Acceptance>,
}

impl Contract {
    pub fn due_ms(&self) -> Option<u64> {
        self.due.as_deref().and_then(parse_utc)
    }

    pub fn line(&self) -> String {
        format!(
            "{CONTRACT_PREFIX}{}",
            serde_json::to_string(self).unwrap_or_default()
        )
    }

    fn valid(&self) -> bool {
        let short = |text: &str| !text.trim().is_empty() && text.chars().count() <= MAX_FIELD_CHARS;
        let fields_ok = short(&self.uid)
            && self.deliverable.as_deref().is_none_or(short)
            && self.acceptance.len() <= MAX_ACCEPTANCE
            && self.acceptance.iter().all(|rule| match rule {
                Acceptance::FileExtension(text)
                | Acceptance::NameContains(text)
                | Acceptance::LinkHost(text) => short(text),
            });
        let due_ok = self
            .due
            .as_deref()
            .is_none_or(|due| parse_utc(due).is_some());
        let shape_ok = match self.method {
            Method::Request => self.deliverable.is_some() && self.partstat.is_none(),
            Method::Counter => self.due.is_some() && self.partstat.is_none(),
            Method::Reply => self.partstat.is_some(),
            Method::Declinecounter | Method::Cancel => self.partstat.is_none(),
        };
        fields_ok && due_ok && shape_ok
    }
}

pub fn find(text: &str) -> Option<Contract> {
    let line = text
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(CONTRACT_PREFIX.trim_end()))?
        .trim();
    if line.len() > MAX_CONTRACT_BYTES {
        return None;
    }
    serde_json::from_str::<Contract>(line)
        .ok()
        .filter(Contract::valid)
}

pub fn human_text(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().starts_with(CONTRACT_PREFIX.trim_end()))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn unmet<'a>(acceptance: &'a [Acceptance], delivered: &[Artifact]) -> Vec<&'a Acceptance> {
    acceptance
        .iter()
        .filter(|rule| !delivered.iter().any(|artifact| rule.met_by(artifact)))
        .collect()
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

pub fn parse_utc(text: &str) -> Option<u64> {
    let text = text.trim().strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    let mut time_parts = time.split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next()?.parse().ok()?;
    let second: i64 = time_parts
        .next()
        .map_or(Some(0), |part| part.parse().ok())?;
    if date_parts.next().is_some() || time_parts.next().is_some() {
        return None;
    }
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    u64::try_from(seconds).ok().map(|seconds| seconds * 1_000)
}

pub fn format_utc(at_ms: u64) -> String {
    let seconds = i64::try_from(at_ms / 1_000).unwrap_or(0);
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let in_day = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        in_day / 3_600,
        in_day % 3_600 / 60,
        in_day % 60
    )
}

impl Terms {
    pub fn reply(&self, partstat: PartStat) -> Contract {
        Contract {
            method: Method::Reply,
            uid: self.uid.clone(),
            deliverable: None,
            due: None,
            acceptance: Vec::new(),
            partstat: Some(partstat),
        }
    }

    pub fn counter(&self, due_ms: u64) -> Contract {
        Contract {
            method: Method::Counter,
            uid: self.uid.clone(),
            deliverable: None,
            due: Some(format_utc(due_ms)),
            acceptance: Vec::new(),
            partstat: None,
        }
    }
}
