use super::*;
fn optional(value: Option<u32>, emit: &mut impl FnMut(u32)) {
    emit(u32::from(value.is_some()));
    if let Some(value) = value {
        emit(value);
    }
}
fn stage_word(stage: Stage) -> u32 {
    match stage {
        Stage::Returned(byte) => 0x100 | u32::from(byte),
        other => other.ordinal(),
    }
}
impl Stage {
    fn ordinal(self) -> u32 {
        match self {
            Self::Skeleton => 0,
            Self::Masks => 1,
            Self::Fade => 2,
            Self::Coordinate => 3,
            Self::Select => 4,
            Self::Wrapper => 5,
            Self::Pair => 6,
            Self::Descriptor => 7,
            Self::Facts => 8,
            Self::Request => 9,
            Self::Frame => 10,
            Self::Interpolation => 11,
            Self::Alternate => 12,
            Self::Consumer => 13,
            Self::SourceSkin => 14,
            Self::TargetSkin => 15,
            Self::Locals => 16,
            Self::Mask => 17,
            Self::Auxiliary => 18,
            Self::Flags => 19,
            Self::Secondary => 20,
            Self::Postprocess => 21,
            Self::Returned(_) => 22,
        }
    }
}
impl Trace {
    /// Counts, identities and digests only; never decoded or committed lanes.
    pub fn visit_state_words(&self, emit: &mut impl FnMut(u32)) {
        optional(self.selected_index.map(|i| i as u32), emit);
        optional(self.fraction_bits, emit);
        emit(self.key_reads as u32);
        emit(u32::from(self.record_cache_written));
        optional(self.generation, emit);
        emit(u32::from(self.animation.is_some()));
        if let Some((file, reference)) = self.animation {
            emit(file);
            emit(reference);
        }
        optional(self.frame, emit);
        optional(self.format_flags, emit);
        emit(u32::from(self.bone_mask.is_some()));
        for word in self.bone_mask.unwrap_or_default() {
            emit(word);
        }
        optional(self.cache_hit.map(u32::from), emit);
        let (records, keys, coefficients) = self.decode_work.unwrap_or_default();
        emit(u32::from(self.decode_work.is_some()));
        for count in [
            records,
            keys,
            coefficients,
            self.rotations,
            self.unverified_rotations,
            self.animation_translations,
            self.fallback_translations,
        ] {
            emit(count as u32);
        }
        optional(self.root_y_scale_bits, emit);
        let digest = self.locals_digest.unwrap_or_default();
        emit(u32::from(self.locals_digest.is_some()));
        emit((digest >> 32) as u32);
        emit(digest as u32);
        optional(self.pending.map(|b| b as u32), emit);
    }
}
impl Cursor {
    pub fn visit_state_words(&self, mut emit: impl FnMut(u32)) {
        emit(1);
        emit((self.scope >> 32) as u32);
        emit(self.scope as u32);
        emit((self.node.get() >> 32) as u32);
        emit(self.node.get() as u32);
        emit(u32::from(self.slot));
        emit(stage_word(self.stage));
        self.trace.visit_state_words(&mut emit);
    }
}
