use super::*;
use anyhow::anyhow;

/// Synthetic owner that records every source effect in order.
#[derive(Default)]
struct Fake {
    log: Vec<String>,
    b5e4: Option<u8>,
    w1024: Option<u32>,
    bd9: Option<u8>,
    w710: Option<u32>,
    d24: Option<u8>,
    physics: bool,
    draws: Vec<u32>,
    pending_request: Option<usize>,
    pending_associate: Option<usize>,
    pending_game: bool,
    fail_request: Option<usize>,
}
impl PredicateFields for Fake {
    fn byte_5e4(&mut self) -> Result<Option<u8>> {
        self.log.push("r5e4".into());
        Ok(self.b5e4)
    }
    fn word_1024(&mut self) -> Result<Option<u32>> {
        self.log.push("r1024".into());
        Ok(self.w1024)
    }
    fn byte_bd9(&mut self) -> Result<Option<u8>> {
        self.log.push("rbd9".into());
        Ok(self.bd9)
    }
    fn word_710(&mut self) -> Result<Option<u32>> {
        self.log.push("r710".into());
        Ok(self.w710)
    }
    fn byte_d24(&mut self) -> Result<Option<u8>> {
        self.log.push("rd24".into());
        Ok(self.d24)
    }
}
impl Target for Fake {
    fn invalidate_selected_cache(&mut self) -> Result<Step<()>> {
        self.log.push("validity".into());
        Ok(Step::Done(()))
    }
    fn store_d08_literal(&mut self) -> Result<()> {
        self.log.push("d08".into());
        Ok(())
    }
    fn bind_game_settings_slot(&mut self) -> Result<Step<()>> {
        if self.pending_game {
            return Ok(Step::Pending("game_owner_unavailable"));
        }
        self.log.push("game94".into());
        Ok(Step::Done(()))
    }
    fn reset_state_cache(&mut self) -> Result<Step<()>> {
        self.log.push("array64".into());
        Ok(Step::Done(()))
    }
    fn store_base_1bc(&mut self) -> Result<()> {
        self.log.push("1bc".into());
        Ok(())
    }
    fn mark_physics(&mut self) -> Result<Step<bool>> {
        self.log.push(format!("physics:{}", self.physics));
        Ok(Step::Done(self.physics))
    }
    fn store_default_vector(&mut self, index: usize) -> Result<()> {
        self.log.push(format!("vec{index}"));
        Ok(())
    }
    fn store_marker(&mut self, marker: Marker) -> Result<()> {
        self.log
            .push(format!("m{:x}={:x}", marker.offset(), marker.value()));
        Ok(())
    }
    fn manager_request(&mut self, ordinal: usize, key: u32) -> Result<Step<()>> {
        if self.fail_request == Some(ordinal) {
            return Err(anyhow!("manager provider failed"));
        }
        if self.pending_request == Some(ordinal) {
            return Ok(Step::Pending("manager_request_provider"));
        }
        self.log.push(format!("req{ordinal}:{key:x}"));
        Ok(Step::Done(()))
    }
    fn draw_u32(&mut self) -> Result<u32> {
        let draw = self.draws.remove(0);
        self.log.push(format!("draw:{draw}"));
        Ok(draw)
    }
    fn store_selection(&mut self, selection: usize, key: u32) -> Result<()> {
        self.log.push(format!("sel{selection}:{key:x}"));
        Ok(())
    }
    fn manager_associate(&mut self, selection: usize, key: u32) -> Result<Step<()>> {
        if self.pending_associate == Some(selection) {
            return Ok(Step::Pending("manager_association_provider"));
        }
        self.log.push(format!("assoc{selection}:{key:x}"));
        Ok(Step::Done(()))
    }
    fn store_item_final(&mut self) -> Result<()> {
        self.log.push("item168".into());
        Ok(())
    }
}

/// Authored table: keys 0xa0..0xad, distinct from any original values.
struct Synth {
    starts: [u32; 5],
    counts: [u32; 5],
    reads: Vec<String>,
}
impl Table for Synth {
    fn key(&mut self, index: usize) -> Result<u32> {
        self.reads.push(format!("key{index}"));
        Ok(0xa0 + index as u32)
    }
    fn start(&mut self, s: usize) -> Result<u32> {
        self.reads.push(format!("start{s}"));
        Ok(self.starts[s])
    }
    fn count(&mut self, s: usize) -> Result<u32> {
        self.reads.push(format!("count{s}"));
        Ok(self.counts[s])
    }
}
fn synth() -> Synth {
    Synth {
        starts: [0, 2, 5, 9, 13],
        counts: [2, 0, 3, 4, 1],
        reads: Vec::new(),
    }
}
fn fresh() -> Fake {
    Fake {
        b5e4: Some(0),
        w710: Some(0x0900_0001),
        physics: true,
        draws: vec![7, 10, 6, 0],
        ..Fake::default()
    }
}

#[test]
fn predicate_reads_lazily_in_source_order() {
    let mut f = Fake {
        b5e4: Some(0x80),
        w1024: Some(5),
        ..Fake::default()
    };
    let out = evaluate_predicate(&mut f).unwrap();
    assert_eq!(
        out,
        PredicateOutcome::Returned {
            low_byte: 1,
            reads: vec![PredicateRead::Byte5e4(0x80), PredicateRead::Word1024(5)]
        }
    );
    assert_eq!(f.log, ["r5e4", "r1024"]);

    let mut f = Fake {
        b5e4: Some(1),
        w1024: Some(0),
        bd9: Some(0),
        ..Fake::default()
    };
    assert!(matches!(
        evaluate_predicate(&mut f).unwrap(),
        PredicateOutcome::Returned { low_byte: 0, .. }
    ));
    assert_eq!(f.log, ["r5e4", "r1024", "rbd9"]);
}

#[test]
fn predicate_mode_branch_returns_raw_d24_and_never_reads_other_fields() {
    for (mode, d24, expected, reads_d24) in [
        (0x0900_0765, Some(9), 1, false),
        (0x0900_07a7, None, 1, false),
        (0x0900_0a8b, Some(0x42), 0x42, true),
        (0x0900_0b7a, Some(0), 0, true),
        (0x0900_071e, Some(9), 0, false),
    ] {
        let mut f = Fake {
            b5e4: Some(0),
            w710: Some(mode),
            d24,
            ..Fake::default()
        };
        let PredicateOutcome::Returned { low_byte, .. } = evaluate_predicate(&mut f).unwrap()
        else {
            panic!("unexpected unknown");
        };
        assert_eq!(low_byte, expected);
        assert_eq!(f.log.contains(&"rd24".to_string()), reads_d24);
        assert!(!f.log.contains(&"r1024".to_string()));
    }
}

#[test]
fn unknown_predicate_field_pauses_without_defaulting() {
    let mut f = Fake {
        b5e4: Some(0),
        w710: Some(0x0900_0a8b),
        d24: None,
        ..fresh()
    };
    let mut p = Pending::new();
    p.advance(&mut f, &mut synth()).unwrap();
    assert_eq!(p.stage(), Stage::Predicate);
    assert_eq!(p.pending(), Some("initializer_predicate_field_unknown"));
    assert!(!p.d08_written());
    assert!(!f.log.contains(&"game94".to_string()));
}

#[test]
fn full_tail_runs_in_source_order() {
    let mut f = fresh();
    let mut t = synth();
    let mut p = Pending::new();
    p.advance(&mut f, &mut t).unwrap();
    assert_eq!(p.initializer_return(), Some(1));
    let mut expected: Vec<String> = [
        "validity",
        "r5e4",
        "r710",
        "game94",
        "array64",
        "1bc",
        "physics:true",
        "vec0",
        "vec1",
        "vec2",
        "m618=1",
        "m1130=0",
        "m1134=ffffffff",
        "m114c=ffffffff",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for i in 0..14 {
        expected.push(format!("req{i}:{:x}", 0xa0 + i));
    }
    // counts [2,0,3,4,1], starts [0,2,5,9,13], draws 7,10,6,0.
    for (s, draw, key) in [
        (0, Some(7), 0xa0 + 1),
        (1, None, 0xa0 + 2),
        (2, Some(10), 0xa0 + 5 + 1),
        (3, Some(6), 0xa0 + 9 + 2),
        (4, Some(0), 0xa0 + 13),
    ] {
        if let Some(draw) = draw {
            expected.push(format!("draw:{draw}"));
        }
        expected.push(format!("sel{s}:{key:x}"));
        expected.push(format!("assoc{s}:{key:x}"));
    }
    expected.push("item168".into());
    assert_eq!(f.log, expected);
    assert!(!p.d08_written());
    assert_eq!(p.selections()[1].draw, None);
    assert_eq!(p.dependency(), "player_constructor_tail");
}

#[test]
fn start_is_read_after_the_draw() {
    let mut f = fresh();
    let mut t = synth();
    Pending::new().advance(&mut f, &mut t).unwrap();
    let pos = |name: &str| t.reads.iter().position(|r| r == name).unwrap();
    assert!(pos("count0") < pos("start0"));
    assert!(pos("start0") < pos("start1"));
}

#[test]
fn nonzero_predicate_writes_d08_and_null_physics_is_a_skip() {
    let mut f = Fake {
        w710: Some(0x0900_0765),
        physics: false,
        ..fresh()
    };
    let mut p = Pending::new();
    p.advance(&mut f, &mut synth()).unwrap();
    assert!(p.d08_written());
    assert_eq!(p.physics_present(), Some(false));
    let d08 = f.log.iter().position(|s| s == "d08").unwrap();
    let game = f.log.iter().position(|s| s == "game94").unwrap();
    assert!(d08 < game);
}

#[test]
fn pending_association_resumes_without_redrawing() {
    let mut f = Fake {
        pending_associate: Some(2),
        ..fresh()
    };
    let mut t = synth();
    let mut p = Pending::new();
    p.advance(&mut f, &mut t).unwrap();
    assert_eq!(p.stage(), Stage::Selections);
    assert_eq!(p.pending(), Some("manager_association_provider"));
    assert!(p.selections()[2].stored && !p.selections()[2].associated);
    let draws_before = f.log.iter().filter(|s| s.starts_with("draw")).count();
    f.pending_associate = None;
    p.advance(&mut f, &mut t).unwrap();
    assert_eq!(p.initializer_return(), Some(1));
    let draws_after = f.log.iter().filter(|s| s.starts_with("draw")).count();
    assert_eq!(draws_after, draws_before + 2);
    assert_eq!(f.log.iter().filter(|s| s.starts_with("sel2")).count(), 1);
}

#[test]
fn pending_request_keeps_completed_prefix() {
    let mut f = Fake {
        pending_request: Some(4),
        ..fresh()
    };
    let mut t = synth();
    let mut p = Pending::new();
    p.advance(&mut f, &mut t).unwrap();
    assert_eq!(p.requested_keys().len(), 4);
    f.pending_request = None;
    p.advance(&mut f, &mut t).unwrap();
    assert_eq!(p.requested_keys().len(), 14);
    assert_eq!(f.log.iter().filter(|s| s.starts_with("req0:")).count(), 1);
    assert_eq!(f.log.iter().filter(|s| *s == "validity").count(), 1);
}

#[test]
fn unavailable_game_owner_stops_before_its_store() {
    let mut f = Fake {
        pending_game: true,
        ..fresh()
    };
    let mut p = Pending::new();
    p.advance(&mut f, &mut synth()).unwrap();
    assert_eq!(p.dependency(), "game_owner_unavailable");
    assert!(!f.log.contains(&"array64".to_string()));
}

#[test]
fn provider_failure_latches_and_forbids_replay() {
    let mut f = Fake {
        fail_request: Some(3),
        ..fresh()
    };
    let mut t = synth();
    let mut p = Pending::new();
    assert!(p.advance(&mut f, &mut t).is_err());
    assert_eq!(p.stage(), Stage::Failed);
    assert_eq!(p.requested_keys().len(), 3);
    f.fail_request = None;
    assert!(p.advance(&mut f, &mut t).is_err());
    assert_eq!(p.initializer_return(), None);
}

#[test]
fn out_of_range_selection_key_is_an_error() {
    let mut f = fresh();
    let mut t = Synth {
        starts: [13, 0, 0, 0, 0],
        counts: [3, 0, 0, 0, 0],
        reads: Vec::new(),
    };
    // draw 7 % 3 = 1, start 13 + 1 = 14 is beyond the 14-key table.
    assert!(Pending::new().advance(&mut f, &mut t).is_err());
    assert!(f.log.iter().all(|s| !s.starts_with("sel0")));
}

#[test]
fn default_vectors_are_max_with_positive_zero_w() {
    let lanes = default_vector_lanes();
    assert_eq!(f32::from_bits(lanes[0]), f32::MAX);
    assert_eq!(lanes[3], 0);
}

#[test]
fn state_words_change_with_progress() {
    let collect = |p: &Pending| {
        let mut words = Vec::new();
        p.visit_state_words(|w| words.push(w));
        words
    };
    let mut p = Pending::new();
    let before = collect(&p);
    p.advance(&mut fresh(), &mut synth()).unwrap();
    assert_ne!(before, collect(&p));
}
