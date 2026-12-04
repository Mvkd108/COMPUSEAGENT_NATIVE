pub const MINUTE_MS: u64 = 60_000;
pub const HOUR_MS: u64 = 60 * MINUTE_MS;
pub const DAY_MS: u64 = 24 * HOUR_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub utc_offset_minutes: i32,
    pub end_of_day_hour: u64,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            utc_offset_minutes: 0,
            end_of_day_hour: 17,
        }
    }
}

impl Clock {
    fn offset_ms(self) -> i64 {
        i64::from(self.utc_offset_minutes) * 60_000
    }

    pub fn local_day_start(self, at_ms: u64) -> u64 {
        let local = (at_ms as i64 + self.offset_ms()).max(0) as u64;
        let start_local = local - local % DAY_MS;
        (start_local as i64 - self.offset_ms()).max(0) as u64
    }

    pub fn weekday(self, at_ms: u64) -> u64 {
        let local = (at_ms as i64 + self.offset_ms()).max(0) as u64;
        (local / DAY_MS + 3) % 7
    }

    pub fn previous_working_day_start(self, at_ms: u64) -> u64 {
        let mut day = self.local_day_start(at_ms).saturating_sub(DAY_MS);
        while self.weekday(day) >= 5 && day >= DAY_MS {
            day -= DAY_MS;
        }
        day
    }

    fn end_of_day(self, day_start: u64) -> u64 {
        day_start + self.end_of_day_hour * HOUR_MS
    }
}

const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

pub fn due_from_text(text: &str, at_ms: u64, clock: Clock) -> Option<u64> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let today = clock.local_day_start(at_ms);
    match (explicit_day(&words, at_ms, clock), time_of_day(&words)) {
        (Some(day), Some(time)) => Some((day + time).max(at_ms)),
        (Some(day), None) => Some(clock.end_of_day(day).max(at_ms)),
        (None, Some(time)) => {
            let candidate = today + time;
            Some(if candidate > at_ms {
                candidate
            } else {
                candidate + DAY_MS
            })
        }
        (None, None) => relative_span(&words, at_ms),
    }
}

fn explicit_day(words: &[&str], at_ms: u64, clock: Clock) -> Option<u64> {
    let today = clock.local_day_start(at_ms);
    let has = |needle: &str| words.contains(&needle);
    let phrase = |a: &str, b: &str| words.windows(2).any(|pair| pair[0] == a && pair[1] == b);
    if has("eod") || phrase("end", "of") && has("day") || has("today") || has("tonight") {
        return Some(today);
    }
    if has("tomorrow") {
        return Some(today + DAY_MS);
    }
    if phrase("next", "week") {
        let until_monday = (7 - clock.weekday(at_ms)) % 7;
        let days = if until_monday == 0 { 7 } else { until_monday };
        return Some(today + days * DAY_MS);
    }
    for (index, name) in WEEKDAYS.iter().enumerate() {
        let short = &name[..3];
        if has(name) || has(short) && short != "sun" && short != "sat" {
            let current = clock.weekday(at_ms);
            let mut ahead = (index as u64 + 7 - current) % 7;
            if ahead == 0 {
                ahead = 7;
            }
            return Some(today + ahead * DAY_MS);
        }
    }
    None
}

const TIME_CUES: [&str; 5] = ["by", "before", "at", "until", "till"];

fn time_of_day(words: &[&str]) -> Option<u64> {
    let cued = words.iter().enumerate().find_map(|(index, word)| {
        TIME_CUES
            .contains(word)
            .then(|| clock_at(words, index + 1))
            .flatten()
    });
    cued.or_else(|| {
        (0..words.len()).find_map(|index| {
            let token = words[index];
            let meridiem_here = token.ends_with("am") || token.ends_with("pm");
            let meridiem_next = matches!(words.get(index + 1).copied(), Some("am" | "pm"));
            let minutes_next = words.get(index + 1).is_some_and(|next| {
                next.len() == 4 && (next.ends_with("am") || next.ends_with("pm"))
            });
            let starts_with_digit = token.starts_with(|c: char| c.is_ascii_digit());
            let unambiguous = token == "noon"
                || token == "midday"
                || (starts_with_digit && (meridiem_here || meridiem_next || minutes_next));
            unambiguous.then(|| clock_at(words, index)).flatten()
        })
    })
}

fn clock_at(words: &[&str], index: usize) -> Option<u64> {
    let token = *words.get(index)?;
    if token == "noon" || token == "midday" {
        return Some(12 * HOUR_MS);
    }
    let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
    let suffix = &token[digits.len()..];
    let hour: u64 = digits.parse().ok()?;
    let next = words.get(index + 1).copied().unwrap_or("");
    let next_digits: String = next.chars().take_while(char::is_ascii_digit).collect();
    let next_suffix = &next[next_digits.len()..];
    let (minutes, meridiem_word) = match next_digits.parse::<u64>() {
        Ok(minutes) if next_digits.len() == 2 && minutes < 60 && suffix.is_empty() => {
            if next_suffix.is_empty() {
                (minutes, words.get(index + 2).copied().unwrap_or(""))
            } else {
                (minutes, next_suffix)
            }
        }
        _ => (0, next),
    };
    let meridiem = match (suffix, meridiem_word) {
        ("am" | "pm", _) => suffix,
        ("", "am" | "pm") => meridiem_word,
        ("", _) => "",
        _ => return None,
    };
    let hour = match (meridiem, hour) {
        ("am", 12) => 0,
        ("am", 1..=11) => hour,
        ("pm", 12) => 12,
        ("pm", 1..=11) => hour + 12,
        ("", 1..=7) => hour + 12,
        ("", 8..=23) => hour,
        _ => return None,
    };
    Some(hour * HOUR_MS + minutes * MINUTE_MS)
}

fn relative_span(words: &[&str], at_ms: u64) -> Option<u64> {
    for (index, word) in words.iter().enumerate() {
        if *word == "in" {
            let amount = words.get(index + 1).and_then(|value| number(value));
            let unit = words.get(index + 2).copied().unwrap_or("");
            if let Some(amount) = amount {
                let span = match unit.trim_end_matches('s') {
                    "minute" | "min" => MINUTE_MS,
                    "hour" | "hr" => HOUR_MS,
                    "day" => DAY_MS,
                    "week" => 7 * DAY_MS,
                    _ => continue,
                };
                return Some(at_ms + amount * span);
            }
        }
    }
    None
}

fn number(word: &str) -> Option<u64> {
    word.parse().ok().or(match word {
        "a" | "an" | "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        _ => None,
    })
}
