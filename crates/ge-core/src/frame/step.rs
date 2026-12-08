//! Rate-derived step globals written by the source rate and timescale setters.
//!
//! Every value is single precision and is computed with the source's separate
//! divide and multiply order, without reassociation. Host IEEE arithmetic is not
//! a native FPSCR parity claim.

/// Initial data values for the step globals.
pub const INITIAL_RATE: f32 = 60.0;
/// Initial seconds step, `0x3c888889` (single-rounded 1/60).
pub const INITIAL_SECONDS_STEP_BITS: u32 = 0x3c88_8889;
pub const INITIAL_TIMESCALE: f32 = 1.0;
/// Two supplied integer baselines. Both are 60 in the initial data; the second
/// one is the animation baseline used by per-component clocks.
pub const INITIAL_BASELINES: Baselines = Baselines {
    primary: 60,
    animation: 60,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Baselines {
    pub primary: u32,
    pub animation: u32,
}

/// Global words published by the rate setter. Field names describe roles; raw
/// bit patterns are retained by `to_bits` for receipts and comparisons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepGlobals {
    pub baselines: Baselines,
    pub timescale: f32,
    pub rate: f32,
    /// `1 / rate`; the seconds advanced by one game frame.
    pub seconds_step: f32,
    /// `rate / primary`.
    pub rate_over_primary: f32,
    /// `rate / animation`.
    pub rate_over_animation: f32,
    /// `rate_over_primary / timescale`.
    pub rate_over_primary_unscaled: f32,
    /// `rate_over_animation / timescale`.
    pub rate_over_animation_unscaled: f32,
    /// `primary / rate`.
    pub primary_over_rate: f32,
    /// `animation / rate`.
    pub animation_over_rate: f32,
    /// `primary_over_rate * timescale`.
    pub primary_scaled_step: f32,
    /// `animation_over_rate * timescale`; 1.0 at the baseline rate.
    pub animation_scaled_step: f32,
    /// Integer rate, truncation of `rate + 0.5`.
    pub rounded_rate: i32,
}

impl StepGlobals {
    /// Values present before the first setter call (initial data).
    ///
    /// Only the fields the initial data supplies are claimed. The derived ratio
    /// words are reported through a setter call at the initial rate, which is
    /// what the first pacing frame performs; callers that need the untouched
    /// data image must not use this for parity.
    pub fn initial() -> Self {
        let mut globals = Self::from_rate(INITIAL_BASELINES, INITIAL_TIMESCALE, INITIAL_RATE);
        globals.seconds_step = f32::from_bits(INITIAL_SECONDS_STEP_BITS);
        globals
    }

    /// The rate setter: stores the rate and derives every rate-dependent word.
    pub fn from_rate(baselines: Baselines, timescale: f32, rate: f32) -> Self {
        let primary = baselines.primary as f32;
        let animation = baselines.animation as f32;
        let rate_over_primary = rate / primary;
        let rate_over_animation = rate / animation;
        let primary_over_rate = primary / rate;
        let animation_over_rate = animation / rate;
        Self {
            baselines,
            timescale,
            rate,
            seconds_step: 1.0 / rate,
            rate_over_primary,
            rate_over_animation,
            rate_over_primary_unscaled: rate_over_primary / timescale,
            rate_over_animation_unscaled: rate_over_animation / timescale,
            primary_over_rate,
            animation_over_rate,
            primary_scaled_step: primary_over_rate * timescale,
            animation_scaled_step: animation_over_rate * timescale,
            rounded_rate: truncate_to_i32(0.5 + rate),
        }
    }

    /// The timescale setter: stores the timescale and recomputes only the
    /// timescale-dependent words from the stored ratios.
    pub fn set_timescale(&mut self, timescale: f32) {
        self.timescale = timescale;
        self.rate_over_animation_unscaled = self.rate_over_animation / timescale;
        self.rate_over_primary_unscaled = self.rate_over_primary / timescale;
        self.primary_scaled_step = self.primary_over_rate * timescale;
        self.animation_scaled_step = self.animation_over_rate * timescale;
    }

    /// Scaled seconds used by the physics step and engine scaled clock:
    /// a separate single multiply of seconds step by timescale.
    pub fn scaled_seconds_step(&self) -> f32 {
        self.seconds_step * self.timescale
    }
}

/// Source conversion truncates toward zero. Out-of-range inputs have no
/// supported source behavior here and saturate under Rust's `as` rules.
fn truncate_to_i32(value: f32) -> i32 {
    value as i32
}

/// Engine elapsed accumulators advanced at the end of each in-mission update.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EngineClocks {
    /// Unscaled seconds (first unscaled accumulator).
    pub unscaled_a: f32,
    /// Unscaled seconds (second unscaled accumulator).
    pub unscaled_b: f32,
    /// Scaled seconds; the cached word read by world-hook clock resets.
    pub scaled: f32,
    /// Application frame counter.
    pub app_frames: u32,
    /// Application elapsed seconds.
    pub app_seconds: f32,
}

impl EngineClocks {
    /// Source order: the scaled step is one multiply, then each accumulator is
    /// a separate single add. The application counter (a wrapping word) and
    /// seconds follow.
    pub fn advance(&mut self, globals: &StepGlobals) {
        let step = globals.seconds_step;
        let scaled_step = step * globals.timescale;
        let unscaled_b = self.unscaled_b + step;
        let unscaled_a = self.unscaled_a + step;
        let scaled = self.scaled + scaled_step;
        let app_frames = self.app_frames.wrapping_add(1);
        let app_seconds = self.app_seconds + step;
        self.unscaled_b = unscaled_b;
        self.unscaled_a = unscaled_a;
        self.scaled = scaled;
        self.app_frames = app_frames;
        self.app_seconds = app_seconds;
    }
}
