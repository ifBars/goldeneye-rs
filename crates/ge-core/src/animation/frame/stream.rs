use super::{Budget, Work};
use anyhow::{Context, Result, ensure};

pub(super) struct Stream<'a> {
    payload: &'a [u8],
    metadata: usize,
    floats: usize,
    float_start: usize,
    budget: Budget,
    /// Halfwords of the seek table that opens every record.
    seek: usize,
    work: Work,
}
impl<'a> Stream<'a> {
    /// Past the first 128 frames, `8029bb00` seeks through a table at the start of
    /// each record: three halfwords (coefficient offset, first endpoint, key
    /// offset) for every further 128. The keys after it still run on from the
    /// first frame, so reading them in order needs only to step over the table.
    pub fn new(payload: &'a [u8], frame_count: u16, budget: Budget) -> Result<Self> {
        let float_start = usize::from(u16_at(payload, 0)?)
            .checked_mul(4)
            .context("skeletal float offset overflow")?;
        ensure!(
            float_start >= 2 && float_start <= payload.len(),
            "skeletal coefficient array is outside payload"
        );
        Ok(Self {
            payload,
            metadata: 2,
            floats: float_start,
            float_start,
            budget,
            seek: usize::from(frame_count.saturating_sub(1) >> 7) * 3,
            work: Work::default(),
        })
    }
    pub fn work(&self) -> Work {
        self.work
    }
    pub fn scalar(&mut self, frame: u32, powers: [f32; 5], requested: bool) -> Result<Option<f32>> {
        charge(
            &mut self.work.scalar_records,
            1,
            self.budget.scalar_records,
            "scalar record",
        )?;
        let count = usize::from(u16_at(self.payload, self.metadata)?);
        let words = usize::from(u16_at(self.payload, add(self.metadata, 2)?)?);
        ensure!(words >= 2, "skeletal metadata record overlaps its header");
        let end_metadata = add(
            self.metadata,
            words
                .checked_mul(2)
                .context("skeletal metadata size overflow")?,
        )?;
        let end_floats = add(
            self.floats,
            count
                .checked_mul(4)
                .context("skeletal coefficient size overflow")?,
        )?;
        ensure!(
            end_metadata <= self.float_start,
            "skeletal metadata overlaps coefficient array"
        );
        ensure!(
            end_floats <= self.payload.len(),
            "skeletal coefficients are outside payload"
        );
        let result = if requested {
            let mut at = add(self.metadata, 4 + self.seek * 2)?;
            let mut coefficients = self.floats;
            let mut endpoint = 0u32;
            loop {
                charge(&mut self.work.keys, 1, self.budget.keys, "key")?;
                ensure!(
                    add(at, 2)? <= end_metadata,
                    "skeletal selected segment key is absent"
                );
                let key = u16_at(self.payload, at)?;
                endpoint = endpoint
                    .checked_add(u32::from(key >> 6))
                    .context("skeletal segment endpoint overflow")?;
                let mask = key & 0x3f;
                let present = mask.count_ones() as usize;
                let next = add(
                    coefficients,
                    present
                        .checked_mul(4)
                        .context("skeletal segment coefficient size overflow")?,
                )?;
                ensure!(
                    next <= end_floats,
                    "skeletal segment exceeds coefficient count"
                );
                if frame <= endpoint {
                    charge(
                        &mut self.work.coefficients,
                        present,
                        self.budget.coefficients,
                        "coefficient",
                    )?;
                    let mut polynomial = [0.0f32; 6];
                    for (degree, value) in polynomial.iter_mut().enumerate() {
                        if mask & (1 << degree) != 0 {
                            *value = f32::from_bits(u32_at(self.payload, coefficients)?);
                            coefficients = add(coefficients, 4)?;
                        }
                    }
                    let mut value = polynomial[0];
                    for i in 0..5 {
                        value = polynomial[i + 1].mul_add(powers[i], value);
                    }
                    break Some(value);
                }
                coefficients = next;
                at = add(at, 2)?;
            }
        } else {
            None
        };
        self.metadata = end_metadata;
        self.floats = end_floats;
        Ok(result)
    }

    /// One scalar record of `8029ca30`: find the segments containing both
    /// adjacent frames during one ordered key traversal. Endpoint coefficient
    /// reads remain distinct even when both frames select the same segment.
    pub fn scalar_pair(
        &mut self,
        frames: [u32; 2],
        powers: [[f32; 5]; 2],
        requested: bool,
    ) -> Result<Option<[f32; 2]>> {
        charge(
            &mut self.work.scalar_records,
            1,
            self.budget.scalar_records,
            "scalar record",
        )?;
        let count = usize::from(u16_at(self.payload, self.metadata)?);
        let words = usize::from(u16_at(self.payload, add(self.metadata, 2)?)?);
        ensure!(words >= 2, "skeletal metadata record overlaps its header");
        let end_metadata = add(
            self.metadata,
            words
                .checked_mul(2)
                .context("skeletal metadata size overflow")?,
        )?;
        let end_floats = add(
            self.floats,
            count
                .checked_mul(4)
                .context("skeletal coefficient size overflow")?,
        )?;
        ensure!(
            end_metadata <= self.float_start,
            "skeletal metadata overlaps coefficient array"
        );
        ensure!(
            end_floats <= self.payload.len(),
            "skeletal coefficients are outside payload"
        );
        let result = if requested {
            let mut at = add(self.metadata, 4 + self.seek * 2)?;
            let mut coefficients = self.floats;
            let mut endpoint = 0u32;
            let mut values = [None; 2];
            loop {
                charge(&mut self.work.keys, 1, self.budget.keys, "key")?;
                ensure!(
                    add(at, 2)? <= end_metadata,
                    "skeletal selected segment key is absent"
                );
                let key = u16_at(self.payload, at)?;
                endpoint = endpoint
                    .checked_add(u32::from(key >> 6))
                    .context("skeletal segment endpoint overflow")?;
                let mask = key & 0x3f;
                let present = mask.count_ones() as usize;
                let next = add(
                    coefficients,
                    present
                        .checked_mul(4)
                        .context("skeletal segment coefficient size overflow")?,
                )?;
                ensure!(
                    next <= end_floats,
                    "skeletal segment exceeds coefficient count"
                );
                let selects = [
                    values[0].is_none() && frames[0] <= endpoint,
                    values[1].is_none() && frames[1] <= endpoint,
                ];
                if selects[0] || selects[1] {
                    for lane in 0..2 {
                        if selects[lane] {
                            charge(
                                &mut self.work.coefficients,
                                present,
                                self.budget.coefficients,
                                "coefficient",
                            )?;
                            values[lane] = Some(evaluate(
                                polynomial(self.payload, coefficients, mask)?,
                                powers[lane],
                            ));
                        }
                    }
                    if values.iter().all(Option::is_some) {
                        break Some([
                            values[0].context("first fractional scalar is absent")?,
                            values[1].context("second fractional scalar is absent")?,
                        ]);
                    }
                }
                coefficients = next;
                at = add(at, 2)?;
            }
        } else {
            None
        };
        self.metadata = end_metadata;
        self.floats = end_floats;
        Ok(result)
    }
}

fn polynomial(payload: &[u8], mut at: usize, mask: u16) -> Result<[f32; 6]> {
    let mut polynomial = [0.0; 6];
    for (degree, value) in polynomial.iter_mut().enumerate() {
        if mask & (1 << degree) != 0 {
            *value = f32::from_bits(u32_at(payload, at)?);
            at = add(at, 4)?;
        }
    }
    Ok(polynomial)
}

fn evaluate(polynomial: [f32; 6], powers: [f32; 5]) -> f32 {
    let mut value = polynomial[0];
    for i in 0..5 {
        value = polynomial[i + 1].mul_add(powers[i], value);
    }
    value
}
fn add(at: usize, n: usize) -> Result<usize> {
    at.checked_add(n)
        .context("skeletal payload address overflow")
}
fn u16_at(payload: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_be_bytes(
        payload
            .get(at..add(at, 2)?)
            .context("skeletal payload u16 is truncated")?
            .try_into()?,
    ))
}
fn u32_at(payload: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(
        payload
            .get(at..add(at, 4)?)
            .context("skeletal payload coefficient is truncated")?
            .try_into()?,
    ))
}
fn charge(used: &mut usize, amount: usize, limit: usize, label: &str) -> Result<()> {
    let next = used
        .checked_add(amount)
        .context("skeletal decode work overflow")?;
    ensure!(next <= limit, "skeletal {label} budget exhausted");
    *used = next;
    Ok(())
}
