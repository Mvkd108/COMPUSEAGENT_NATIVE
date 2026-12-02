use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
const MAX_TICKS: i64 = 3_155_378_975_999_999_999;
const TICKS_PER_SECOND: i64 = 10_000_000;
const NANOS_PER_TICK: i32 = 100;
const MAX_NANOS: i32 = 999_999_999;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UtcInstant {
    ticks: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnrepresentableInstant;

impl UtcInstant {
    pub const MIN: Self = Self { ticks: 0 };
    pub const MAX: Self = Self { ticks: MAX_TICKS };

    pub fn from_ticks(ticks: i64) -> Result<Self, UnrepresentableInstant> {
        if (0..=MAX_TICKS).contains(&ticks) {
            Ok(Self { ticks })
        } else {
            Err(UnrepresentableInstant)
        }
    }

    pub fn from_unix(seconds: i64, nanos: i32) -> Result<Self, UnrepresentableInstant> {
        if !(0..=MAX_NANOS).contains(&nanos) || nanos % NANOS_PER_TICK != 0 {
            return Err(UnrepresentableInstant);
        }
        let ticks = seconds
            .checked_mul(TICKS_PER_SECOND)
            .and_then(|offset| offset.checked_add(i64::from(nanos / NANOS_PER_TICK)))
            .and_then(|offset| UNIX_EPOCH_TICKS.checked_add(offset))
            .ok_or(UnrepresentableInstant)?;
        Self::from_ticks(ticks)
    }

    pub fn now() -> Self {
        let offset = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(elapsed) => i128::try_from(elapsed.as_nanos() / 100).unwrap_or(i128::MAX),
            Err(before) => -i128::try_from(before.duration().as_nanos() / 100).unwrap_or(i128::MAX),
        };
        let ticks = (i128::from(UNIX_EPOCH_TICKS) + offset).clamp(0, i128::from(MAX_TICKS));
        Self {
            ticks: i64::try_from(ticks).unwrap_or(MAX_TICKS),
        }
    }

    pub fn ticks(self) -> i64 {
        self.ticks
    }

    pub fn unix_seconds(self) -> i64 {
        (self.ticks - UNIX_EPOCH_TICKS).div_euclid(TICKS_PER_SECOND)
    }

    pub fn unix_nanos(self) -> i32 {
        let remainder = (self.ticks - UNIX_EPOCH_TICKS).rem_euclid(TICKS_PER_SECOND);
        i32::try_from(remainder).unwrap_or(0) * NANOS_PER_TICK
    }
}

impl fmt::Display for UnrepresentableInstant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "an instant must lie between 0001-01-01 and 9999-12-31 UTC with 100-nanosecond precision",
        )
    }
}

impl std::error::Error for UnrepresentableInstant {}
