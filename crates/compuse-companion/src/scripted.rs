use serde::Deserialize;

use crate::{
    Artifact, AttentionPolicy, Author, Clock, Companion, InterventionKind, Item, ItemKind,
    ItemStatus, Observation, Response, SourceKind,
};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
pub const SCRIPT_EPOCH_MS: u64 = 1_795_996_800_000;

#[derive(Clone, Debug, Deserialize)]
pub struct DayScript {
    pub name: String,
    #[serde(default = "default_review_minutes")]
    pub review_every_minutes: u64,
    pub events: Vec<ScriptEvent>,
    pub expect: Vec<Expectation>,
}

fn default_review_minutes() -> u64 {
    15
}

#[derive(Clone, Debug, Deserialize)]
pub struct ScriptEvent {
    pub at: String,
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub thread: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub source: Option<SourceKind>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub focus: Option<Vec<String>>,
    #[serde(default)]
    pub delegate: Option<String>,
    #[serde(default)]
    pub respond: Option<ScriptResponse>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ScriptResponse {
    pub to: String,
    pub with: Response,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Expectation {
    pub kind: ItemKind,
    pub text: String,
    #[serde(default = "yes")]
    pub surface: bool,
    #[serde(default)]
    pub not_before: Option<String>,
    #[serde(default)]
    pub surface_by: Option<String>,
    #[serde(default)]
    pub closed: Option<bool>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DayScore {
    pub name: String,
    pub expected: usize,
    pub found: usize,
    pub missed: Vec<String>,
    pub unexpected: Vec<String>,
    pub surfacings: usize,
    pub useful_surfacings: usize,
    pub unwanted: Vec<String>,
    pub late: Vec<String>,
    pub minutes_to_surface: Vec<u64>,
    pub interrupts: usize,
    pub max_interrupts_in_an_hour: usize,
    pub max_interrupts_for_one_item: usize,
    pub closures_checked: usize,
    pub closures_correct: usize,
    pub wrong_closures: Vec<String>,
}

pub fn parse_time(text: &str) -> Result<u64, String> {
    let bad = || format!("bad time {text:?}; expected dN HH:MM");
    let (day, clock) = text.trim().split_once(' ').ok_or_else(bad)?;
    let day: u64 = day
        .strip_prefix('d')
        .ok_or_else(bad)?
        .parse()
        .map_err(|_| bad())?;
    let (hour, minute) = clock.split_once(':').ok_or_else(bad)?;
    let hour: u64 = hour.parse().map_err(|_| bad())?;
    let minute: u64 = minute.parse().map_err(|_| bad())?;
    if hour > 23 || minute > 59 {
        return Err(bad());
    }
    Ok(SCRIPT_EPOCH_MS + day * DAY + hour * HOUR + minute * MINUTE)
}

fn matches(item: &Item, expectation: &Expectation) -> bool {
    item.kind == expectation.kind
        && item
            .summary
            .to_lowercase()
            .contains(&expectation.text.to_lowercase())
}

fn observation(event: &ScriptEvent, at_ms: u64) -> Option<Observation> {
    let text = event.text.as_ref()?;
    let author = match event.from.as_deref() {
        Some("me") => Author::User,
        Some("system") => Author::System,
        Some(name) => Author::Other(name.to_owned()),
        None => Author::Unknown,
    };
    let mut observation = Observation::new(
        at_ms,
        event.source.unwrap_or(SourceKind::Screen),
        event.app.as_deref().unwrap_or("Chat"),
        event.thread.as_deref().unwrap_or("thread"),
        author,
        text,
    );
    if let Some(file) = &event.file {
        observation = observation.with_artifact(Artifact::File(file.clone()));
    }
    if let Some(link) = &event.link {
        observation = observation.with_artifact(Artifact::Link(link.clone()));
    }
    Some(observation)
}

pub fn run_day(script: &DayScript, policy: AttentionPolicy) -> Result<DayScore, String> {
    let clock = Clock {
        utc_offset_minutes: 0,
        ..Clock::default()
    };
    let mut companion = Companion::new(clock, policy);
    let mut events: Vec<(u64, &ScriptEvent)> = script
        .events
        .iter()
        .map(|event| parse_time(&event.at).map(|at| (at, event)))
        .collect::<Result<_, _>>()?;
    events.sort_by_key(|(at, _)| *at);
    let start = events.first().map_or(SCRIPT_EPOCH_MS, |(at, _)| *at);
    let mut latest = events.last().map_or(start, |(at, _)| *at);
    for expectation in &script.expect {
        for time in [&expectation.not_before, &expectation.surface_by]
            .into_iter()
            .flatten()
        {
            latest = latest.max(parse_time(time)?);
        }
    }
    let end = latest + DAY;
    let step = script.review_every_minutes.max(1) * MINUTE;

    let mut focus: Option<(String, String)> = None;
    let mut surfaced: Vec<(u64, u64, InterventionKind)> = Vec::new();
    let mut next_event = 0;
    let mut now = start;
    while now <= end {
        while next_event < events.len() && events[next_event].0 <= now {
            let (at, event) = events[next_event];
            if let Some(target) = &event.focus {
                focus = match target.as_slice() {
                    [app, thread] => Some((app.clone(), thread.clone())),
                    _ => None,
                };
            }
            if let Some(text) = &event.delegate {
                let id = companion
                    .world()
                    .items()
                    .find(|item| item.summary.to_lowercase().contains(&text.to_lowercase()))
                    .map(|item| item.id);
                if let Some(id) = id {
                    companion.respond(id, Response::Acted, at);
                    companion.world_mut().set_status(
                        id,
                        ItemStatus::Delegated {
                            executor: "script".to_owned(),
                        },
                    );
                }
            }
            if let Some(response) = &event.respond {
                let wanted = response.to.to_lowercase();
                let id = companion
                    .world()
                    .items()
                    .filter(|item| item.summary.to_lowercase().contains(&wanted))
                    .map(|item| item.id)
                    .last();
                if let Some(id) = id {
                    companion.respond(id, response.with, at);
                }
            }
            if let Some(observation) = observation(event, at) {
                companion.observe(&observation);
            }
            next_event += 1;
        }
        let view = focus
            .as_ref()
            .map(|(app, thread)| (app.as_str(), thread.as_str()));
        for intervention in companion.review(now, view) {
            surfaced.push((now, intervention.item, intervention.kind));
        }
        now += step;
    }
    score(script, &companion, &surfaced)
}

fn score(
    script: &DayScript,
    companion: &Companion,
    surfaced: &[(u64, u64, InterventionKind)],
) -> Result<DayScore, String> {
    let items: Vec<&Item> = companion.world().items().collect();
    let mut out = DayScore {
        name: script.name.clone(),
        expected: script.expect.len(),
        ..DayScore::default()
    };
    let mut claimed = vec![false; items.len()];
    for expectation in &script.expect {
        let Some(index) = items.iter().position(|item| matches(item, expectation)) else {
            out.missed
                .push(format!("{:?}: {}", expectation.kind, expectation.text));
            continue;
        };
        claimed[index] = true;
        out.found += 1;
        let item = items[index];
        if let Some(closed) = expectation.closed {
            out.closures_checked += 1;
            let done = matches!(item.status, ItemStatus::Done { .. });
            if done == closed {
                out.closures_correct += 1;
            } else {
                out.wrong_closures.push(format!(
                    "{}: closed {done}, expected {closed}",
                    expectation.text
                ));
            }
        }
        let not_before = expectation
            .not_before
            .as_deref()
            .map(parse_time)
            .transpose()?;
        let surface_by = expectation
            .surface_by
            .as_deref()
            .map(parse_time)
            .transpose()?;
        let first = surfaced
            .iter()
            .filter(|(_, id, kind)| *id == item.id && *kind != InterventionKind::Queue)
            .map(|(at, _, _)| *at)
            .min();
        if expectation.surface {
            match first {
                Some(at) => {
                    let from = not_before.unwrap_or(item.created_ms).max(item.created_ms);
                    out.minutes_to_surface
                        .push(at.saturating_sub(from) / MINUTE);
                    if surface_by.is_some_and(|by| at > by) {
                        out.late
                            .push(format!("{}: surfaced late", expectation.text));
                    }
                }
                None => out
                    .late
                    .push(format!("{}: never surfaced", expectation.text)),
            }
        }
    }
    for (index, item) in items.iter().enumerate() {
        if !claimed[index] {
            out.unexpected
                .push(format!("{:?}: {}", item.kind, item.summary));
        }
    }
    for (at, id, kind) in surfaced
        .iter()
        .filter(|(_, _, kind)| *kind != InterventionKind::Queue)
    {
        out.surfacings += 1;
        if *kind == InterventionKind::Interrupt {
            out.interrupts += 1;
        }
        let expectation = items.iter().find(|item| item.id == *id).and_then(|item| {
            script
                .expect
                .iter()
                .find(|expectation| matches(item, expectation))
        });
        let wanted = match expectation {
            Some(expectation) if expectation.surface => match &expectation.not_before {
                Some(time) => *at >= parse_time(time)?,
                None => true,
            },
            _ => false,
        };
        if wanted {
            out.useful_surfacings += 1;
        } else {
            out.unwanted.push(format!(
                "item {id} at minute {}",
                (at - SCRIPT_EPOCH_MS) / MINUTE
            ));
        }
    }
    out.max_interrupts_in_an_hour = surfaced
        .iter()
        .filter(|(_, _, kind)| *kind == InterventionKind::Interrupt)
        .map(|(start, _, _)| {
            surfaced
                .iter()
                .filter(|(at, _, kind)| {
                    *kind == InterventionKind::Interrupt && *at >= *start && *at < *start + HOUR
                })
                .count()
        })
        .max()
        .unwrap_or(0);
    let mut per_item: std::collections::BTreeMap<u64, usize> = std::collections::BTreeMap::new();
    for (_, id, kind) in surfaced {
        if *kind == InterventionKind::Interrupt {
            *per_item.entry(*id).or_insert(0) += 1;
        }
    }
    out.max_interrupts_for_one_item = per_item.values().copied().max().unwrap_or(0);
    Ok(out)
}
