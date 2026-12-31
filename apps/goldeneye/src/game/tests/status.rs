use std::cell::RefCell;

use super::{PlayerStatus, Scene, layers};
use crate::hud::{Face, Words};
use ge_core::combat::Ammo;
use ge_render::frontend::Layer;

fn rects(layers: &[Layer]) -> Vec<[f32; 4]> {
    layers
        .iter()
        .map(|layer| match layer {
            Layer::Quad(quad) => quad.rect,
            Layer::Mesh(_) => panic!("the readouts outside a match are quads"),
        })
        .collect()
}

fn draw(status: PlayerStatus, size: [u32; 2]) -> (Vec<[f32; 4]>, Vec<String>) {
    let lines = RefCell::new(Vec::new());
    let scene = Scene {
        size,
        split: false,
        phone: false,
        aim: None,
        impacts: &[],
        heading: 0.,
        names: &[],
        words: &Words::default(),
    };
    let out = layers(
        &status,
        &scene,
        |_: &mut Vec<Layer>,
         _: Face,
         line: &str,
         _: f32,
         _: [f32; 2],
         _: f32,
         _: f32,
         _: [f32; 4]| {
            lines.borrow_mut().push(line.to_owned());
        },
    );
    (rects(&out), lines.into_inner())
}

const VIEW: [u32; 2] = [640, 480];

#[test]
fn absent_values_draw_nothing() {
    assert_eq!(
        draw(PlayerStatus::default(), VIEW),
        (Vec::new(), Vec::new())
    );
}

#[test]
fn empty_values_still_draw_their_readout() {
    let (bars, lines) = draw(
        PlayerStatus {
            ammo: Some(Ammo {
                magazine: 0,
                reserve: 0,
            }),
            health: Some(0.),
            ..Default::default()
        },
        VIEW,
    );
    // The empty bar's background, without a filled part.
    assert_eq!(bars.len(), 1);
    assert_eq!(lines, ["0 / 0", "0 / 0"]);
}

#[test]
fn bars_fill_by_fraction_and_clamp() {
    let width = |health| {
        draw(
            PlayerStatus {
                health: Some(health),
                ..Default::default()
            },
            VIEW,
        )
        .0[1][2]
    };
    assert_eq!(width(0.5) * 2., width(1.));
    assert_eq!(width(3.), width(1.));
    let (bars, _) = draw(
        PlayerStatus {
            health: Some(f32::NAN),
            ..Default::default()
        },
        VIEW,
    );
    assert!(bars.is_empty());
}

#[test]
fn readouts_stay_inside_every_view() {
    let status = PlayerStatus {
        health: Some(1.),
        armor: Some(1.),
        ..Default::default()
    };
    for size in [[1920, 1080], [1920, 540], [960, 1080], [0, 0]] {
        for [x, y, w, h] in draw(status, size).0 {
            assert!(x >= 0. && y >= 0. && x + w <= 640. && y + h <= 480.);
        }
    }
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
        let (_, lines) = draw(
            PlayerStatus {
                pickup: Some(note),
                ..Default::default()
            },
            [640, 480],
        );
        assert_eq!(lines, [text, text]);
    }
}
