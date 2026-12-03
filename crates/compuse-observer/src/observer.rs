use std::collections::BTreeSet;

use compuse_companion::{Author, Observation, SourceKind, TranscriptDiff};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub author: Option<String>,
    pub from_user: bool,
    pub is_password: bool,
}

impl Line {
    pub fn plain(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            author: None,
            from_user: false,
            is_password: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextFrame {
    pub at_ms: u64,
    pub app: String,
    pub window_title: String,
    pub container: String,
    pub excluded_from_capture: bool,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Consent {
    allowed_apps: BTreeSet<String>,
    paused: bool,
}

const PRIVATE_WINDOW_MARKERS: [&str; 4] = [
    "inprivate",
    "incognito",
    "private browsing",
    "private window",
];

impl Consent {
    pub fn allow(&mut self, app: &str) {
        self.allowed_apps.insert(app.to_lowercase());
    }

    pub fn revoke(&mut self, app: &str) {
        self.allowed_apps.remove(&app.to_lowercase());
    }

    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn allows(&self, frame: &TextFrame) -> bool {
        let title = frame.window_title.to_lowercase();
        !self.paused
            && !frame.excluded_from_capture
            && self.allowed_apps.contains(&frame.app.to_lowercase())
            && !PRIVATE_WINDOW_MARKERS
                .iter()
                .any(|marker| title.contains(marker))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureStats {
    pub frames: u64,
    pub frames_refused: u64,
    pub bytes_seen: u64,
    pub bytes_emitted: u64,
    pub password_lines_dropped: u64,
}

#[derive(Debug, Default)]
pub struct Observer {
    consent: Consent,
    diff: TranscriptDiff,
    stats: CaptureStats,
}

const MAX_LINE_CHARS: usize = 2000;

impl Observer {
    pub fn new(consent: Consent) -> Self {
        Self {
            consent,
            diff: TranscriptDiff::default(),
            stats: CaptureStats::default(),
        }
    }

    pub fn consent(&self) -> &Consent {
        &self.consent
    }

    pub fn consent_mut(&mut self) -> &mut Consent {
        &mut self.consent
    }

    pub fn stats(&self) -> CaptureStats {
        self.stats
    }

    pub fn ingest(&mut self, frame: &TextFrame) -> Vec<Observation> {
        self.stats.frames += 1;
        if !self.consent.allows(frame) {
            self.stats.frames_refused += 1;
            return Vec::new();
        }
        let usable: Vec<&Line> = frame
            .lines
            .iter()
            .filter(|line| {
                if line.is_password {
                    self.stats.password_lines_dropped += 1;
                }
                !line.is_password && !line.text.trim().is_empty()
            })
            .collect();
        let keys: Vec<String> = usable.iter().map(|line| key(line)).collect();
        self.stats.bytes_seen += keys.iter().map(|text| text.len() as u64).sum::<u64>();
        let container = format!("{}\u{1f}{}", frame.app, frame.container);
        let key_refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        let mut remaining = self.diff.new_lines(&container, &key_refs);
        let mut out = Vec::new();
        for (line, line_key) in usable.iter().zip(&keys) {
            let Some(position) = remaining.iter().position(|text| *text == line_key.as_str())
            else {
                continue;
            };
            remaining.remove(position);
            let author = if line.from_user {
                Author::User
            } else {
                line.author.clone().map_or(Author::Unknown, Author::Other)
            };
            let text: String = line.text.chars().take(MAX_LINE_CHARS).collect();
            let observation = Observation::new(
                frame.at_ms,
                SourceKind::Screen,
                &frame.app,
                &frame.container,
                author,
                &text,
            );
            self.stats.bytes_emitted += observation.text.len() as u64;
            out.push(observation);
        }
        out
    }
}

fn key(line: &Line) -> String {
    match (&line.author, line.from_user) {
        (_, true) => format!("me\u{1f}{}", line.text),
        (Some(author), false) => format!("{author}\u{1f}{}", line.text),
        (None, false) => line.text.clone(),
    }
}
