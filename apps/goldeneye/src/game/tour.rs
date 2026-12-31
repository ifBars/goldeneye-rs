//! Authored help for hidden Tutorial runs: it stands the first player at a
//! trigger and shoots the range's targets. The rest of such a run is ordinary
//! play, driven by `--dev-gameplay-input`.
use std::collections::VecDeque;

use anyhow::{Context, Result, ensure};
use ge_core::combat::Board;

use super::{
    presentation::{AimPoint, CameraSnapshot},
    split::PlayerPose,
};

const MAXIMUM_VISITS: usize = 64;
/// How far behind a trigger the player stands, looking along it.
const DISTANCE: f32 = 0.8;
/// Frames spent on one target, and between two trigger pulls.
const TARGET_PERIOD: u32 = 48;
const TRIGGER_PERIOD: u32 = 16;

/// Trigger rows to stand at, by mission frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Visits(VecDeque<(u64, u16)>);

fn visit(text: &str) -> Result<(u64, u16)> {
    let (frame, row) = text.split_once(':').context("expected FRAME:ROW")?;
    Ok((
        frame.parse().context("frame number")?,
        row.parse().context("trigger row")?,
    ))
}

impl Visits {
    pub fn parse(texts: &[String]) -> Result<Self> {
        ensure!(texts.len() <= MAXIMUM_VISITS, "too many visits");
        let mut visits = texts
            .iter()
            .map(|text| visit(text).with_context(|| format!("--dev-visit {text:?}")))
            .collect::<Result<Vec<_>>>()?;
        visits.sort_by_key(|&(frame, _)| frame);
        Ok(Self(visits.into()))
    }

    /// The next row, once `frame` mission frames have run.
    pub fn due(&self, frame: u64) -> Option<u16> {
        let (due, row) = self.0.front()?;
        (*due <= frame).then_some(*row)
    }

    /// The worker accepted the row `due` returned.
    pub fn sent(&mut self) {
        self.0.pop_front();
    }
}

/// Where a visitor of a trigger stands.
pub(super) fn before(trigger: PlayerPose) -> PlayerPose {
    let ([x, y, z], (sin, cos)) = (trigger.position, trigger.yaw.sin_cos());
    PlayerPose {
        position: [x - DISTANCE * sin, y, z - DISTANCE * cos],
        ..trigger
    }
}

#[derive(Debug, Default)]
pub(super) struct Marksman {
    frame: u32,
}

impl Marksman {
    /// Aims at one of the targets in turn, and says whether to pull the
    /// trigger. `None` while nothing waits for a shot.
    pub fn aim(&mut self, camera: &CameraSnapshot, targets: &[Board]) -> Option<(AimPoint, bool)> {
        self.frame = self.frame.wrapping_add(1);
        let turn = (self.frame / TARGET_PERIOD) as usize;
        let board = targets.get(turn.checked_rem(targets.len())?)?;
        let angles = |to: [f32; 3]| {
            let [x, y, z] = std::array::from_fn(|i| to[i] - camera.view.eye[i]);
            [x.atan2(z), y.atan2(x.hypot(z))]
        };
        let centre = std::array::from_fn(|i| (board.low[i] + board.high[i]) / 2.);
        let (aim, ahead) = (angles(centre), angles(camera.view.target));
        let point = AimPoint::Angles([aim[0] - ahead[0], aim[1] - ahead[1]]);
        Some((point, self.frame % TRIGGER_PERIOD < TRIGGER_PERIOD / 2))
    }
}

#[cfg(test)]
#[path = "tests/tour.rs"]
mod tests;
