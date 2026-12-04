use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

/// A point or a span on the QueryPerformanceCounter clock, in 100 ns units.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Ticks(pub i64);

impl Ticks {
    pub const PER_SECOND: i64 = 10_000_000;
    pub const PER_MILLISECOND: i64 = 10_000;
    pub const ZERO: Ticks = Ticks(0);

    pub const fn from_secs(seconds: i64) -> Self {
        Ticks(seconds * Self::PER_SECOND)
    }

    pub const fn from_millis(millis: i64) -> Self {
        Ticks(millis * Self::PER_MILLISECOND)
    }

    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / Self::PER_SECOND as f64
    }

    pub const fn as_millis(self) -> i64 {
        self.0 / Self::PER_MILLISECOND
    }
}

impl Add for Ticks {
    type Output = Ticks;
    fn add(self, rhs: Ticks) -> Ticks {
        Ticks(self.0 + rhs.0)
    }
}

impl Sub for Ticks {
    type Output = Ticks;
    fn sub(self, rhs: Ticks) -> Ticks {
        Ticks(self.0 - rhs.0)
    }
}
