//! 802ecd80 on one clip record: a generation-stamped cached binding. A stale
//! stamp re-resolves and WRITES the record cache (+0xc binding, +8 stamp), the
//! same real effect the position step performs; a current stamp reuses it.
use super::super::{Header, position};
use super::{Boundary, ClipSource};
use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lookup {
    Resident {
        file: u32,
        binding: position::Binding,
        generation: u32,
    },
    /// Source NULL descriptor or body: the callback logs and returns 0.
    Absent,
    Pending(Boundary),
}
impl Header {
    /// Returns the lookup and whether this call wrote the record cache.
    pub(super) fn sample_record(
        &mut self,
        index: usize,
        source: &mut impl ClipSource,
    ) -> Result<(Lookup, bool)> {
        let Some(file) = self.clip_file(index) else {
            // Local-file records are not reached by the supported route.
            return Ok((Lookup::Pending(Boundary::RecordForm), false));
        };
        let Some(generation) = source.generation(file)? else {
            return Ok((Lookup::Pending(Boundary::Descriptor), false));
        };
        let mut written = false;
        if self.clip_word(index, 8) != Some(generation) {
            let reference = self
                .clip_word(index, 4)
                .context("sampled clip reference unknown")?;
            let binding = source.resolve(file, reference)?;
            self.set_clip_cache(index, binding)?;
            if binding.is_some() {
                self.clip_write(index, 8, &generation.to_be_bytes())?;
            }
            written = true;
        }
        let Some(binding) = self.clip_cached(index) else {
            return Ok((
                if self.clip_word(index, 0xc) == Some(0) {
                    Lookup::Absent
                } else {
                    Lookup::Pending(Boundary::Descriptor)
                },
                written,
            ));
        };
        Ok((
            match source.body(file, binding)? {
                position::Body::Absent => Lookup::Absent,
                position::Body::Pending => Lookup::Pending(Boundary::Body),
                position::Body::Resident => Lookup::Resident {
                    file,
                    binding,
                    generation,
                },
            },
            written,
        ))
    }
}
