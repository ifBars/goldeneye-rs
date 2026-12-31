use std::collections::BTreeMap;

use ge_assets::frontend_font::{FontBody, FrontendFont, Glyph};
use ge_core::hud::hints::{HINT_BODY_TOKENS, PROMPT_TEXT_TOKEN};

use ge_core::input::{DeviceType, RemoteStatus};

use super::{probe::Script, stage::Stage, *};
use crate::{
    game::live_triggers::HudRequest,
    gameplay_input::player::PlayerInput,
    hud::{HudFont, SOLID, TextSource},
};

const COMPACT: u32 = 0x4700_0001;
const BLOCKING: u32 = 0x4700_0002;
const FOLLOW_UP: u32 = 0x4700_0003;
const TITLE: u32 = 0x4300_0010;
const NOTICE: u32 = 0x4300_0020;
const ATLAS: u32 = 0x8600_0001;

/// Every known token reads "ab"; token 0x43000099 has no text.
struct Text;
impl TextSource for Text {
    fn units(&self, token: u32) -> Result<Option<Vec<u16>>> {
        Ok((token != 0x4300_0099).then(|| "ab".encode_utf16().collect()))
    }
}

fn font(id: u32) -> HudFont {
    HudFont {
        font: FrontendFont {
            directory_index: 0,
            hash: id,
            section: 0,
            debug: 0,
            address: 0,
            runtime_pointer_raw: 0,
            body: FontBody {
                texture_selector_raw: 0,
                glyphs: (*b"ab")
                    .map(|unit| Glyph {
                        code_unit: u16::from(unit),
                        uv_min: [0.; 2],
                        uv_max: [1.; 2],
                        width: 8,
                        height: 10,
                        spacing_raw: [0; 2],
                    })
                    .into(),
            },
        },
        texture: ATLAS,
    }
}

fn row(key: u32, body: u32, flags: u32) -> HintRow {
    HintRow {
        key,
        title_text_raw: TITLE,
        body_text_raw: [body; HINT_BODY_TOKENS],
        picture_raw: 0,
        icon_raw: 0,
        next_hint_raw: 0,
        flags_raw: flags,
    }
}

fn hud() -> LiveHud {
    let fonts = BTreeMap::from([0x0700_002e, 0x0700_002f, 0x0700_0030].map(|id| (id, font(id))));
    let mut blocking = row(BLOCKING, 0x4300_0012, 0);
    blocking.next_hint_raw = FOLLOW_UP;
    let rows = [
        row(FOLLOW_UP, 0x4300_0099, 1),
        blocking,
        row(COMPACT, 0x4300_0011, 1),
    ];
    let mut hud = LiveHud::new(HudAssets::new(Box::new(Text), fonts), &rows);
    hud.bind_player(PRESENT, ControlDevice::Remote);
    hud
}

const PRESENT: Player = Player {
    owner: HintOwner::Present { mode_raw: 0 },
    user_bytes: [0; 2],
};

fn advance(hud: &mut LiveHud, seconds: f32, continue_requested: bool) -> Vec<Layer> {
    hud.advance(Inputs {
        player: PRESENT,
        device: ControlDevice::Remote,
        continue_requested,
        seconds,
    })
    .unwrap()
    .1
}

/// Glyph quads, checking that a panel puts its backing under all of them.
fn glyphs(layers: &[Layer]) -> usize {
    let solid = |layer: &Layer| matches!(layer, Layer::Quad(quad) if quad.texture == SOLID);
    assert!(!layers.iter().skip(1).any(solid));
    layers.iter().filter(|layer| !solid(layer)).count()
}

fn alpha(layer: &Layer) -> f32 {
    match layer {
        Layer::Quad(quad) => {
            assert_eq!(quad.texture, ATLAS);
            quad.color[3]
        }
        Layer::Mesh(_) => panic!("the text HUD draws quads"),
    }
}

#[test]
fn a_compact_hint_fades_in_and_out_as_text() {
    let mut hud = hud();
    assert!(advance(&mut hud, 0.1, false).is_empty());
    let outcome = hud.show_hint(COMPACT).unwrap();
    assert!(outcome.shown());
    assert!(!hud.blocking_active());
    let first = advance(&mut hud, 0.1, false);
    assert_eq!((first.len(), glyphs(&first)), (3, 2));
    let full = advance(&mut hud, 1., false);
    assert!(alpha(&full[1]) > alpha(&first[1]));
    assert!(hud.evidence().panel_visible);
    assert_eq!(hud.evidence().undrawn_panel_sprites, 1);
    assert!(!hud.hide_hint(BLOCKING), "another key must not close it");
    assert!(hud.hide_hint(COMPACT));
    assert!(advance(&mut hud, 1., false).is_empty());
    assert!(!hud.evidence().panel_visible);
}

#[test]
fn a_blocking_hint_asks_for_a_pause_and_chains_on_continue() {
    let mut hud = hud();
    assert_eq!(
        hud.show_hint(BLOCKING).unwrap(),
        ShowOutcome::Shown {
            row: 1,
            pause_requested: true
        }
    );
    assert!(hud.blocking_active());
    // Title, body and the prompt.
    assert_eq!(glyphs(&advance(&mut hud, 1.5, false)), 6);
    let layers = advance(&mut hud, 0.1, true);
    assert!(!hud.blocking_active());
    assert_eq!(glyphs(&layers), 0, "the follow-up body has no text");
    assert!(hud.evidence().missing_text.contains(&0x4300_0099));
    assert!(!hud.evidence().missing_text.contains(&PROMPT_TEXT_TOKEN));
}

#[test]
fn a_notice_reveals_one_unit_per_frame_and_waits_behind_a_hint() {
    let mut hud = hud();
    hud.notice(NOTICE).unwrap();
    assert_eq!(glyphs(&advance(&mut hud, 0.01, false)), 1);
    hud.show_hint(COMPACT).unwrap();
    // The panel owns the screen: only its own two glyphs are drawn.
    assert_eq!(glyphs(&advance(&mut hud, 0.5, false)), 2);
    hud.hide_hint(COMPACT);
    assert_eq!(
        glyphs(&advance(&mut hud, 1., false)),
        2,
        "the reveal resumes"
    );
    // Five seconds after the full reveal the item is gone.
    advance(&mut hud, 5.1, false);
    assert!(advance(&mut hud, 0.1, false).is_empty());
    assert!(!hud.take_sounds().is_empty() && hud.take_sounds().is_empty());
}

#[test]
fn hints_are_refused_without_a_player_and_notices_are_bounded() {
    let mut hud = hud();
    hud.bind_player(Player::ABSENT, ControlDevice::Remote);
    assert!(!hud.show_hint(COMPACT).unwrap().shown());
    for _ in 0..=MAXIMUM_NOTICES {
        hud.notice(NOTICE).unwrap();
    }
    assert_eq!(hud.evidence().notices, MAXIMUM_NOTICES as u64);
    assert_eq!(hud.evidence().notices_refused, 1);
}

#[test]
fn the_gamecube_channel_selects_its_own_body_text() {
    assert_ne!(
        variant(PRESENT, ControlDevice::GameCube),
        variant(PRESENT, ControlDevice::Remote)
    );
}

#[test]
fn authored_events_are_ordered_and_handed_over_once() {
    let texts = ["20:notice:0x43000020", "5:hint:0"].map(String::from);
    let mut script = Script::parse(&texts).unwrap();
    assert_eq!(script.due(4), None);
    let event = script.due(5).unwrap();
    script.sent();
    assert_eq!(script.due(19), None);
    assert_eq!(script.due(20), Some(probe::Event::Notice(NOTICE)));

    let mut hud = hud();
    event.apply(&mut hud).unwrap();
    assert_eq!(hud.evidence().hints_shown, 1);
    assert!(probe::Event::Hint(9).apply(&mut hud).is_err());
    for bad in ["5", "x:hint:0", "5:hint:a", "5:notice:zz", "5:sound:1"] {
        assert!(Script::parse(&[bad.into()]).is_err(), "{bad}");
    }
}

const NO_PRESS: u32 = 0;
const REMOTE_A: u32 = 0x0800;
const REMOTE: ControlDevice = ControlDevice::Remote;

fn stage_input(hold: u32) -> PlayerInput {
    PlayerInput::keyboard_mouse(RemoteStatus::from_hold(hold, 0, DeviceType::Nunchuk))
}

#[test]
fn a_blocking_hint_holds_the_mission_until_a_fresh_press() {
    let mut stage = Stage::new(Some(hud()));
    let idle = stage_input(NO_PRESS);
    let held = stage_input(REMOTE_A);
    stage.request(PRESENT, REMOTE, &[HudRequest::ShowHint(COMPACT)]);
    assert!(!stage.holds_mission());
    stage.request(PRESENT, REMOTE, &[HudRequest::ShowHint(BLOCKING)]);
    assert!(stage.holds_mission());
    // A button that was already down when the hint came up does not dismiss it.
    for _ in 0..3 {
        stage.advance(PRESENT, REMOTE, &[Some(held), None], 0.6);
        assert!(stage.holds_mission());
    }
    stage.advance(PRESENT, REMOTE, &[Some(idle), None], 0.1);
    assert!(stage.holds_mission());
    stage.advance(PRESENT, REMOTE, &[Some(held), None], 0.1);
    assert!(!stage.holds_mission());
    assert!(stage.take_frame().is_some());
    assert!(stage.take_frame().is_none());
}

#[test]
fn either_split_screen_player_can_continue() {
    let mut stage = Stage::new(Some(hud()));
    let idle = Some(stage_input(NO_PRESS));
    let held = Some(stage_input(REMOTE_A));
    stage.request(PRESENT, REMOTE, &[HudRequest::ShowHint(BLOCKING)]);
    stage.advance(PRESENT, REMOTE, &[None, idle], 2.0);
    assert!(stage.holds_mission());
    stage.advance(PRESENT, REMOTE, &[None, held], 0.1);
    assert!(!stage.holds_mission());
}

#[test]
fn trigger_requests_reach_the_hud_in_order() {
    let mut stage = Stage::new(Some(hud()));
    let input = stage_input(NO_PRESS);
    let requests = [
        HudRequest::Notice(NOTICE),
        HudRequest::Count {
            token: NOTICE,
            count: 1,
            total: 3,
        },
        HudRequest::ShowHint(BLOCKING),
        HudRequest::HideHint(BLOCKING),
    ];
    stage.request(PRESENT, REMOTE, &requests);
    assert!(!stage.holds_mission());
    stage.advance(PRESENT, REMOTE, &[Some(input), None], 0.1);
    let evidence = stage.take_frame().unwrap().evidence;
    assert_eq!((evidence.notices, evidence.hints_shown), (2, 1));
}

#[test]
fn a_mission_without_a_hud_never_waits() {
    let mut stage = Stage::new(None);
    let input = stage_input(NO_PRESS);
    stage.request(PRESENT, REMOTE, &[HudRequest::ShowHint(BLOCKING)]);
    assert!(!stage.holds_mission());
    stage.advance(PRESENT, REMOTE, &[Some(input), None], 0.1);
    assert!(stage.take_frame().is_none());

    // A HUD that fails is dropped and clears what was drawn.
    let mut stage = Stage::new(Some(hud()));
    stage.request(PRESENT, REMOTE, &[HudRequest::ShowHint(BLOCKING)]);
    stage.queue(Some(probe::Event::Hint(9)));
    stage.advance(PRESENT, REMOTE, &[Some(input), None], 0.1);
    assert!(!stage.holds_mission());
    assert_eq!(stage.take_frame(), Some(Default::default()));
}
