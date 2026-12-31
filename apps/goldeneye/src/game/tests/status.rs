use std::cell::RefCell;

use super::{PlayerStatus, layers};
use ge_core::{
    combat::Ammo,
    versus::{MatchResult, VersusStatus},
};
use ge_render::frontend::Layer;

fn rects(layers: &[Layer]) -> Vec<[f32; 4]> {
    layers
        .iter()
        .map(|layer| match layer {
            Layer::Quad(quad) => quad.rect,
            Layer::Mesh(_) => panic!("the status HUD draws only quads"),
        })
        .collect()
}

fn draw(status: PlayerStatus) -> (Vec<[f32; 4]>, Vec<String>) {
    let lines = RefCell::new(Vec::new());
    let out = layers(
        &status,
        None,
        &[],
        [640, 480],
        |_: &mut Vec<Layer>, line: &str, _: f32, _: f32, _: f32, _: f32, _: [f32; 4]| {
            lines.borrow_mut().push(line.to_owned());
        },
    );
    (rects(&out), lines.into_inner())
}

#[test]
fn absent_values_draw_nothing() {
    assert_eq!(draw(PlayerStatus::default()), (Vec::new(), Vec::new()));
}

#[test]
fn empty_values_still_draw_their_readout() {
    let (bars, lines) = draw(PlayerStatus {
        ammo: Some(Ammo {
            magazine: 0,
            reserve: 0,
        }),
        health: Some(0.),
        ..Default::default()
    });
    // The empty bar's background, without a filled part.
    assert_eq!(bars.len(), 1);
    assert_eq!(lines, ["0 / 0", "0 / 0"]);
}

#[test]
fn bars_fill_by_fraction_and_clamp() {
    let width = |health| {
        draw(PlayerStatus {
            health: Some(health),
            ..Default::default()
        })
        .0[1][2]
    };
    assert_eq!(width(0.5) * 2., width(1.));
    assert_eq!(width(3.), width(1.));
    let (bars, _) = draw(PlayerStatus {
        health: Some(f32::NAN),
        ..Default::default()
    });
    assert!(bars.is_empty());
}

fn no_text(_: &mut Vec<Layer>, _: &str, _: f32, _: f32, _: f32, _: f32, _: [f32; 4]) {}

#[test]
fn reticle_covers_the_whole_view_and_keeps_its_shape() {
    for size in [[640, 480], [1920, 1080], [1920, 540], [960, 1080]] {
        for point in [[0.5, 0.5], [0.02, 0.9]] {
            let drawn = rects(&layers(
                &PlayerStatus::default(),
                Some(point),
                &[point],
                size,
                no_text,
            ));
            let [x, y, w, h] = *drawn.last().unwrap();
            assert!(((x + w * 0.5) / 640. - point[0]).abs() < 1e-5);
            assert!(((y + h * 0.5) / 480. - point[1]).abs() < 1e-5);
            // The dot is square in the view's pixels.
            let pixels = [w * size[0] as f32 / 640., h * size[1] as f32 / 480.];
            assert!((pixels[0] - pixels[1]).abs() < 1e-3);
        }
    }
}

#[test]
fn readouts_stay_inside_every_view() {
    let status = PlayerStatus {
        health: Some(1.),
        armor: Some(1.),
        ..Default::default()
    };
    for size in [[1920, 1080], [1920, 540], [960, 1080], [0, 0]] {
        for [x, y, w, h] in rects(&layers(&status, None, &[], size, no_text)) {
            assert!(x >= 0. && y >= 0. && x + w <= 640. && y + h <= 480.);
        }
    }
}

#[test]
fn match_lines_show_the_score_the_clock_and_one_banner() {
    let versus = VersusStatus {
        score: 3,
        opponent_score: 4,
        target_score: 10,
        remaining_seconds: Some(64.2),
        respawn_seconds: None,
        result: None,
    };
    let lines = |versus| {
        let (_, mut lines) = draw(PlayerStatus {
            versus: Some(versus),
            ..Default::default()
        });
        // Each line is drawn twice, its shadow first.
        lines.dedup();
        lines
    };
    let playing = lines(versus);
    assert_eq!(playing, ["You 3   Rival 4   First to 10", "1:05"]);
    let dead = VersusStatus {
        respawn_seconds: Some(1.2),
        ..versus
    };
    assert_eq!(lines(dead)[2..], ["Back in 2"]);
    // The result replaces the countdown of a player who died last.
    let ended = VersusStatus {
        result: Some(MatchResult::Lost),
        ..dead
    };
    assert_eq!(lines(ended)[2..], ["You lose"]);
}

#[test]
fn a_pickup_is_named_once_with_its_shadow() {
    use crate::game::{live_triggers::Offer, pickups::Note};
    for (note, text) in [
        (Note::Swap("E"), "E  Swap weapon"),
        (Note::Offer("A", Offer::Use), "A  Use"),
        (Note::Offer("E", Offer::Open), "E  Open door"),
        (Note::Ammunition, "Ammo picked up"),
        (Note::Swapped, "Weapon swapped"),
    ] {
        let (_, lines) = draw(PlayerStatus {
            pickup: Some(note),
            ..Default::default()
        });
        assert_eq!(lines, [text, text]);
    }
}
