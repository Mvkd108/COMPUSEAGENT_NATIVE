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
    let has = |needle: &str| words.contains(&needle);
    let phrase = |a: &str, b: &str| words.windows(2).any(|pair| pair[0] == a && pair[1] == b);
    if has("eod") || phrase("end", "of") && has("day") || has("today") || has("tonight") {
        return Some(clock.end_of_day(today).max(at_ms));
    }
    if has("tomorrow") {
        return Some(clock.end_of_day(today + DAY_MS));
    }
    if phrase("next", "week") {
        let until_monday = (7 - clock.weekday(at_ms)) % 7;
        let days = if until_monday == 0 { 7 } else { until_monday };
        return Some(clock.end_of_day(today + days * DAY_MS));
    }
    for (index, name) in WEEKDAYS.iter().enumerate() {
        let short = &name[..3];
        if has(name) || has(short) && short != "sun" && short != "sat" {
            let current = clock.weekday(at_ms);
            let mut ahead = (index as u64 + 7 - current) % 7;
            if ahead == 0 {
                ahead = 7;
            }
            return Some(clock.end_of_day(today + ahead * DAY_MS));
        }
    }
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
