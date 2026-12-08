//! Deadline pacing and adaptive update rate.
//!
//! Ticks are opaque unsigned 64-bit host counts with a host-declared
//! ticks-per-second. The original console tick frequency is not assumed here.
//! All tick arithmetic wraps like the source's 64-bit add/subtract pairs.

/// Initial data: minimum and maximum integer rates and the per-frame rate step.
pub const MIN_RATE: u32 = 30;
pub const MAX_RATE: u32 = 60;
pub const RATE_STEP: f32 = 1.0;
/// The pacer resynchronizes when it falls this many periods behind.
pub const RESYNC_PERIODS: u64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub min_rate: u32,
    pub max_rate: u32,
}

pub const SOURCE_LIMITS: Limits = Limits {
    min_rate: MIN_RATE,
    max_rate: MAX_RATE,
};

/// Outcome of the frame-start check.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Begin {
    /// Set when the pacer fell more than three periods behind. The deadline
    /// was moved to `now + period` and the rate was reset to the minimum; the
    /// caller must run the rate setter with `resync_rate` before anything else.
    pub resync_rate: Option<f32>,
    /// True when `now` is strictly past the deadline. A frame that is not due
    /// skips both the frame body and rate adaptation.
    pub due: bool,
}

/// Outcome of rate adaptation after a due frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adapt {
    pub overran: bool,
    /// New rate; the caller runs the rate setter with it.
    pub rate: f32,
    pub period: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pacer {
    ticks_per_second: u64,
    limits: Limits,
    rate: f32,
    period: u64,
    deadline: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacerError {
    ZeroTickRate,
    InvalidLimits,
    InvalidRate,
}

impl Pacer {
    /// Host constructor policy. The source's initial period and deadline
    /// words are not recovered; the host starts at `rate` with the period
    /// derived by the source formula and a deadline at `now`.
    pub fn new(
        ticks_per_second: u64,
        limits: Limits,
        rate: f32,
        now: u64,
    ) -> Result<Self, PacerError> {
        if ticks_per_second == 0 {
            return Err(PacerError::ZeroTickRate);
        }
        if limits.min_rate == 0 || limits.min_rate > limits.max_rate {
            return Err(PacerError::InvalidLimits);
        }
        if !(rate.is_finite() && rate > 0.0) {
            return Err(PacerError::InvalidRate);
        }
        let period = period_for(ticks_per_second, rate).ok_or(PacerError::InvalidRate)?;
        Ok(Self {
            ticks_per_second,
            limits,
            rate,
            period,
            deadline: now,
        })
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }
    pub fn period(&self) -> u64 {
        self.period
    }
    pub fn deadline(&self) -> u64 {
        self.deadline
    }
    pub fn ticks_per_second(&self) -> u64 {
        self.ticks_per_second
    }

    /// Frame-start check at the first tick read.
    pub fn begin(&mut self, now: u64) -> Begin {
        let behind = self
            .deadline
            .wrapping_add(self.period.wrapping_mul(RESYNC_PERIODS));
        let mut resync_rate = None;
        if now > behind {
            self.deadline = now.wrapping_add(self.period);
            self.rate = self.limits.min_rate as f32;
            resync_rate = Some(self.rate);
        }
        Begin {
            resync_rate,
            due: now > self.deadline,
        }
    }

    /// Rate adaptation at the second tick read, after a due frame (whether its
    /// body ran or a suspend gate skipped it).
    pub fn adapt(&mut self, now: u64) -> Adapt {
        let overran = now > self.deadline.wrapping_add(self.period);
        let min = self.limits.min_rate as f32;
        let max = self.limits.max_rate as f32;
        if overran {
            if self.rate > min {
                self.rate -= RATE_STEP;
            }
        } else if self.rate < max {
            self.rate += RATE_STEP;
        }
        if self.rate > max {
            self.rate = max;
        }
        self.deadline = self.deadline.wrapping_add(self.period);
        // The rate stays within validated positive limits, except a starting
        // rate below the minimum that has not yet risen; both are positive.
        if let Some(period) = period_for(self.ticks_per_second, self.rate) {
            self.period = period;
        }
        Adapt {
            overran,
            rate: self.rate,
            period: self.period,
        }
    }
}

/// Source: unsigned 64-bit ticks to double, single-precision divide by the
/// rate, then truncation back to unsigned 64-bit. The host performs the divide
/// in double and rounds to single, which can differ from a native single
/// divide by one ulp in rare double-rounding cases.
/// Returns `None` for a non-positive or non-finite quotient, which has no
/// supported source behavior.
pub fn period_for(ticks_per_second: u64, rate: f32) -> Option<u64> {
    let quotient = (ticks_per_second as f64 / rate as f64) as f32;
    (quotient.is_finite() && quotient > 0.0).then_some(quotient as u64)
}
