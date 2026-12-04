use crate::time::{Clock, due_from_text};
use crate::world::{Author, ItemKind, Observation, Party, SourceKind, World};

#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub kind: ItemKind,
    pub owner: Party,
    pub counterpart: Option<String>,
    pub summary: String,
    pub due_ms: Option<u64>,
    pub evidence: String,
    pub confidence: f32,
    pub follow_up: bool,
}

pub trait Detector: Send {
    fn name(&self) -> &'static str;
    fn detect(&self, observation: &Observation, world: &World, clock: Clock) -> Vec<Proposal>;
}

pub fn default_detectors() -> Vec<Box<dyn Detector>> {
    vec![
        Box::new(Commitments),
        Box::new(Requests),
        Box::new(Questions),
        Box::new(Alerts),
        Box::new(Deadlines),
    ]
}

const SUMMARY_LIMIT: usize = 140;

fn summary(sentence: &str) -> String {
    let trimmed = sentence.trim();
    if trimmed.chars().count() <= SUMMARY_LIMIT {
        trimmed.to_owned()
    } else {
        let mut cut: String = trimmed.chars().take(SUMMARY_LIMIT - 1).collect();
        cut.push('…');
        cut
    }
}

fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (index, c) in text.char_indices() {
        if matches!(c, '.' | '!' | '?' | '\n') {
            let end = index + c.len_utf8();
            let piece = text[start..end].trim();
            if piece.chars().any(char::is_alphanumeric) {
                out.push(piece);
            }
            start = end;
        }
    }
    let rest = text[start..].trim();
    if rest.chars().any(char::is_alphanumeric) {
        out.push(rest);
    }
    out
}

fn words(sentence: &str) -> Vec<String> {
    sentence
        .to_lowercase()
        .replace('’', "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            "u" => "you".to_owned(),
            "ur" => "your".to_owned(),
            other => other.to_owned(),
        })
        .collect()
}

fn contains_phrase(words: &[String], phrase: &str) -> bool {
    let needle: Vec<&str> = phrase.split(' ').collect();
    words
        .windows(needle.len())
        .any(|window| window.iter().zip(&needle).all(|(a, b)| a == b))
}

fn any_phrase(words: &[String], phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| contains_phrase(words, phrase))
}

fn other_party(observation: &Observation, world: &World) -> Option<String> {
    match &observation.author {
        Author::Other(name) => Some(name.clone()),
        _ => world
            .thread(&observation.app, &observation.container)
            .and_then(|thread| thread.participants.last().cloned()),
    }
}

const FUTURE_SELF: [&str; 7] = [
    "i will",
    "i'll",
    "i shall",
    "we will",
    "we'll",
    "i'm going to",
    "i am going to",
];

const STANDALONE_COMMITMENTS: [&str; 7] = [
    "let you know",
    "will get back",
    "get back to you",
    "will do",
    "on it",
    "i can do that",
    "leave it with me",
];

const FOLLOW_UPS: [&str; 18] = [
    "any chance you looked",
    "any chance you've",
    "any chance you had",
    "any chance you got",
    "any update",
    "any updates",
    "any news",
    "any progress",
    "did you get a chance",
    "did you manage",
    "have you had a chance",
    "following up",
    "just checking",
    "checking in",
    "still waiting",
    "gentle reminder",
    "friendly reminder",
    "just a reminder",
];

pub fn is_follow_up(text: &str) -> bool {
    let words = words(text);
    any_phrase(&words, &FOLLOW_UPS)
}

const PARTIAL_DELIVERY: [&str; 16] = [
    "first cut",
    "draft",
    "for now",
    "only",
    "so far",
    "v1",
    "wip",
    "work in progress",
    "partial",
    "preview",
    "rough",
    "part 1",
    "not final",
    "still working",
    "more to come",
    "rest later",
];

pub fn is_partial_delivery(text: &str) -> bool {
    let words = words(text);
    any_phrase(&words, &PARTIAL_DELIVERY)
}

const NEGATIONS: [&str; 4] = ["never", "not", "won't", "can't"];

const LAUGHTER: [&str; 5] = ["lol", "haha", "lmao", "rofl", "hahaha"];

fn is_commitment(words: &[String]) -> bool {
    if any_phrase(words, &STANDALONE_COMMITMENTS) {
        return true;
    }
    (any_phrase(words, &FUTURE_SELF) || words.first().is_some_and(|word| word == "will"))
        && words
            .iter()
            .any(|word| ACTION_VERBS.contains(&word.as_str()))
        && !words.iter().any(|word| NEGATIONS.contains(&word.as_str()))
}

const ACTION_VERBS: [&str; 27] = [
    "send", "edit", "cut", "review", "fix", "check", "make", "update", "share", "sign", "add",
    "finish", "prepare", "write", "call", "upload", "export", "render", "deliver", "look",
    "approve", "submit", "ship", "pay", "book", "email", "change",
];

const NEEDS: [&str; 4] = ["i need", "we need", "need the", "need a"];

const REQUEST_CUES: [&str; 10] = [
    "kindly",
    "can you",
    "could you",
    "would you",
    "please",
    "pls",
    "need you to",
    "need it",
    "make sure",
    "don't forget",
];

pub struct Commitments;

impl Detector for Commitments {
    fn name(&self) -> &'static str {
        "commitments"
    }

    fn detect(&self, observation: &Observation, world: &World, clock: Clock) -> Vec<Proposal> {
        if observation.author != Author::User {
            return Vec::new();
        }
        sentences(&observation.text)
            .into_iter()
            .filter(|sentence| !sentence.ends_with('?'))
            .filter(|sentence| is_commitment(&words(sentence)))
            .map(|sentence| {
                let due = due_from_text(sentence, observation.at_ms, clock);
                Proposal {
                    kind: ItemKind::Commitment,
                    owner: Party::User,
                    counterpart: other_party(observation, world),
                    summary: summary(sentence),
                    due_ms: due,
                    evidence: format!("you wrote: {}", summary(sentence)),
                    confidence: if due.is_some() { 0.8 } else { 0.6 },
                    follow_up: false,
                }
            })
            .collect()
    }
}

fn is_request(words: &[String], has_due: bool) -> bool {
    let action = words
        .iter()
        .any(|word| ACTION_VERBS.contains(&word.as_str()));
    let polite = any_phrase(words, &REQUEST_CUES);
    (polite && action)
        || (has_due && any_phrase(words, &NEEDS))
        || (has_due
            && action
            && (words.iter().any(|word| word == "you")
                || ACTION_VERBS.contains(&words.first().map_or("", String::as_str))))
}

pub struct Requests;

impl Detector for Requests {
    fn name(&self) -> &'static str {
        "requests"
    }

    fn detect(&self, observation: &Observation, _: &World, clock: Clock) -> Vec<Proposal> {
        let Author::Other(sender) = &observation.author else {
            return Vec::new();
        };
        if observation.source != SourceKind::Screen && observation.source != SourceKind::Mcp {
            return Vec::new();
        }
        let text_due = due_from_text(&observation.text, observation.at_ms, clock);
        sentences(&observation.text)
            .into_iter()
            .filter(|sentence| is_request(&words(sentence), text_due.is_some()))
            .map(|sentence| Proposal {
                kind: ItemKind::Request,
                owner: Party::User,
                counterpart: Some(sender.clone()),
                summary: summary(sentence),
                due_ms: due_from_text(sentence, observation.at_ms, clock).or(text_due),
                evidence: format!("{sender} asked: {}", summary(sentence)),
                confidence: if text_due.is_some() { 0.85 } else { 0.65 },
                follow_up: is_follow_up(&observation.text),
            })
            .take(1)
            .collect()
    }
}

pub struct Questions;

impl Detector for Questions {
    fn name(&self) -> &'static str {
        "questions"
    }

    fn detect(&self, observation: &Observation, _: &World, _: Clock) -> Vec<Proposal> {
        let Author::Other(sender) = &observation.author else {
            return Vec::new();
        };
        if observation.source != SourceKind::Screen && observation.source != SourceKind::Mcp {
            return Vec::new();
        }
        let text_has_request = sentences(&observation.text)
            .iter()
            .any(|sentence| is_request(&words(sentence), false));
        if text_has_request {
            return Vec::new();
        }
        sentences(&observation.text)
            .into_iter()
            .filter(|sentence| {
                let words = words(sentence);
                sentence.ends_with('?')
                    && words.len() >= 3
                    && !words.iter().any(|word| LAUGHTER.contains(&word.as_str()))
                    && !contains_phrase(&words, "can you believe")
            })
            .map(|sentence| Proposal {
                kind: ItemKind::Question,
                owner: Party::User,
                counterpart: Some(sender.clone()),
                summary: summary(sentence),
                due_ms: None,
                evidence: format!("{sender} asked: {}", summary(sentence)),
                confidence: 0.7,
                follow_up: is_follow_up(&observation.text),
            })
            .take(1)
            .collect()
    }
}

const SECURITY_CUES: [&str; 9] = [
    "sign-in activity",
    "unusual sign",
    "new sign-in",
    "new sign in",
    "security alert",
    "unusual activity",
    "suspicious",
    "password was changed",
    "new login",
];
const FAILURE_SUBJECTS: [&str; 9] = [
    "build",
    "deploy",
    "deployment",
    "ci",
    "pipeline",
    "payment",
    "backup",
    "workflow",
    "checks",
];
const FAILURE_WORDS: [&str; 4] = ["failed", "failure", "failing", "declined"];

pub struct Alerts;

impl Detector for Alerts {
    fn name(&self) -> &'static str {
        "alerts"
    }

    fn detect(&self, observation: &Observation, _: &World, _: Clock) -> Vec<Proposal> {
        if observation.author == Author::User {
            return Vec::new();
        }
        let lower = observation.text.to_lowercase();
        let all = words(&observation.text);
        let first_line = summary(observation.text.lines().next().unwrap_or(""));
        if SECURITY_CUES.iter().any(|cue| lower.contains(cue)) {
            return vec![Proposal {
                kind: ItemKind::SecurityAlert,
                owner: Party::User,
                counterpart: None,
                summary: first_line.clone(),
                due_ms: Some(observation.at_ms),
                evidence: format!("{} showed: {first_line}", observation.app),
                confidence: 0.8,
                follow_up: false,
            }];
        }
        let failure = all
            .iter()
            .any(|word| FAILURE_WORDS.contains(&word.as_str()))
            && all
                .iter()
                .any(|word| FAILURE_SUBJECTS.contains(&word.as_str()));
        if failure {
            return vec![Proposal {
                kind: ItemKind::Failure,
                owner: Party::User,
                counterpart: None,
                summary: first_line.clone(),
                due_ms: None,
                evidence: format!("{} showed: {first_line}", observation.app),
                confidence: 0.7,
                follow_up: false,
            }];
        }
        Vec::new()
    }
}

const DEADLINE_CUES: [&str; 11] = [
    "due on",
    "due by",
    "is due",
    "expires",
    "will expire",
    "renews",
    "will be charged",
    "trial ends",
    "check-in opens",
    "check in opens",
    "payment due",
];

pub struct Deadlines;

impl Detector for Deadlines {
    fn name(&self) -> &'static str {
        "deadlines"
    }

    fn detect(&self, observation: &Observation, _: &World, clock: Clock) -> Vec<Proposal> {
        if observation.author == Author::User {
            return Vec::new();
        }
        sentences(&observation.text)
            .into_iter()
            .filter(|sentence| {
                let lower = sentence.to_lowercase();
                DEADLINE_CUES.iter().any(|cue| lower.contains(cue))
            })
            .filter_map(|sentence| {
                let due = due_from_text(sentence, observation.at_ms, clock)?;
                Some(Proposal {
                    kind: ItemKind::Deadline,
                    owner: Party::User,
                    counterpart: match &observation.author {
                        Author::Other(name) => Some(name.clone()),
                        _ => None,
                    },
                    summary: summary(sentence),
                    due_ms: Some(due),
                    evidence: format!("{} showed: {}", observation.app, summary(sentence)),
                    confidence: 0.75,
                    follow_up: false,
                })
            })
            .take(1)
            .collect()
    }
}
