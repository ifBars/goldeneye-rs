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
    draw_on(status, size, heading, false)
}

fn draw_on(
    status: &PlayerStatus,
    size: [u32; 2],
    heading: f32,
    phone: bool,
) -> (Vec<Layer>, Vec<String>) {
    let lines = RefCell::new(Vec::new());
    let scene = Scene {
        size,
        split: !phone,
        phone,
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

/// The page shows its own button for it.
#[test]
fn a_phone_leaves_continue_to_its_page() {
    let shown = |ending| {
        let versus = VersusStatus {
            result: Some(MatchResult::Won),
            ended_seconds: Some(8.),
            ending,
            ..PLAYING
        };
        let status = PlayerStatus {
            confirm: Some("A"),
            ..status(versus, &[])
        };
        draw_on(&status, [844, 390], 0., true).1
    };
    let has = |lines: Vec<String>, text: &str| lines.iter().any(|line| line.contains(text));
    assert!(!has(shown(EndingChoice::Open), "Continue"));
    assert!(has(shown(EndingChoice::Made), "Waiting"));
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

/// The page's buttons in its own pixels, from `ge-phone/src/page.html`: left,
/// top, right and bottom for a page of this size and side inset.
fn page_buttons([width, height]: [f32; 2], inset: f32) -> Vec<[f32; 4]> {
    let right = |x: f32, y: f32, d: f32| {
        let (right, bottom) = (width - inset - x, height - 14. - y);
        [right - d, bottom - d, right, bottom]
    };
    let upright = height > width;
    let stick = if upright { 330. } else { 110. };
    let middle = width * if upright { 0.2 } else { 0.22 };
    let [mode, detonate] = if upright {
        [right(164., 216., 58.), right(88., 212., 66.)]
    } else {
        [right(298., 76., 58.), right(266., 0., 66.)]
    };
    vec![
        [inset, 10., inset + 91., 50.],
        [width - inset - 126., 10., width - inset, 50.],
        [
            middle - 62.,
            height - stick - 62.,
            middle + 62.,
            height - stick + 62.,
        ],
        right(6., 10., 96.),
        right(116., 0., 68.),
        right(98., 80., 62.),
        right(20., 120., 58.),
        right(194., 0., 66.),
        right(88., 146., 58.),
        right(168., 76., 58.),
        right(158., 146., 58.),
        right(228., 146., 58.),
        right(228., 76., 58.),
        mode,
        detonate,
    ]
}

#[test]
fn a_phones_buttons_cover_none_of_its_readouts() {
    let empty = PlayerStatus {
        ammo: Some(Ammo {
            magazine: 0,
            reserve: 220,
        }),
        ..status(PLAYING, &[])
    };
    for (page, inset) in [
        ([568., 270.], 14.),
        ([667., 331.], 14.),
        ([844., 390.], 47.),
        ([932., 430.], 59.),
        ([320., 568.], 14.),
        ([390., 844.], 14.),
    ] {
        let places = RefCell::new(Vec::new());
        let scene = Scene {
            size: page.map(|n| n as u32),
            split: false,
            phone: true,
            aim: None,
            impacts: &[],
            heading: 0.,
            names: &[],
            words: &Words {
                reload: "Reload".to_owned(),
                ..Words::default()
            },
        };
        let out = super::super::layers(
            &empty,
            &scene,
            |_: &mut Vec<Layer>,
             _: Face,
             line: &str,
             align: f32,
             [x, top]: [f32; 2],
             height: f32,
             _: f32,
             _: [f32; 4]| {
                // Wider than the font's glyphs are on average.
                let width = line.len() as f32 * height * 0.6;
                let left = x - align * width;
                places
                    .borrow_mut()
                    .push([left, top, left + width, top + height].map(|n| n * page[1]));
            },
        );
        let mut places = places.into_inner();
        // The clip, the slash, the reserve, the prompt and the clock, each with
        // its shadow.
        assert_eq!(places.len(), 10);
        let radar = out
            .iter()
            .find_map(|layer| match layer {
                Layer::Mesh(mesh) if mesh.texture == SOLID => Some(&mesh.vertices),
                _ => None,
            })
            .expect("the radar's disc");
        let corner = |pick: fn(f32, f32) -> f32, start: f32| {
            [0, 1].map(|axis| {
                let scale = page[axis] / [640., 480.][axis];
                let at = radar.iter().map(|vertex| vertex.position[axis] * scale);
                at.fold(start, pick)
            })
        };
        let [[left, top], [right, bottom]] = [corner(f32::min, f32::MAX), corner(f32::max, 0.)];
        places.push([left, top, right, bottom]);
        for place in &places {
            assert!(place[0] >= 0. && place[1] >= 0. && place[2] <= page[0]);
            for button in page_buttons(page, inset) {
                let apart = place[2] <= button[0]
                    || button[2] <= place[0]
                    || place[3] <= button[1]
                    || button[3] <= place[1];
                assert!(apart, "{page:?}: {place:?} under {button:?}");
            }
        }
    }
}
