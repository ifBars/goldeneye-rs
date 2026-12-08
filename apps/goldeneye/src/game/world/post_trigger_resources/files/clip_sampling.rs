//! Resident clip/skin facts for the temporary's frame sampler. Both bindings are
//! the retained component and skin wrappers; every answer is a lazy checked read
//! of a file's logically resident base. Cached tail bytes are never residency,
//! the source's NULL results are returned only where the source returns NULL, and
//! anything this provider cannot answer is `Pending`/`Unknown` or an error.
use super::*;
use ge_assets::skeletal_animation::live::{BodyState, LiveBody};
use ge_core::{
    animation::{
        context::SkinKey,
        frame,
        scratch::evaluation::Read,
        script_child::{
            position::{Binding as AnimationBinding, Body},
            sample::{AnimationFacts, Budget, ClipSource, Residency, SkinPair, SkinVectors},
        },
    },
    mission::player::components::{
        ResourceBinding,
        temporary::{SkinBody, SkinDescriptor, SkinLookup, SkinSource},
    },
};

/// The sampler reads default translations of at most this many bones; it is the
/// decoder's representable bone count, not a claim about the skin.
const SKIN_BONE_LIMIT: usize = 128;
/// Host work bounds (not source constants): the decoder's own bone limit, the
/// diagnostic raw-frame decode budgets, and clip-key reads for up to 255 clips.
const BUDGET: Budget = Budget {
    frame: frame::Budget {
        scalar_records: 4096,
        keys: 65_536,
        coefficients: 65_536,
    },
    keys: 1024,
    bones: SKIN_BONE_LIMIT,
};

pub(crate) struct TemporarySamplingSource<'a> {
    component: &'a FileBinding,
    skin: &'a FileBinding,
}
impl FileBinding {
    /// `self` is the temporary's actual component wrapper; `skin` is the
    /// retained binding of its actual primary skin file. Reads nothing yet.
    pub(crate) fn temporary_sampling_source<'a>(
        &'a self,
        skin: &'a FileBinding,
    ) -> TemporarySamplingSource<'a> {
        TemporarySamplingSource {
            component: self,
            skin,
        }
    }
}
impl<'a> TemporarySamplingSource<'a> {
    fn component_file(&self, file: u32, what: &str) -> Result<&'a FileBinding> {
        ensure!(
            file == self.component.file(),
            "{what} file owner differs from the retained component wrapper"
        );
        Ok(self.component)
    }
    /// A skin pair may name either retained file: the skeleton's skin file or the
    /// animation's own wrapper (descriptor skin reference). Any other file has no
    /// retained owner here.
    fn skin_owner(&self, file: u32) -> Result<&'a FileBinding> {
        if file == self.skin.file() {
            Ok(self.skin)
        } else if file == self.component.file() {
            Ok(self.component)
        } else {
            anyhow::bail!("skin file owner is not a retained wrapper")
        }
    }
    fn resident(&self, file: u32, binding: AnimationBinding) -> Result<LiveBody<'a>> {
        let owner = self.component_file(file, "animation body")?;
        match owner.source.base_animation_body(binding.directory_index)? {
            BodyState::Resident(body) => Ok(body),
            BodyState::Absent | BodyState::NotResident => {
                anyhow::bail!("animation facts require a logically resident body")
            }
        }
    }
}
impl SkinSource for TemporarySamplingSource<'_> {
    fn lookup(&mut self, primary: ResourceBinding) -> Result<SkinLookup> {
        self.skin.evaluation_skin().lookup(primary)
    }
    fn generation(&mut self, primary: ResourceBinding) -> Result<u32> {
        self.skin.evaluation_skin().generation(primary)
    }
    fn body(&mut self, descriptor: SkinDescriptor) -> Result<SkinBody> {
        self.skin.evaluation_skin().body(descriptor)
    }
}
impl ClipSource for TemporarySamplingSource<'_> {
    fn budget(&self) -> Budget {
        BUDGET
    }
    fn wrapper(&mut self, file: u32) -> Result<Residency> {
        Ok(if file == self.component.file() {
            Residency::Resident
        } else {
            // No second retained owner exists here; unknown is not absence.
            Residency::Pending
        })
    }
    fn generation(&mut self, file: u32) -> Result<Option<u32>> {
        Ok((file == self.component.file()).then_some(self.component.source.generation))
    }
    fn resolve(&mut self, file: u32, reference: u32) -> Result<Option<AnimationBinding>> {
        let owner = self.component_file(file, "animation metadata")?;
        Ok(owner
            .source
            .base_animation_binding(reference)?
            .map(|binding| AnimationBinding {
                directory_index: binding.directory_index,
            }))
    }
    fn body(&mut self, file: u32, binding: AnimationBinding) -> Result<Body> {
        let owner = self.component_file(file, "animation body")?;
        Ok(
            match owner.source.base_animation_body(binding.directory_index)? {
                BodyState::Absent => Body::Absent,
                BodyState::NotResident => Body::Pending,
                BodyState::Resident(_) => Body::Resident,
            },
        )
    }
    fn animation(&mut self, file: u32, binding: AnimationBinding) -> Result<AnimationFacts> {
        let body = self.resident(file, binding)?;
        let layout = body.layout()?;
        Ok(AnimationFacts {
            frames: layout.frame_count,
            word10: body.format_word()?,
            self_index: body.self_index()?,
            partner_wrapper: body.alternate_wrapper()?,
            partner_reference: body.alternate_reference()?,
            skin_reference: body.skin_reference_raw()?,
            rotation_count: layout.rotation_channels,
            translation_mask: layout.translation_mask,
            auxiliary_count: layout.auxiliary_channels,
            // Body +0x80: the consumer tests it AFTER the primary sample, so it is a
            // separate raw fact, never derived from the channel count above.
            auxiliary_word: body.auxiliary_word()?,
            root_bias_bits: body.root_bias_bits()?,
        })
    }
    fn payload(&mut self, file: u32, binding: AnimationBinding) -> Result<&[u8]> {
        self.resident(file, binding)?.payload()
    }
    fn skin(&mut self, pair: SkinPair) -> Result<Read<Option<SkinVectors>>> {
        let owner = self.skin_owner(pair.file)?;
        if (pair.reference >> 24) & 0x7f != 0x0d {
            return Ok(Read::Unknown); // real remapping provider required
        }
        let Some(binding) = owner.source.base_skin_reference(pair.reference)? else {
            return Ok(Read::Known(None)); // source NULL descriptor
        };
        if binding.raw_section() & 0x7fff != 0 {
            return Ok(Read::Unknown);
        }
        let body = owner
            .source
            .base_skin_body(pair.reference)?
            .context("skin body disappeared")?;
        ensure!(
            body.file() == pair.file
                && body.reference() == pair.reference
                && body.directory_index() == binding.directory_index()
                && body.stored_hash() == binding.hash(),
            "skin body binding changed"
        );
        let vectors = owner
            .source
            .base_skin_translations(&body, SKIN_BONE_LIMIT)?;
        let auxiliary_count = owner.source.base_skin_auxiliary_count(&body)?;
        Ok(Read::Known(Some(SkinVectors {
            key: SkinKey {
                file: pair.file,
                skin: body.stored_hash(),
            },
            vectors,
            auxiliary_count,
        })))
    }
}

#[cfg(test)]
#[path = "clip_sampling/tests.rs"]
mod tests;
