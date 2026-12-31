use std::cell::RefCell;

use super::*;
use crate::hud::Words;
use ge_core::{
    hud::player::{Display, Frame},
    versus::Death,
};
use ge_render::frontend::Vertex;

const SPLIT: [u32; 2] = [1920, 539];

fn standing(kills: u32, deaths: u32, score: i32) -> Option<Standing> {
    Some(Standing {
        kills,
        deaths,
        score,
        lives: None,
    })
}

const PLAYING: VersusStatus = VersusStatus {
    score: 3,
    opponent_score: 4,
    target_score: 10,
    remaining_seconds: Some(64.2),
    respawn_seconds: None,
    result: None,
    slot: 0,
    standings: [None; 4],
    radar: Radar::Always,
    death: None,
    ended_seconds: None,
    ending: EndingChoice::None,
};

fn frame() -> Frame<'static> {
    Frame {
        accuracy: Some(1.),
        ..Frame::default()
    }
}

fn status(versus: VersusStatus, frames: &[Frame]) -> PlayerStatus {
    let mut display = Display::default();
    for frame in frames {
        display.step(frame);
    }
    PlayerStatus {
        ammo: Some(Ammo {
            magazine: 7,
            reserve: 21,
        }),
        health: Some(1.),
        display,
        versus: Some(VersusStatus {
            standings: [standing(3, 4, 3), standing(5, 3, 4), None, None],
            ..versus
        }),
        ..Default::default()
    }
}

fn draw(status: &PlayerStatus, size: [u32; 2], heading: f32) -> (Vec<Layer>, Vec<String>) {
    let lines = RefCell::new(Vec::new());
    let scene = Scene {
        size,
        split: true,
        aim: Some([0.5; 2]),
        impacts: &[],
        heading,
        names: &["Ann".to_owned(), "Bo".to_owned()],
        words: &Words::default(),
    };
    let out = super::super::layers(
        status,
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
    let mut lines = lines.into_inner();
    // Each line is drawn twice, its shadow first.
    lines.dedup();
    (out, lines)
}

fn lines(status: &PlayerStatus) -> Vec<String> {
    draw(status, SPLIT, 0.).1
}

/// Vertices of every mesh with this picture, in pixels of a `size` view.
fn picture(layers: &[Layer], art: Art, size: [u32; 2]) -> Vec<Vec<Vertex>> {
    layers
        .iter()
        .filter_map(|layer| match layer {
            Layer::Mesh(mesh) if mesh.texture == art.texture() => {
                let mut vertices = mesh.vertices.clone();
                for vertex in &mut vertices {
                    vertex.position[0] *= size[0] as f32 / 640.;
                    vertex.position[1] *= size[1] as f32 / 480.;
                }
                Some(vertices)
            }
            _ => None,
        })
        .collect()
}

fn centre(vertices: &[Vertex]) -> [f32; 2] {
    [0, 1].map(|axis| {
        let at = vertices.iter().map(|vertex| vertex.position[axis]);
        (at.clone().fold(f32::MAX, f32::min) + at.fold(f32::MIN, f32::max)) * 0.5
    })
}

fn close(left: [f32; 2], right: [f32; 2]) {
    let near = (0..2).all(|i| (left[i] - right[i]).abs() < 0.2);
    assert!(near, "{left:?} {right:?}");
}

#[test]
fn a_playing_view_shows_ammunition_and_the_clock_but_no_score() {
    let shown = lines(&status(PLAYING, &[]));
    assert_eq!(shown, ["7", "/", "21", "1:05"]);
}

#[test]
fn an_empty_clip_asks_for_a_reload() {
    let with = |magazine, reserve| {
        let status = PlayerStatus {
            ammo: Some(Ammo { magazine, reserve }),
            ..status(PLAYING, &[])
        };
        lines(&status)[3].clone()
    };
    assert_eq!(with(0, 5), "Reload");
    assert_eq!(with(5, 0), "Low ammo");
    // The equal zeros on both sides of the slash are separate lines.
    assert_eq!(with(0, 0), "No ammo");
}

#[test]
fn the_held_button_shows_the_scoreboard_best_player_first() {
    let held = Frame {
        seconds: 1.,
        scoreboard: true,
        ..frame()
    };
    let shown = lines(&status(PLAYING, &[held]));
    assert_eq!(
        shown[4..],
        [
            "Name", "Kills", "Deaths", "Score", "Bo", "5", "3", "4", "Ann", "3", "4", "3"
        ]
    );
}

#[test]
fn a_dead_player_sees_the_killer_and_then_black() {
    let dead = |seconds| {
        status(
            VersusStatus {
                death: Some(Death {
                    killer: Some(1),
                    seconds,
                }),
                respawn_seconds: Some(4.5 - seconds),
                ..PLAYING
            },
            &[],
        )
    };
    assert_eq!(lines(&dead(1.)), ["Killed by Bo", "1:05"]);
    assert_eq!(lines(&dead(3.)), ["1:05"]);
    let covers = |seconds| {
        draw(&dead(seconds), SPLIT, 0.)
            .0
            .iter()
            .any(|layer| matches!(layer, Layer::Quad(quad) if quad.color == [0., 0., 0., 1.]))
    };
    assert!(!covers(3.6) && covers(4.));
    let red = |seconds| {
        draw(&dead(seconds), SPLIT, 0.).0.iter().any(
            |layer| matches!(layer, Layer::Quad(quad) if quad.color == [0.6, 0., 0., DEATH_RED]),
        )
    };
    assert!(!red(0.) && red(1.) && red(3.));
}

#[test]
fn the_final_scoreboard_asks_each_player_to_continue() {
    let shown = |ending, confirm| {
        let versus = VersusStatus {
            result: Some(MatchResult::Won),
            ended_seconds: Some(8.),
            ending,
            ..PLAYING
        };
        lines(&PlayerStatus {
            confirm,
            ..status(versus, &[])
        })
    };
    let has = |lines: Vec<String>, text: &str| lines.iter().any(|line| line == text);
    assert!(has(shown(EndingChoice::Open, Some("A")), "A  Continue"));
    assert!(!has(shown(EndingChoice::None, Some("A")), "A  Continue"));
    assert!(has(
        shown(EndingChoice::Made, Some("A")),
        "Waiting for the other player"
    ));
}

#[test]
fn a_match_with_lives_ranks_and_lists_them() {
    let with_lives = |score, lives| {
        standing(1, 1, score).map(|row| Standing {
            lives: Some(lives),
            ..row
        })
    };
    let versus = VersusStatus {
        result: Some(MatchResult::Won),
        ended_seconds: Some(6.),
        ..PLAYING
    };
    let mut status = status(versus, &[]);
    status.versus.as_mut().unwrap().standings = [with_lives(5, 0), with_lives(2, 3), None, None];
    let lines = lines(&status);
    assert_eq!(lines[..5], ["Name", "Kills", "Deaths", "Score", "Lives"]);
    assert_eq!(lines[5..9], ["Bo", "1", "2", "3"]);
}

#[test]
fn messages_name_the_players() {
    let kills = [
        Kill {
            killer: Some(0),
            victim: 1,
        },
        Kill {
            killer: None,
            victim: 0,
        },
    ];
    let shown = lines(&status(
        PLAYING,
        &[Frame {
            kills: &kills,
            ..frame()
        }],
    ));
    // The newest is the lowest and drawn first.
    assert_eq!(shown[4..], ["Ann died", "Ann eliminated Bo"]);
}

#[test]
fn the_result_gives_way_to_the_final_scoreboard() {
    let ended = |seconds| {
        lines(&status(
            VersusStatus {
                result: Some(MatchResult::Lost),
                ended_seconds: Some(seconds),
                ..PLAYING
            },
            &[],
        ))
    };
    assert_eq!(ended(1.), ["Game lost", "Bo wins"]);
    assert!(ended(4.5).is_empty());
    assert_eq!(ended(5.)[..4], ["Name", "Kills", "Deaths", "Score"]);
}

#[test]
fn either_player_who_aims_has_a_reticle() {
    for slot in 0..2 {
        let player = status(VersusStatus { slot, ..PLAYING }, &[frame()]);
        let (layers, _) = draw(&player, SPLIT, 0.);
        assert_eq!(picture(&layers, Art::ReticleArm, SPLIT).len(), 4);
    }
}

#[test]
fn the_reticle_keeps_its_shape_and_its_gap_in_any_view() {
    for size in [SPLIT, [640, 480], [500, 900]] {
        let (layers, _) = draw(&status(PLAYING, &[frame()]), size, 0.);
        let height = size[1] as f32;
        let middle = size.map(|side| side as f32 * 0.5);
        let arms = picture(&layers, Art::ReticleArm, size);
        let away = (0.013 + 0.016) * height;
        let around = [[-away, 0.], [0., -away], [away, 0.], [0., away]];
        for (arm, [x, y]) in arms.iter().zip(around) {
            close(centre(arm), [middle[0] + x, middle[1] + y]);
        }
        close(centre(&picture(&layers, Art::ReticleDot, size)[0]), middle);
        assert_eq!(arms.len(), 4);
    }
}

#[test]
fn a_damage_mark_points_at_the_attacker_as_the_player_turns() {
    use std::f32::consts::FRAC_PI_2;
    let hurt = status(
        PLAYING,
        &[Frame {
            hurt_from: &[FRAC_PI_2],
            ..frame()
        }],
    );
    let height = SPLIT[1] as f32;
    let middle = SPLIT.map(|side| side as f32 * 0.5);
    let at = |heading| {
        let (layers, _) = draw(&hurt, SPLIT, heading);
        centre(&picture(&layers, Art::DamageMark, SPLIT)[0])
    };
    // Facing +Z the attacker at +X is on the right; facing them, ahead.
    close(at(0.), [middle[0] + 0.238 * height, middle[1]]);
    close(at(FRAC_PI_2), [middle[0], middle[1] - 0.238 * height]);
}

#[test]
fn the_radar_turns_with_the_player_and_stays_in_the_view() {
    use std::f32::consts::FRAC_PI_2;
    let mut enemies = [None; 4];
    enemies[1] = Some(ge_core::hud::player::Contact {
        offset: [7.4, 0., 0.],
        opacity: 1.,
    });
    let seen = status(PLAYING, &[Frame { enemies, ..frame() }]);
    let height = SPLIT[1] as f32;
    let centre_of_radar = [SPLIT[0] as f32 * 0.903, height * 0.689];
    let half_radius = 0.5 * 0.175 * height;
    let blip = |heading| {
        let (layers, _) = draw(&seen, SPLIT, heading);
        centre(&picture(&layers, Art::Blip, SPLIT)[0])
    };
    close(
        blip(0.),
        [centre_of_radar[0] + half_radius, centre_of_radar[1]],
    );
    close(
        blip(FRAC_PI_2),
        [centre_of_radar[0], centre_of_radar[1] - half_radius],
    );
    let tall = draw(&seen, [400, 900], 0.).0;
    let disc = tall.iter().find_map(|layer| match layer {
        Layer::Mesh(mesh) if mesh.texture == SOLID => Some(&mesh.vertices),
        _ => None,
    });
    let right = disc.unwrap().iter().map(|vertex| vertex.position[0]);
    assert!(right.fold(f32::MIN, f32::max) <= 640.01);
}

#[test]
fn everything_stays_inside_a_tall_half() {
    let held = Frame {
        seconds: 1.,
        scoreboard: true,
        ..frame()
    };
    let (layers, _) = draw(&status(PLAYING, &[held]), [959, 1080], 0.);
    for layer in layers {
        let points: Vec<_> = match layer {
            Layer::Quad(quad) => {
                let [x, y, w, h] = quad.rect;
                vec![[x, y], [x + w, y + h]]
            }
            Layer::Mesh(mesh) => mesh.vertices.iter().map(|at| at.position).collect(),
        };
        for [x, y] in points {
            assert!((-0.01..=640.01).contains(&x) && (-0.01..=480.01).contains(&y));
        }
    }
}
