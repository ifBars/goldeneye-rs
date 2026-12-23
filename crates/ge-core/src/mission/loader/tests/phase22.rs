use std::collections::HashMap;

use super::*;
use crate::mission::loader::{
    phase::PhaseState,
    work::{Budget, WorkOwner},
};

fn attempt() -> AttemptId {
    AttemptId::new(41).unwrap()
}

fn phase_after_21(id: AttemptId) -> PhaseState {
    let mut phase = PhaseState::new(id, 21).unwrap();
    phase.apply_case21(id).unwrap();
    phase
}

fn work(id: AttemptId) -> WorkOwner {
    WorkOwner::new(id, Budget { tickets: 4 }).unwrap()
}

struct Fake {
    log: Vec<String>,
    resource: ResourcePoll,
    last_map: bool,
    portal_owner: bool,
    probes: Vec<(f32, f32)>,
    player: bool,
    byte_66a: u8,
    phase26_answers: Vec<bool>,
    phase26_index: usize,
    pending: HashMap<&'static str, usize>,
}

impl Fake {
    fn tutorial() -> Self {
        Self {
            log: Vec::new(),
            resource: ResourcePoll::Complete,
            last_map: true,
            portal_owner: true,
            probes: vec![(1.0, 9.0), (0.0, 2.0), (0.0, -0.0)],
            player: true,
            byte_66a: 0,
            phase26_answers: Vec::new(),
            phase26_index: 0,
            pending: HashMap::new(),
        }
    }

    fn result<T>(&mut self, label: &'static str, value: T) -> Provider<T> {
        if let Some(left) = self.pending.get_mut(label)
            && *left > 0
        {
            *left -= 1;
            return Provider::Pending(label);
        }
        self.log.push(label.to_owned());
        Provider::Done(value)
    }
}

impl Target for Fake {
    fn poll_resource(&mut self) -> Result<ResourcePoll> {
        self.log.push("resource".into());
        Ok(self.resource)
    }

    fn last_map_present(&mut self) -> Result<Provider<bool>> {
        Ok(self.result("last_map", self.last_map))
    }

    fn portal_owner_present(&mut self) -> Result<Provider<bool>> {
        Ok(self.result("portal_owner", self.portal_owner))
    }

    fn portal_count(&mut self) -> Result<Provider<usize>> {
        Ok(self.result("portal_count", self.probes.len()))
    }

    fn probe_portal(&mut self, index: usize, point: [f32; 4]) -> Result<Provider<f32>> {
        let (a, b) = self.probes[index];
        let (label, value) = if point == PORTAL_PROBE_A {
            ("probe_a", a)
        } else {
            assert_eq!(point, PORTAL_PROBE_B);
            ("probe_b", b)
        };
        Ok(self.result(label, value))
    }

    fn report_degenerate_portal(&mut self, index: usize) -> Result<Provider<()>> {
        let result = self.result("report", ());
        if matches!(&result, Provider::Done(())) {
            self.log.push(format!("degenerate:{index}"));
        }
        Ok(result)
    }

    fn player_present(&mut self) -> Result<Provider<bool>> {
        Ok(self.result("player", self.player))
    }

    fn touch_player(&mut self) -> Result<Provider<()>> {
        Ok(self.result("touch_player", ()))
    }

    fn owner_byte_66a(&mut self) -> Result<Provider<u8>> {
        Ok(self.result("byte_66a", self.byte_66a))
    }

    fn set_phase26_gate(&mut self, value: bool) -> Result<()> {
        self.log.push(format!("phase26_gate={value}"));
        Ok(())
    }

    fn clear_owner_byte_669(&mut self) -> Result<()> {
        self.log.push("byte_669=0".into());
        Ok(())
    }

    fn phase26_ready(&mut self) -> Result<Provider<bool>> {
        if let Some(left) = self.pending.get_mut("phase26_ready")
            && *left > 0
        {
            *left -= 1;
            return Ok(Provider::Pending("phase26_ready"));
        }
        let answer = self.phase26_answers[self.phase26_index];
        self.phase26_index += 1;
        self.log.push("phase26_ready".into());
        Ok(Provider::Done(answer))
    }
}

#[test]
fn tutorial_path_audits_portals_and_reaches_phase_twenty_five() {
    let id = attempt();
    let mut phase = phase_after_21(id);
    let work = work(id);
    let mut target = Fake::tutorial();
    let mut cursor = Cursor::new();

    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::Promoted {
            phase: 22,
            frame: FrameAction::InMissionUpdate
        }
    );
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::Queued { phase: 23 }
    );
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::Promoted {
            phase: 23,
            frame: FrameAction::InMissionUpdateThenRestore
        }
    );
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::Queued { phase: 24 }
    );
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::Promoted {
            phase: 24,
            frame: FrameAction::None
        }
    );
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::MissionReady
    );
    assert_eq!((phase.current(), phase.pending()), (25, None));
    assert_eq!(
        cursor.portal_audit(),
        &PortalAudit {
            last_map_present: Some(true),
            portal_owner_present: Some(true),
            portal_count: Some(3),
            visited: 3,
            degenerate: vec![2],
        }
    );
    assert!(cursor.advance(id, &mut phase, &work, &mut target).is_err());
}

#[test]
fn every_provider_pending_resumes_without_replaying_the_completed_prefix() {
    let id = attempt();
    let mut phase = phase_after_21(id);
    let work = work(id);
    let mut target = Fake::tutorial();
    target.probes = vec![(0.0, 0.0)];
    for label in [
        "last_map",
        "portal_owner",
        "portal_count",
        "probe_a",
        "probe_b",
        "report",
        "player",
        "touch_player",
        "byte_66a",
    ] {
        target.pending.insert(label, 1);
    }
    let mut cursor = Cursor::new();
    let mut pendings = Vec::new();
    loop {
        match cursor.advance(id, &mut phase, &work, &mut target).unwrap() {
            Advance::Pending(reason) => pendings.push(reason),
            Advance::MissionReady => break,
            _ => {}
        }
    }
    assert_eq!(
        pendings,
        [
            "last_map",
            "portal_owner",
            "portal_count",
            "probe_a",
            "probe_b",
            "report",
            "player",
            "touch_player",
            "byte_66a",
        ]
    );
    for label in [
        "last_map",
        "portal_owner",
        "portal_count",
        "probe_a",
        "probe_b",
        "report",
        "player",
        "touch_player",
        "byte_66a",
    ] {
        assert_eq!(target.log.iter().filter(|entry| *entry == label).count(), 1);
    }
}

#[test]
fn absent_map_or_portal_owner_skips_only_the_audit_body() {
    for (map, owner, expected) in [
        (
            false,
            true,
            PortalAudit {
                last_map_present: Some(false),
                ..PortalAudit::default()
            },
        ),
        (
            true,
            false,
            PortalAudit {
                last_map_present: Some(true),
                portal_owner_present: Some(false),
                ..PortalAudit::default()
            },
        ),
    ] {
        let id = attempt();
        let mut phase = phase_after_21(id);
        let work = work(id);
        let mut target = Fake::tutorial();
        target.last_map = map;
        target.portal_owner = owner;
        let mut cursor = Cursor::new();
        cursor.advance(id, &mut phase, &work, &mut target).unwrap();
        assert_eq!(
            cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
            Advance::Queued { phase: 23 }
        );
        assert_eq!(cursor.portal_audit(), &expected);
        assert!(!target.log.contains(&"portal_count".to_owned()));
    }
}

#[test]
fn phase_twenty_six_repeats_source_stores_after_a_completed_false_gate() {
    let id = attempt();
    let mut phase = phase_after_21(id);
    let work = work(id);
    let mut target = Fake::tutorial();
    target.last_map = false;
    target.byte_66a = 1;
    target.phase26_answers = vec![false, true];
    target.pending.insert("phase26_ready", 1);
    let mut cursor = Cursor::new();

    loop {
        if cursor.advance(id, &mut phase, &work, &mut target).unwrap() == Advance::EnteredPhase26 {
            break;
        }
    }
    assert_eq!(phase.current(), 26);
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::Pending("phase26_ready")
    );
    // A pending continuation does not replay the two stores.
    assert_eq!(
        target
            .log
            .iter()
            .filter(|entry| entry.as_str() == "phase26_gate=true")
            .count(),
        1
    );
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::Phase26Waiting
    );
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::MissionReady
    );
    assert_eq!(phase.current(), 25);
    assert_eq!(
        target
            .log
            .iter()
            .filter(|entry| entry.as_str() == "phase26_gate=true")
            .count(),
        2
    );
    assert_eq!(
        target
            .log
            .iter()
            .filter(|entry| entry.as_str() == "byte_669=0")
            .count(),
        2
    );
    assert_eq!(target.log.last().unwrap(), "phase26_gate=false");
}

#[test]
fn wait_phase_keeps_work_and_resource_busy_distinct() {
    let id = attempt();
    let mut phase = phase_after_21(id);
    let mut work = work(id);
    work.enqueue(id, 7).unwrap();
    let mut target = Fake::tutorial();
    let mut cursor = Cursor::new();
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::WorkBusy
    );
    assert!(target.log.is_empty());
    work.execute_next(id, |_| Ok(())).unwrap();
    target.resource = ResourcePoll::Busy;
    assert_eq!(
        cursor.advance(id, &mut phase, &work, &mut target).unwrap(),
        Advance::ResourceBusy
    );
    assert_eq!((phase.current(), phase.pending()), (WAIT_PHASE, Some(22)));
}
