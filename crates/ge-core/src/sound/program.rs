//! How a sound with several layers varies from one play to the next.

/// Randomness for sound alone, so audio never advances the game's own.
#[derive(Debug, Clone)]
pub struct Random(u32);

impl Default for Random {
    fn default() -> Self {
        Self(0x9e37_79b9)
    }
}

impl Random {
    /// Evenly spread in 0 to 1, excluding 1.
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    /// Evenly spread in `-extent` to `extent`.
    pub fn either_side(&mut self, extent: f32) -> f32 {
        (self.unit() * 2. - 1.) * extent
    }

    fn below(&mut self, count: usize) -> usize {
        ((self.unit() * count as f32) as usize).min(count.saturating_sub(1))
    }
}

/// What one sound remembers between plays.
#[derive(Debug, Clone, Default)]
pub struct Picker {
    next: usize,
    /// Layers not yet used in this round.
    left: Vec<usize>,
}

impl Picker {
    /// The layers one play uses. `weights` has one entry per layer.
    pub fn pick(&mut self, mode: u8, weights: &[u8], random: &mut Random) -> Vec<usize> {
        let count = weights.len();
        if count < 2 {
            return (0..count).collect();
        }
        match mode {
            0 | 3 => {
                let index = self.next % count;
                self.next = index + 1;
                vec![index]
            }
            1 => vec![weighted(weights, random)],
            2 | 4 => {
                if self.left.is_empty() {
                    self.left = (0..count).collect();
                }
                let index = random.below(self.left.len());
                vec![self.left.swap_remove(index)]
            }
            // Five and eight play everything. Six and seven do too, each layer at
            // the level its crossfade band gives it.
            _ => (0..count).collect(),
        }
    }
}

fn weighted(weights: &[u8], random: &mut Random) -> usize {
    let total: u32 = weights.iter().map(|&weight| u32::from(weight)).sum();
    if total == 0 {
        return random.below(weights.len());
    }
    let mut at = random.unit() * total as f32;
    for (index, &weight) in weights.iter().enumerate() {
        at -= f32::from(weight);
        if at < 0. {
            return index;
        }
    }
    weights.len() - 1
}

/// A crossfaded layer's level at `value`, 0 to 100: rising over the first pair
/// of band edges and falling over the second.
pub fn band_level(band: [u8; 4], value: f32) -> f32 {
    let [start, full, fade, end] = band.map(f32::from);
    if value < start || value > end {
        0.
    } else if value < full {
        (value - start) / (full - start)
    } else if value > fade {
        (end - value) / (end - fade)
    } else {
        1.
    }
}

/// Playback speed for a pitch change.
pub fn pitch_ratio(semitones: f32) -> f32 {
    (semitones / 12.).exp2()
}

/// Volumes are percentages, squared.
pub fn volume_gain(percent: f32) -> f32 {
    (percent.max(0.) / 100.).powi(2)
}
