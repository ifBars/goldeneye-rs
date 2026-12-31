//! One player's match display, laid out like the original's for a view that is
//! half of a split screen or a whole screen. `docs/match-display.md` lists what
//! is original, inferred and authored.
//!
//! Positions are in heights of the view; `width` is the view's width in them.
use super::{PlayerStatus, Scene, Text, draw};
use crate::hud::{Art, Face, SOLID};
use ge_core::{
    combat::Ammo,
    hud::player::{Elevation, Kill, low_health_opacity, ring},
    versus::{EndingChoice, MatchResult, Radar, Standing, VersusStatus},
};
use ge_render::frontend::Layer;

const WHITE: [f32; 3] = [1.; 3];
const RED: [f32; 3] = [1., 64. / 255., 64. / 255.];
const RING: [f32; 3] = [193. / 255., 36. / 255., 0.];
/// Authored: marks the player's own scoreboard row.
const OWN_ROW: [f32; 3] = [1., 216. / 255., 105. / 255.];
const SHADOW: f32 = 0.6;

/// A split view wider than this is a top or bottom half. How the original lays
/// out a left or right half is not known; it gets the whole screen's layout.
const SHORT_VIEW: f32 = 2.;

/// The original stretches full-view overlays made for a 4:3 view.
const OVERLAY_ASPECT: f32 = 4. / 3.;

const CLOCK_HURRY: f32 = 20.;
const CLOCK_LAST: f32 = 5.;
const CLOCK_FLASH: f32 = 0.3;

const DEATH_NOTE_SECONDS: f32 = 2.5;
const DEATH_FADE: [f32; 2] = [3.3, 4.];
/// Authored: how long the note takes to fade at its end, and how strong the red
/// over a dead player's view is and how fast it comes.
const DEATH_NOTE_FADE: f32 = 0.5;
const DEATH_RED: f32 = 0.4;
const DEATH_RED_SECONDS: f32 = 0.2;

const END_DIM_SECONDS: f32 = 2.;
/// Authored: how dark the view gets behind the result.
const END_DIM: f32 = 0.6;
const RESULT_SECONDS: f32 = 4.;
const FINAL_BOARD_SECONDS: f32 = 5.;

/// Where things go: fractions of the view, and sizes in its height.
struct Layout {
    radar: [f32; 2],
    radar_radius: f32,
    /// Top and height of the ammunition numbers.
    ammo: [f32; 2],
    /// The slash between the numbers, as a fraction of the width. `None` is the
    /// original's place, which depends on the picture's shape.
    slash: Option<f32>,
    prompt: [f32; 2],
    clock_left: f32,
    clock_top: f32,
    clock_height: f32,
    /// Top of the lowest message and the distance between two.
    messages: [f32; 2],
    messages_left: f32,
    board_row: f32,
}

const HALF: Layout = Layout {
    radar: [0.903, 0.689],
    radar_radius: 0.175,
    ammo: [0.795, 0.12],
    slash: None,
    prompt: [0.65, 0.535],
    clock_left: 0.05,
    clock_top: 0.05,
    clock_height: 0.09,
    messages: [0.6, 0.08],
    messages_left: 0.05,
    board_row: 16. / 240.,
};
const WHOLE: Layout = Layout {
    radar: [0.86, 0.765],
    radar_radius: 0.125,
    ammo: [0.84, 0.06],
    slash: None,
    prompt: [0.65, 0.535],
    clock_left: 0.05,
    clock_top: 0.07,
    clock_height: 0.05,
    messages: [0.64, 0.04],
    messages_left: 0.05,
    board_row: 16. / 480.,
};
/// Authored, for a phone on its side: everything sits between the page's
/// Settings button, its stick and its other buttons.
const PHONE: Layout = Layout {
    radar: [0.27, 0.135],
    radar_radius: 0.115,
    ammo: [0.11, 0.07],
    slash: Some(0.42),
    prompt: [0.35, 0.21],
    clock_left: 0.36,
    clock_top: 0.03,
    clock_height: 0.06,
    messages: [0.42, 0.055],
    messages_left: 0.27,
    board_row: 16. / 300.,
};
/// Authored, for an upright phone: a band under the page's top buttons.
const PHONE_UPRIGHT: Layout = Layout {
    radar: [0.22, 0.2],
    radar_radius: 0.07,
    ammo: [0.175, 0.045],
    slash: Some(0.6),
    prompt: [0.5, 0.235],
    clock_left: 0.5,
    clock_top: 0.125,
    clock_height: 0.035,
    messages: [0.36, 0.03],
    messages_left: 0.42,
    board_row: 16. / 480.,
};

/// Half extents of a radar mark on this floor, on another one and on the rim.
const BLIP_HALF: f32 = 0.0255;
const FLOOR_BLIP_HALF: f32 = 0.025;
const RIM_BLIP_HALF: f32 = 0.0205;

fn with(color: [f32; 3], opacity: f32) -> [f32; 4] {
    [color[0], color[1], color[2], opacity]
}

struct Sheet<'a, T> {
    out: &'a mut Vec<Layer>,
    scene: &'a Scene<'a>,
    layout: &'static Layout,
    width: f32,
    text: &'a T,
}

pub fn layers(out: &mut Vec<Layer>, status: &PlayerStatus, scene: &Scene, text: &impl Text) {
    let Some(versus) = &status.versus else {
        return;
    };
    let mut sheet = Sheet {
        out,
        scene,
        layout: match (scene.phone, scene.split) {
            (true, _) if scene.width() < 1. => &PHONE_UPRIGHT,
            (true, _) => &PHONE,
            (false, true) if scene.width() > SHORT_VIEW => &HALF,
            _ => &WHOLE,
        },
        width: scene.width(),
        text,
    };
    let alive = versus.death.is_none() && versus.result.is_none();
    if alive {
        sheet.health(status.health.unwrap_or(1.));
        sheet.damage_marks(status);
        if versus.radar != Radar::Off {
            sheet.radar(status);
        }
        if let Some(ammo) = status.ammo {
            sheet.ammo(ammo);
        }
    }
    sheet.death(versus);
    if versus.result.is_none() {
        sheet.clock(versus);
    }
    sheet.messages(status);
    sheet.result(versus);
    let ended = versus
        .ended_seconds
        .is_some_and(|seconds| seconds >= FINAL_BOARD_SECONDS);
    let opacity = if ended {
        1.
    } else {
        status.display.scoreboard_opacity()
    };
    if opacity > 0. {
        sheet.scoreboard(versus, opacity);
    }
    sheet.proceed(status, versus.ending);
}

/// The dot and four arms around the aim point.
pub fn reticle(out: &mut Vec<Layer>, status: &PlayerStatus, centre: [f32; 2]) {
    let color = with(
        if status.display.on_enemy() {
            RED
        } else {
            WHITE
        },
        1.,
    );
    // The dot's quad stands on its corner, 0.0229 from the centre.
    let dot = 0.0229 * std::f32::consts::FRAC_1_SQRT_2;
    out.push(draw::stamp(
        Art::ReticleDot.texture(),
        centre,
        [0.; 2],
        [dot; 2],
        std::f32::consts::FRAC_PI_4,
        color,
    ));
    let Some(gap) = status.display.reticle_gap() else {
        return;
    };
    let half = ge_core::hud::player::ARM_LENGTH * 0.5;
    for quarter in 0..4 {
        out.push(draw::stamp(
            Art::ReticleArm.texture(),
            centre,
            [-gap - half, 0.],
            [half; 2],
            quarter as f32 * std::f32::consts::FRAC_PI_2,
            color,
        ));
    }
    let hit = status.display.hit_opacity();
    if hit > 0. {
        out.push(draw::stamp(
            Art::HitMarker.texture(),
            centre,
            [0.; 2],
            [0.0284; 2],
            0.,
            with(WHITE, hit),
        ));
    }
}

impl<T: Text> Sheet<'_, T> {
    /// `[height, most]`: the line's height and its greatest width.
    fn line(
        &mut self,
        face: Face,
        line: &str,
        align: f32,
        [x, top]: [f32; 2],
        [height, most]: [f32; 2],
        color: [f32; 4],
    ) {
        let off = height * 0.06;
        let shadow = [0., 0., 0., SHADOW * color[3]];
        for (off, color) in [(off, shadow), (0., color)] {
            (self.text)(
                self.out,
                face,
                line,
                align,
                [x + off, top + off],
                height,
                most,
                color,
            );
        }
    }

    fn cover(&mut self, color: [f32; 4]) {
        let rect = [0., 0., self.width, 1.];
        crate::menu::view::sprite(self.out, SOLID, rect, color);
    }

    fn health(&mut self, health: f32) {
        let centre = [self.width * 0.5, 0.5];
        let stretch = self.width / OVERLAY_ASPECT;
        if let Some(ring) = ring(health) {
            let size = |[x, y]: [f32; 2]| [x * stretch * ring.scale, y * ring.scale];
            self.out.push(draw::frame(
                centre,
                size([0.0995, 0.084]),
                size([0.734, 0.585]),
                with(RING, ring.opacity),
            ));
        }
        let opacity = low_health_opacity(health);
        if opacity > 0. {
            // One quarter, with its top left corner at each corner of the view.
            let half = [0.707 * stretch, 0.503];
            for [x, y] in [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]] {
                let corner = |along: [f32; 2]| {
                    draw::vertex(
                        [
                            centre[0] + x * half[0] * (1. - along[0]),
                            centre[1] + y * half[1] * (1. - along[1]),
                        ],
                        along,
                        with(WHITE, opacity),
                    )
                };
                let [a, b, c, d] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(corner);
                self.out
                    .push(draw::mesh(Art::LowHealth.texture(), vec![a, b, c, a, c, d]));
            }
        }
    }

    fn damage_marks(&mut self, status: &PlayerStatus) {
        for mark in status.display.damage_marks() {
            self.out.push(draw::stamp(
                Art::DamageMark.texture(),
                [self.width * 0.5, 0.5],
                [0., -0.238],
                [0.1992, 0.062],
                mark.heading - self.scene.heading,
                with([1., 0., 0.], mark.opacity),
            ));
        }
    }

    fn radar(&mut self, status: &PlayerStatus) {
        let radius = self.layout.radar_radius;
        // A narrow view would cut the disc off.
        let centre = [
            (self.layout.radar[0] * self.width).min(self.width - radius),
            self.layout.radar[1],
        ];
        self.out
            .push(draw::disc(centre, radius, [0., 0., 0., 0.67]));
        // Blip sizes are given for the half view's disc.
        let scale = radius / HALF.radar_radius;
        let (sin, cos) = self.scene.heading.sin_cos();
        for blip in status.display.blips() {
            let [x, z] = blip.offset;
            let (right, ahead) = (x * cos - z * sin, x * sin + z * cos);
            let at = [centre[0] + right * radius, centre[1] - ahead * radius];
            let (art, half, angle) = match (blip.on_rim, blip.elevation) {
                (true, _) => (Art::ArrowBlip, RIM_BLIP_HALF, right.atan2(ahead)),
                (_, Elevation::Level) => (Art::Blip, BLIP_HALF, 0.),
                (_, Elevation::Above) => (Art::ArrowBlip, FLOOR_BLIP_HALF, 0.),
                (_, Elevation::Below) => (Art::ArrowBlip, FLOOR_BLIP_HALF, std::f32::consts::PI),
            };
            self.out.push(draw::stamp(
                art.texture(),
                at,
                [0.; 2],
                [half * scale; 2],
                angle,
                with(RED, blip.opacity),
            ));
        }
    }

    /// The clip and the reserve on either side of a slash.
    fn ammo(&mut self, ammo: Ammo) {
        let [top, height] = self.layout.ammo;
        // The slash is at 0.15 of a 4:3 picture and 0.128 of a wide one.
        let halves = std::ptr::eq(self.layout, &HALF);
        let picture = self.width * if halves { 0.5 } else { 1. };
        let original = if picture > 1.5 { 0.128 } else { 0.15 };
        let slash = self.width * self.layout.slash.unwrap_or(original);
        let white = with(WHITE, 1.);
        let side = height * 0.25;
        let clip = ammo.magazine.to_string();
        let reserve = ammo.reserve.to_string();
        self.line(
            Face::Text,
            &clip,
            1.,
            [slash - side, top],
            [height, self.width * 0.9],
            white,
        );
        self.line(
            Face::Text,
            "/",
            0.5,
            [slash, top],
            [height, self.width * 0.9],
            white,
        );
        self.line(
            Face::Text,
            &reserve,
            0.,
            [slash + side, top],
            [height, self.width * 0.9],
            white,
        );
        // When the original shows each prompt is not known.
        let words = self.scene.words;
        let prompt = match (ammo.magazine, ammo.reserve) {
            (0, 0) => &words.no_ammo,
            (0, _) => &words.reload,
            (_, 0) => &words.low_ammo,
            _ => return,
        };
        let height = self.layout.messages[1] * 0.9;
        let [left, top] = self.layout.prompt;
        let position = [self.width * left, top];
        self.line(
            Face::Prompt,
            prompt,
            0.,
            position,
            [height, self.width * 0.9],
            white,
        );
    }

    fn clock(&mut self, versus: &VersusStatus) {
        let Some(remaining) = versus.remaining_seconds else {
            return;
        };
        // Whole seconds, rounded up so that zero means time is out.
        let whole = remaining.max(0.).ceil();
        let flash = remaining <= CLOCK_HURRY && whole - remaining < CLOCK_FLASH;
        let color = with(if flash { RED } else { WHITE }, 1.);
        let size = if remaining <= CLOCK_LAST { 1.5 } else { 1. };
        let whole = whole as u32;
        let clock = format!("{}:{:02}", whole / 60, whole % 60);
        let position = [self.width * self.layout.clock_left, self.layout.clock_top];
        let height = self.layout.clock_height * size;
        self.line(
            Face::Text,
            &clock,
            0.,
            position,
            [height, self.width * 0.9],
            color,
        );
    }

    fn name(&self, slot: usize) -> String {
        self.scene
            .names
            .get(slot)
            .cloned()
            .unwrap_or_else(|| format!("Player {}", slot + 1))
    }

    fn messages(&mut self, status: &PlayerStatus) {
        let [bottom, pitch] = self.layout.messages;
        let left = self.layout.messages_left;
        let most = self.width * (0.95 - left);
        let lines: Vec<_> = status.display.kills().collect();
        for (back, (Kill { killer, victim }, opacity)) in lines.into_iter().rev().enumerate() {
            let victim = self.name(victim);
            // The original puts an icon for the cause between the names.
            let line = match killer {
                Some(killer) => format!("{} eliminated {victim}", self.name(killer)),
                None => format!("{victim} died"),
            };
            let position = [self.width * left, bottom - back as f32 * pitch];
            let color = with(WHITE, opacity);
            self.line(Face::Text, &line, 0., position, [pitch * 0.85, most], color);
        }
    }

    /// Who did it, over a red view that fades to black before the respawn.
    fn death(&mut self, versus: &VersusStatus) {
        let Some(death) = versus.death else {
            return;
        };
        let red = DEATH_RED * (death.seconds / DEATH_RED_SECONDS).clamp(0., 1.);
        self.cover(with([0.6, 0., 0.], red));
        let [from, to] = DEATH_FADE;
        let black = ((death.seconds - from) / (to - from)).clamp(0., 1.);
        if black > 0. {
            self.cover([0., 0., 0., black]);
        }
        let opacity = ((DEATH_NOTE_SECONDS - death.seconds) / DEATH_NOTE_FADE).min(1.);
        if opacity > 0. {
            let words = self.scene.words;
            let line = match death.killer {
                Some(killer) => words.killed_by.replacen("%s", &self.name(killer), 1),
                None => words.killed_yourself.clone(),
            };
            let position = [self.width * 0.5, 0.25];
            self.line(
                Face::Text,
                &line,
                0.5,
                position,
                [0.1, self.width * 0.9],
                with(WHITE, opacity),
            );
        }
    }

    fn result(&mut self, versus: &VersusStatus) {
        let (Some(result), Some(seconds)) = (versus.result, versus.ended_seconds) else {
            return;
        };
        let dim = END_DIM * (seconds / END_DIM_SECONDS).min(1.);
        self.cover([0., 0., 0., dim]);
        if seconds >= RESULT_SECONDS {
            return;
        }
        let words = self.scene.words;
        let banner = match result {
            MatchResult::Won => &words.won,
            MatchResult::Lost => &words.lost,
            MatchResult::Draw => &words.drawn,
        };
        let middle = self.width * 0.5;
        let white = with(WHITE, 1.);
        self.line(
            Face::Result,
            banner,
            0.5,
            [middle, 0.3],
            [0.2, self.width * 0.9],
            white,
        );
        let leader = ranked(versus).first().map(|(slot, _)| *slot);
        if let (Some(leader), true) = (leader, result != MatchResult::Draw) {
            let line = format!("{} wins", self.name(leader));
            self.line(
                Face::Text,
                &line,
                0.5,
                [middle, 0.54],
                [0.09, self.width * 0.9],
                white,
            );
        }
    }

    /// The way out of the final scoreboard. The words are ours.
    fn proceed(&mut self, status: &PlayerStatus, choice: EndingChoice) {
        let line = match (choice, status.confirm) {
            // A phone's page has its own button for this.
            (EndingChoice::Open, _) if self.scene.phone => return,
            (EndingChoice::Open, Some(button)) => format!("{button}  Continue"),
            (EndingChoice::Made, _) => "Waiting for the other player".to_owned(),
            _ => return,
        };
        let height = self.layout.messages[1];
        // The page's button covers the bottom quarter of a phone.
        let top = if self.scene.phone { 0.66 } else { 0.85 };
        self.line(
            Face::Prompt,
            &line,
            0.5,
            [self.width * 0.5, top],
            [height, self.width * 0.9],
            with(WHITE, 1.),
        );
    }

    fn scoreboard(&mut self, versus: &VersusStatus, opacity: f32) {
        let ranked = ranked(versus);
        let row = self.layout.board_row;
        let height = row * 0.85;
        let top = 0.5 - row * (ranked.len() + 1) as f32 * 0.5;
        // The original gives it 0.4 of the width. A narrow view needs more.
        let wide = (self.width * 0.4).max(row * 20.).min(self.width * 0.9);
        let left = (self.width - wide) * 0.5;
        crate::menu::view::sprite(
            self.out,
            SOLID,
            [
                left - row * 0.5,
                top - row * 0.5,
                wide + row,
                row * (ranked.len() + 2) as f32,
            ],
            [0., 0., 0., 0.7 * opacity],
        );
        let words = self.scene.words;
        // Lives take a column of their own where the match counts them.
        let lives = ranked.iter().any(|(_, row)| row.lives.is_some());
        let mut head = [&words.name, &words.kills, &words.deaths, &words.score]
            .map(String::clone)
            .to_vec();
        if lives {
            // Authored, so it follows the case of the disc's words.
            let capitals = !words.score.contains(char::is_lowercase);
            head.push(if capitals { "LIVES" } else { "Lives" }.to_owned());
        }
        let rows = std::iter::once((head, WHITE)).chain(ranked.into_iter().map(|(slot, row)| {
            let color = if slot == versus.slot { OWN_ROW } else { WHITE };
            let mut cells = vec![
                self.name(slot),
                row.kills.to_string(),
                row.deaths.to_string(),
                row.score.to_string(),
            ];
            cells.extend(row.lives.map(|left| left.to_string()));
            (cells, color)
        }));
        let rows: Vec<_> = rows.collect();
        // Each column's anchor, align and width, as shares of the board. The
        // name starts its column; the numbers sit in their middles.
        let places: &[(f32, f32, f32)] = if lives {
            &[
                (0., 0., 0.34),
                (0.43, 0.5, 0.15),
                (0.59, 0.5, 0.15),
                (0.75, 0.5, 0.15),
                (0.91, 0.5, 0.15),
            ]
        } else {
            &[
                (0., 0., 0.42),
                (0.53125, 0.5, 0.17),
                (0.71875, 0.5, 0.17),
                (0.90625, 0.5, 0.17),
            ]
        };
        for (index, (cells, color)) in rows.into_iter().enumerate() {
            let y = top + index as f32 * row;
            for (cell, (x, align, share)) in cells.iter().zip(places) {
                let position = [left + wide * x, y];
                let color = with(color, opacity);
                self.line(
                    Face::Text,
                    cell,
                    *align,
                    position,
                    [height, wide * share],
                    color,
                );
            }
        }
    }
}

/// The players, most lives or best score first.
fn ranked(versus: &VersusStatus) -> Vec<(usize, Standing)> {
    let mut rows: Vec<_> = versus
        .standings
        .iter()
        .enumerate()
        .filter_map(|(slot, row)| Some((slot, (*row)?)))
        .collect();
    rows.sort_by_key(|(_, row)| std::cmp::Reverse((row.lives, row.score)));
    rows
}

#[cfg(test)]
#[path = "../tests/status_versus.rs"]
mod tests;
