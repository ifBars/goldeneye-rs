use std::collections::{HashMap, VecDeque};

use super::super::publication::CompletionObject;
use super::*;

fn linked(kind: u32) -> UserCompletion {
    UserCompletion {
        user_present: true,
        object: Some(CompletionObject {
            kind,
            interface_linked: true,
        }),
    }
}

/// Synthetic target that records every effect in call order.
struct Fake {
    log: Vec<String>,
    phase_word: u32,
    binding_word: u32,
    completions: Vec<UserCompletion>,
    item_present: bool,
    /// Scripted refresh answers in call order; exhausted means unchanged.
    changed: VecDeque<bool>,
    mode: u32,
    join_active: bool,
    item_position: [f32; 4],
    startpoints: Vec<[f32; 4]>,
    camera_created: bool,
    rect: Option<[i32; 4]>,
    /// Remaining pending answers per effect label.
    pending: HashMap<&'static str, usize>,
    restore_byte: bool,
    byte_646: u8,
    lookup: bool,
    manager_14: bool,
}

impl Fake {
    fn new(users: usize) -> Self {
        Self {
            log: Vec::new(),
            phase_word: 0x0102_0003,
            binding_word: 0x0102_0003,
            completions: vec![linked(4); users],
            item_present: true,
            changed: VecDeque::new(),
            mode: 0,
            join_active: false,
            item_position: [1.0, 2.0, 3.0, 0.0],
            startpoints: vec![[9.0, 2.0, 3.0, 0.0], [1.01, 2.3, 3.0, 0.0]],
            camera_created: true,
            rect: Some([0, 0, 640, 480]),
            pending: HashMap::new(),
            restore_byte: false,
            byte_646: 1,
            lookup: false,
            manager_14: true,
        }
    }
    fn effect<T>(&mut self, label: &'static str, value: T) -> Result<Step<T>> {
        if let Some(count) = self.pending.get_mut(label)
            && *count > 0
        {
            *count -= 1;
            return Ok(Step::Pending(label));
        }
        self.log.push(label.to_owned());
        Ok(Step::Done(value))
    }
    fn note(&mut self, entry: impl Into<String>) {
        self.log.push(entry.into());
    }
}

impl Target for Fake {
    fn phase_resource_word(&mut self) -> Result<u32> {
        Ok(self.phase_word)
    }
    fn user_completions(&mut self) -> Result<Vec<UserCompletion>> {
        self.note("poll");
        Ok(self.completions.clone())
    }
    fn binding_resource_word(&mut self) -> Result<u32> {
        Ok(self.binding_word)
    }
    fn user_count(&mut self) -> Result<usize> {
        Ok(self.completions.len())
    }
    fn resolve_completion(&mut self, user: usize) -> Result<UserCompletion> {
        Ok(self.completions[user])
    }
    fn store_user_player(&mut self, user: usize, bound: bool) -> Result<()> {
        self.note(format!("u{user}.player={bound}"));
        Ok(())
    }
    fn link_user_item(&mut self, user: usize) -> Result<bool> {
        self.note(format!("u{user}.item"));
        Ok(self.item_present)
    }
    fn refresh_snapshot(&mut self, user: usize, call: SnapshotRefresh) -> Result<Step<bool>> {
        let changed = self.changed.pop_front().unwrap_or(false);
        self.note(format!("u{user}.{call:?}"));
        Ok(Step::Done(changed))
    }
    fn session_mode(&mut self) -> Result<u32> {
        Ok(self.mode)
    }
    fn network_join_active(&mut self) -> Result<bool> {
        Ok(self.join_active)
    }
    fn clear_snapshot_tail(&mut self, user: usize) -> Result<()> {
        self.note(format!("u{user}.clear_tail"));
        Ok(())
    }
    fn link_player_tuning(&mut self, user: usize) -> Result<()> {
        self.note(format!("u{user}.tuning"));
        Ok(())
    }
    fn user_item_position(&mut self, _: usize) -> Result<[f32; 4]> {
        Ok(self.item_position)
    }
    fn startpoint_positions(&mut self) -> Result<Vec<[f32; 4]>> {
        Ok(self.startpoints.clone())
    }
    fn attach_startpoint(&mut self, user: usize, startpoint: usize) -> Result<()> {
        self.note(format!("u{user}.attach{startpoint}"));
        Ok(())
    }
    fn startpoint_attached(&mut self, _: usize, _: usize) -> Result<Step<()>> {
        self.effect("startpoint_virtual", ())
    }
    fn set_camera_creation_flag(&mut self, user: usize, value: bool) -> Result<()> {
        self.note(format!("u{user}.creating={value}"));
        Ok(())
    }
    fn create_camera_item(&mut self, _: usize) -> Result<Step<bool>> {
        let created = self.camera_created;
        self.effect("create_camera", created)
    }
    fn store_user_camera(&mut self, user: usize, present: bool) -> Result<()> {
        self.note(format!("u{user}.camera={present}"));
        Ok(())
    }
    fn register_camera(&mut self, _: usize) -> Result<Step<()>> {
        self.effect("register_camera", ())
    }
    fn ensure_camera_physics(&mut self, _: usize) -> Result<Step<()>> {
        self.effect("camera_physics", ())
    }
    fn set_camera_mode_zero(&mut self, _: usize) -> Result<Step<()>> {
        self.effect("camera_mode0", ())
    }
    fn restore_byte_set(&mut self) -> Result<bool> {
        Ok(self.restore_byte)
    }
    fn call_800caf40(&mut self) -> Result<Step<()>> {
        self.effect("800caf40", ())
    }
    fn game_byte_646(&mut self) -> Result<u8> {
        Ok(self.byte_646)
    }
    fn call_80009a40(&mut self) -> Result<Step<()>> {
        self.effect("80009a40", ())
    }
    fn lookup_801ad470(&mut self) -> Result<bool> {
        Ok(self.lookup)
    }
    fn call_80170c90(&mut self) -> Result<Step<()>> {
        self.effect("80170c90", ())
    }
    fn render_view_rect_words(&mut self) -> Result<Option<[i32; 4]>> {
        Ok(self.rect)
    }
    fn configure_listener(&mut self) -> Result<Step<()>> {
        self.effect("listener", ())
    }
    fn store_game_view_defaults(&mut self) -> Result<()> {
        self.note("view_defaults");
        Ok(())
    }
    fn configure_game_view(&mut self, rect: [f32; 4]) -> Result<Step<()>> {
        self.note(format!("rect={rect:?}"));
        self.effect("game_view", ())
    }
    fn copy_loader_scalars(&mut self) -> Result<()> {
        self.note("scalars");
        Ok(())
    }
    fn render_view_virtual(&mut self) -> Result<Step<()>> {
        self.effect("view_virtual", ())
    }
    fn register_world_view(&mut self) -> Result<Step<()>> {
        self.effect("world_view", ())
    }
    fn finish_view_registration(&mut self) -> Result<Step<()>> {
        self.effect("finish_view", ())
    }
    fn camera_handler_present(&mut self, user: usize) -> Result<bool> {
        Ok(self.camera_created && user < self.completions.len())
    }
    fn update_camera(&mut self, _: usize) -> Result<Step<()>> {
        self.effect("update_camera", ())
    }
    fn clear_restore_byte(&mut self) -> Result<()> {
        self.note("clear_restore");
        Ok(())
    }
    fn manager_14_present(&mut self) -> Result<bool> {
        Ok(self.manager_14)
    }
    fn set_owner_flag_200(&mut self) -> Result<Step<()>> {
        self.effect("flag200", ())
    }
}

const ONE_USER_ORDER: &[&str] = &[
    "poll",
    "u0.player=true",
    "u0.item",
    "u0.At801c82f0",
    "u0.At801cd900",
    "u0.At801cdaa0",
    "u0.At801cdc30",
    "u0.At801cde70",
    "u0.At801cd900",
    "u0.clear_tail",
    "u0.tuning",
    "u0.attach1",
    "startpoint_virtual",
    "u0.creating=true",
    "create_camera",
    "u0.camera=true",
    "u0.creating=false",
    "register_camera",
    "camera_physics",
    "camera_mode0",
    "listener",
    "view_defaults",
    "rect=[0.0, 0.0, 640.0, 480.0]",
    "game_view",
    "scalars",
    "view_virtual",
    "world_view",
    "finish_view",
    "update_camera",
    "clear_restore",
    "flag200",
];

#[test]
fn binding_creates_the_camera_then_updates_it_once_and_queues_twenty_two() {
    let mut fake = Fake::new(1);
    let mut cursor = Phase21::new();
    assert_eq!(cursor.advance(&mut fake).unwrap(), Advance::QueuePhase22);
    assert_eq!(fake.log, ONE_USER_ORDER);
    assert_eq!(
        cursor.users(),
        &[UserBinding {
            player_bound: true,
            startpoint: Some(1),
            camera_item: Some(true),
            camera_updated: true,
        }]
    );
    assert_eq!(cursor.view_rect(), Some([0.0, 0.0, 640.0, 480.0]));
    assert!(!cursor.skipped());
    assert!(cursor.advance(&mut fake).is_err());
}

#[test]
fn every_pending_provider_resumes_without_repeating_earlier_effects() {
    let mut fake = Fake::new(1);
    for label in [
        "startpoint_virtual",
        "create_camera",
        "register_camera",
        "camera_physics",
        "camera_mode0",
        "listener",
        "game_view",
        "view_virtual",
        "world_view",
        "finish_view",
        "update_camera",
        "flag200",
    ] {
        fake.pending.insert(label, 1);
    }
    let mut cursor = Phase21::new();
    let mut pendings = Vec::new();
    loop {
        match cursor.advance(&mut fake).unwrap() {
            Advance::Pending(reason) => pendings.push(reason),
            Advance::QueuePhase22 => break,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(pendings.len(), 12);
    // The rect argument is re-sent when its provider resumes; every other
    // effect runs exactly once in source order.
    let mut log = fake.log.clone();
    let first_rect = log.iter().position(|e| e.starts_with("rect=")).unwrap();
    log.remove(first_rect);
    assert_eq!(log, ONE_USER_ORDER);
}

#[test]
fn changed_refreshes_repeat_the_first_helper_and_check_the_session_mode() {
    let mut fake = Fake::new(1);
    // 82f0, d900 unchanged; daa0 changed; repeated 82f0 unchanged; d900 changed.
    fake.changed.extend([false, false, true, false, true]);
    let mut cursor = Phase21::new();
    cursor.advance(&mut fake).unwrap();
    let refresh: Vec<_> = fake
        .log
        .iter()
        .filter(|e| e.starts_with("u0.At"))
        .cloned()
        .collect();
    // The first group short-circuits at 801cdaa0; the separate 801cd900 call
    // then changes and repeats 801c82f0.
    assert_eq!(
        refresh,
        [
            "u0.At801c82f0",
            "u0.At801cd900",
            "u0.At801cdaa0",
            "u0.At801c82f0",
            "u0.At801cd900",
            "u0.At801c82f0",
        ]
    );

    let mut network = Fake::new(1);
    network.changed.push_back(true);
    network.mode = 2;
    network.join_active = true;
    let mut cursor = Phase21::new();
    assert!(cursor.advance(&mut network).is_err());
    assert_eq!(cursor.stage(), Stage::Failed);
    assert!(!network.log.contains(&"u0.clear_tail".to_owned()));
}

#[test]
fn waiting_poll_leaves_the_phase_and_skip_word_bypasses_binding() {
    let mut fake = Fake::new(2);
    fake.completions[1].object = None;
    let mut cursor = Phase21::new();
    assert_eq!(
        cursor.advance(&mut fake).unwrap(),
        Advance::Waiting {
            complete: 1,
            users: 2
        }
    );
    assert_eq!(fake.log, ["poll"]);
    fake.completions[1] = linked(4);
    assert_eq!(cursor.advance(&mut fake).unwrap(), Advance::QueuePhase22);
    assert_eq!(cursor.users().len(), 2);
    assert!(cursor.users().iter().all(|u| u.camera_updated));

    let mut skip = Fake::new(1);
    skip.phase_word = SKIP_RESOURCE_WORD;
    let mut cursor = Phase21::new();
    assert_eq!(cursor.advance(&mut skip).unwrap(), Advance::QueuePhase22);
    assert!(cursor.skipped());
    // Completion skips the manager flag for the skip word.
    assert_eq!(skip.log, ["clear_restore"]);

    let mut tail_only = Fake::new(1);
    tail_only.binding_word = SKIP_RESOURCE_WORD;
    let mut cursor = Phase21::new();
    cursor.advance(&mut tail_only).unwrap();
    assert!(!tail_only.log.iter().any(|e| e.starts_with("u0.player")));
    assert!(tail_only.log.contains(&"world_view".to_owned()));
}

#[test]
fn null_player_item_render_camera_and_network_join_are_rejected() {
    let mut fake = Fake::new(1);
    fake.completions[0] = linked(3);
    let mut cursor = Phase21::new();
    assert!(cursor.advance(&mut fake).is_err());
    assert_eq!(fake.log, ["poll", "u0.player=false"]);

    let mut fake = Fake::new(1);
    fake.item_present = false;
    assert!(Phase21::new().advance(&mut fake).is_err());

    let mut fake = Fake::new(1);
    fake.rect = None;
    assert!(Phase21::new().advance(&mut fake).is_err());
    assert!(!fake.log.contains(&"listener".to_owned()));

    let mut fake = Fake::new(1);
    fake.join_active = true;
    assert!(Phase21::new().advance(&mut fake).is_err());
    assert!(!fake.log.contains(&"listener".to_owned()));
}

#[test]
fn a_null_camera_item_skips_registration_and_the_tail_update() {
    let mut fake = Fake::new(1);
    fake.camera_created = false;
    fake.startpoints.clear();
    fake.restore_byte = true;
    fake.byte_646 = 0;
    fake.lookup = true;
    let mut cursor = Phase21::new();
    assert_eq!(cursor.advance(&mut fake).unwrap(), Advance::QueuePhase22);
    for absent in ["register_camera", "update_camera", "startpoint_virtual"] {
        assert!(!fake.log.contains(&absent.to_owned()), "{absent}");
    }
    let tail: Vec<_> = fake
        .log
        .iter()
        .skip_while(|e| *e != "u0.creating=false")
        .skip(1)
        .take(4)
        .cloned()
        .collect();
    assert_eq!(tail, ["800caf40", "80009a40", "80170c90", "listener"]);
    assert_eq!(
        cursor.users()[0],
        UserBinding {
            player_bound: true,
            startpoint: None,
            camera_item: Some(false),
            camera_updated: false,
        }
    );
}

#[test]
fn startpoint_lookup_uses_horizontal_and_vertical_limits_with_nan_failing() {
    let origin = [0.0, 0.0, 0.0, 0.0];
    let at = |x: f32, y: f32, z: f32| [x, y, z, 7.0];
    assert_eq!(find_startpoint_near(&[at(0.0, 0.0, 0.0)], origin), Some(0));
    // Exactly the 0.015 horizontal limit matches (ble); 0.4 vertical fails.
    assert_eq!(
        find_startpoint_near(&[at(STARTPOINT_HORIZONTAL_LIMIT, 0.0, 0.0)], origin),
        Some(0)
    );
    assert_eq!(find_startpoint_near(&[at(0.0, 0.4, 0.0)], origin), None);
    assert_eq!(
        find_startpoint_near(&[at(0.0, -0.39, 0.0)], origin),
        Some(0)
    );
    assert_eq!(find_startpoint_near(&[at(0.0, 0.0, 0.02)], origin), None);
    assert_eq!(
        find_startpoint_near(&[at(f32::NAN, 0.0, 0.0)], origin),
        None
    );
    assert_eq!(
        find_startpoint_near(&[at(0.0, f32::NAN, 0.0)], origin),
        None
    );
    // First catalog match wins; the fourth lane is not read.
    assert_eq!(
        find_startpoint_near(&[at(1.0, 0.0, 0.0), at(0.01, 0.0, 0.0), origin], origin),
        Some(1)
    );
    assert_eq!(find_startpoint_near(&[], origin), None);
    assert_eq!(
        view_rect([-1, 0, i32::MAX, 480]),
        [-1.0, 0.0, 2_147_483_648.0, 480.0]
    );
}
