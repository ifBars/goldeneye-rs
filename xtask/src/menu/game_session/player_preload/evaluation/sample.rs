//! A sampling cursor is distinct from its immutable dispatch guard.
use super::*;
pub(super) fn validate(s: &Value, e: &Value, t: &Value) -> Result<()> {
    closed(
        s,
        &[
            "scope",
            "node",
            "slot",
            "stage",
            "pending_boundary",
            "result",
            "selected_index",
            "fraction_bits",
            "key_reads",
            "record_cache_written",
            "generation",
            "animation",
            "frame",
            "format_flags",
            "bone_mask",
            "cache_hit",
            "decode_work",
            "rotations",
            "unverified_rotations",
            "animation_translations",
            "fallback_translations",
            "root_y_scale_bits",
            "locals_digest",
            "state_sha256",
        ],
    )?;
    ensure!(
        s["scope"] == e["ordinal"]
            && count(s, "node")? > 0
            && s["slot"] == 0
            && hash(&s["state_sha256"])
            && matches!(
                s["stage"].as_str(),
                Some(
                    "skeleton"
                        | "masks"
                        | "fade"
                        | "coordinate"
                        | "select"
                        | "wrapper"
                        | "pair"
                        | "descriptor"
                        | "facts"
                        | "request"
                        | "frame"
                        | "interpolation"
                        | "alternate"
                        | "consumer"
                        | "source_skin"
                        | "target_skin"
                        | "locals"
                        | "mask"
                        | "auxiliary"
                        | "flags"
                        | "secondary"
                        | "postprocess"
                        | "returned"
                )
            ),
        "sampler scope/node/stage differs"
    );
    ensure!(
        e["guards"]
            .as_array()
            .context("sample entry guards absent")?
            .iter()
            .any(|g| g["node"] == s["node"]
                && g["result"].is_null()
                && g["pending_boundary"] == "Sampling"
                && g["animator_reference_read"] == true
                && g["animator_reference"] == t["reference"]),
        "sampler lacks its actual dispatch guard"
    );
    ensure!(
        s["record_cache_written"].is_boolean()
            && (s["cache_hit"].is_null() || s["cache_hit"].is_boolean())
            && (s["selected_index"].is_null()
                || s["selected_index"]
                    .as_u64()
                    .is_some_and(|i| t["script"]["clips"]
                        .as_array()
                        .is_some_and(|a| i < a.len() as u64)))
            && (s["result"].is_null() || s["result"].as_u64().is_some_and(|b| b <= 1))
            && (s["result"].is_null() == (s["stage"] != "returned")),
        "sampler result/cache/index malformed"
    );
    for k in [
        "fraction_bits",
        "generation",
        "frame",
        "format_flags",
        "root_y_scale_bits",
    ] {
        ensure!(s[k].is_null() || word(&s[k]), "sampler word malformed");
    }
    for k in [
        "key_reads",
        "rotations",
        "unverified_rotations",
        "animation_translations",
        "fallback_translations",
    ] {
        count(s, k)?;
    }
    ensure!(
        count(s, "key_reads")? <= 65536
            && count(s, "unverified_rotations")? <= count(s, "rotations")?
            && count(s, "rotations")? <= count(t, "bones")?,
        "sampler precision/bone bound differs"
    );
    if !s["animation"].is_null() {
        let a = s["animation"]
            .as_array()
            .filter(|a| a.len() == 2)
            .context("sample animation key malformed")?;
        ensure!(
            a.iter().all(word) && !s["generation"].is_null() && !s["selected_index"].is_null(),
            "sample animation lacks resident generation/record"
        );
        let record = &t["script"]["clips"][count(s, "selected_index")? as usize];
        ensure!(
            a[0] == record["file"] && a[1] == record["reference"],
            "sample animation differs from actual selected clip"
        );
    }
    if !s["bone_mask"].is_null() {
        ensure!(
            s["bone_mask"]
                .as_array()
                .is_some_and(|a| a.len() == 4 && a.iter().all(word)),
            "sample bone mask malformed"
        );
    }
    if !s["decode_work"].is_null() {
        let work = s["decode_work"]
            .as_array()
            .filter(|a| a.len() == 3)
            .context("sample decode work malformed")?;
        ensure!(
            work.iter().all(|n| n.as_u64().is_some())
                && !s["cache_hit"].is_null()
                && !s["frame"].is_null()
                && s["format_flags"] == 0
                && !s["animation"].is_null()
                && !s["bone_mask"].is_null(),
            "sample decode lacks actual request/cache binding"
        );
    }
    if !s["locals_digest"].is_null() {
        ensure!(
            s["locals_digest"]
                .as_str()
                .is_some_and(|d| d.len() == 16 && d.bytes().all(|c| c.is_ascii_hexdigit()))
                && !s["decode_work"].is_null()
                && count(s, "rotations")? == count(t, "bones")?
                && count(s, "animation_translations")? + count(s, "fallback_translations")?
                    == count(t, "bones")?
                && !s["root_y_scale_bits"].is_null(),
            "sample locals lack complete decoded/skin candidate"
        );
    } else {
        ensure!(
            s["rotations"] == 0
                && s["unverified_rotations"] == 0
                && s["animation_translations"] == 0
                && s["fallback_translations"] == 0
                && s["root_y_scale_bits"].is_null(),
            "unsampled prefix invents locals"
        );
    }
    if s["result"] == 1 {
        ensure!(
            !s["locals_digest"].is_null() && s["pending_boundary"].is_null(),
            "successful sample lacks completed consumer"
        );
    }
    if s["stage"] == "returned" {
        ensure!(
            s["pending_boundary"].is_null(),
            "returned sample retains pending provider"
        );
    }
    if !s["pending_boundary"].is_null() {
        ensure!(
            matches!(
                s["pending_boundary"].as_str(),
                Some(
                    "AnimatorState"
                        | "ChildState"
                        | "Coordinate"
                        | "Wrapper"
                        | "Descriptor"
                        | "Body"
                        | "SourceSkin"
                        | "TargetSkin"
                        | "RecordForm"
                        | "LodMask"
                        | "Fade"
                        | "TwoClip"
                        | "FrameCount"
                        | "Format"
                        | "Auxiliary"
                        | "FrameInterpolation"
                        | "AlternateAnimation"
                        | "AlternateConsumer"
                        | "DifferentSkin"
                        | "PartialMask"
                        | "SecondaryClips"
                        | "ComponentPostprocess"
                )
            ),
            "unknown sampler boundary"
        );
    }
    Ok(())
}
