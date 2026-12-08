//! The sampler owns its history; entry guards are a separate receipt.
use anyhow::{Context, Result};
use ge_core::{
    animation::script_child::sample::{Cursor, Stage},
    mission::player::components::temporary::Pending,
};
use serde::Serialize;
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sample {
    pub scope: u64,
    pub node: u64,
    pub slot: u8,
    pub stage: &'static str,
    pub pending_boundary: Option<String>,
    pub result: Option<u8>,
    pub selected_index: Option<usize>,
    pub fraction_bits: Option<u32>,
    pub key_reads: usize,
    pub record_cache_written: bool,
    pub generation: Option<u32>,
    pub animation: Option<(u32, u32)>,
    pub frame: Option<u32>,
    pub format_flags: Option<u32>,
    pub bone_mask: Option<[u32; 4]>,
    pub cache_hit: Option<bool>,
    pub decode_work: Option<(usize, usize, usize)>,
    pub rotations: usize,
    pub unverified_rotations: usize,
    pub animation_translations: usize,
    pub fallback_translations: usize,
    pub root_y_scale_bits: Option<u32>,
    pub locals_digest: Option<String>,
    pub state_sha256: String,
}
pub(super) fn build(cursor: &Cursor, owner: &Pending) -> Result<Sample> {
    let t = cursor.trace();
    anyhow::ensure!(
        owner
            .animator()
            .node_ids()
            .links(cursor.node())
            .context("sample receipt lost its actual node slot")?
            .slot
            == cursor.slot(),
        "sample receipt changed actual slot"
    );
    Ok(Sample {
        scope: cursor.scope(),
        node: cursor.node().get(),
        slot: cursor.slot(),
        stage: match cursor.stage() {
            Stage::Skeleton => "skeleton",
            Stage::Masks => "masks",
            Stage::Fade => "fade",
            Stage::Coordinate => "coordinate",
            Stage::Select => "select",
            Stage::Wrapper => "wrapper",
            Stage::Pair => "pair",
            Stage::Descriptor => "descriptor",
            Stage::Facts => "facts",
            Stage::Request => "request",
            Stage::Frame => "frame",
            Stage::Interpolation => "interpolation",
            Stage::Alternate => "alternate",
            Stage::Consumer => "consumer",
            Stage::SourceSkin => "source_skin",
            Stage::TargetSkin => "target_skin",
            Stage::Locals => "locals",
            Stage::Mask => "mask",
            Stage::Auxiliary => "auxiliary",
            Stage::Flags => "flags",
            Stage::Secondary => "secondary",
            Stage::Postprocess => "postprocess",
            Stage::Returned(_) => "returned",
        },
        pending_boundary: t.pending.map(|b| format!("{b:?}")),
        result: cursor.returned(),
        selected_index: t.selected_index,
        fraction_bits: t.fraction_bits,
        key_reads: t.key_reads,
        record_cache_written: t.record_cache_written,
        generation: t.generation,
        animation: t.animation,
        frame: t.frame,
        format_flags: t.format_flags,
        bone_mask: t.bone_mask,
        cache_hit: t.cache_hit,
        decode_work: t.decode_work,
        rotations: t.rotations,
        unverified_rotations: t.unverified_rotations,
        animation_translations: t.animation_translations,
        fallback_translations: t.fallback_translations,
        root_y_scale_bits: t.root_y_scale_bits,
        locals_digest: t.locals_digest.map(|d| format!("{d:016x}")),
        state_sha256: super::super::super::super::super::words(
            b"ge_temporary_sample_v1\0",
            |emit| cursor.visit_state_words(emit),
        ),
    })
}
