use super::*;

struct Fake {
    log: Vec<String>,
    slots: [i8; MEMBER_SLOTS],
    interface: Option<bool>,
    mode: (u32, bool),
    completion: bool,
    pending_register: bool,
}
impl Default for Fake {
    fn default() -> Self {
        Self {
            log: Vec::new(),
            slots: [0; MEMBER_SLOTS],
            interface: Some(false),
            mode: (3, false),
            completion: true,
            pending_register: false,
        }
    }
}
impl Target for Fake {
    fn member_slots(&mut self) -> Result<[i8; MEMBER_SLOTS]> {
        self.log.push("scan".into());
        Ok(self.slots)
    }
    fn store_member_slot(&mut self, slot: u8) -> Result<()> {
        self.log.push(format!("slot{slot}"));
        Ok(())
    }
    fn completion_interface_present(&mut self) -> Result<Option<bool>> {
        Ok(self.interface)
    }
    fn notify_interface(&mut self, kind: u32) -> Result<Step<()>> {
        self.log.push(format!("notify{kind}"));
        Ok(Step::Done(()))
    }
    fn update_member_metadata(&mut self) -> Result<Step<()>> {
        self.log.push("metadata".into());
        Ok(Step::Done(()))
    }
    fn session_mode(&mut self) -> Result<(u32, bool)> {
        self.log.push("mode".into());
        Ok(self.mode)
    }
    fn apply_mode_metadata(&mut self) -> Result<Step<()>> {
        self.log.push("mode_meta".into());
        Ok(Step::Done(()))
    }
    fn construct_completion(&mut self) -> Result<Step<bool>> {
        self.log.push("completion".into());
        Ok(Step::Done(self.completion))
    }
    fn notify_completion(&mut self) -> Result<Step<()>> {
        self.log.push("completion_notify".into());
        Ok(Step::Done(()))
    }
    fn register_completion(&mut self) -> Result<Step<()>> {
        if self.pending_register {
            return Ok(Step::Pending("completion_registry_provider"));
        }
        self.log.push("register".into());
        Ok(Step::Done(()))
    }
    fn link_user_interface(&mut self) -> Result<Step<()>> {
        self.log.push("link".into());
        Ok(Step::Done(()))
    }
    fn publish_user_player(&mut self) -> Result<()> {
        self.log.push("user38".into());
        Ok(())
    }
    fn publish_canonical_user(&mut self) -> Result<Step<bool>> {
        self.log.push("canonical".into());
        Ok(Step::Done(true))
    }
    fn post_publication_virtual(&mut self) -> Result<Step<()>> {
        self.log.push("v13c".into());
        Ok(Step::Done(()))
    }
    fn apply_mode_tail(&mut self) -> Result<Step<()>> {
        self.log.push("mode_tail".into());
        Ok(Step::Done(()))
    }
}

#[test]
fn slot_scan_takes_first_zero_signed_byte() {
    assert_eq!(select_member_slot(&[0; 8]), Some(0));
    assert_eq!(select_member_slot(&[1, -1, 0, 0, 1, 1, 1, 1]), Some(2));
    assert_eq!(select_member_slot(&[1; 8]), None);
}

#[test]
fn requires_actual_constructor_return() {
    assert!(Pending::begin(false).is_err());
}

#[test]
fn tutorial_mode_three_runs_in_source_order() {
    let mut f = Fake::default();
    let mut p = Pending::begin(true).unwrap();
    p.advance(&mut f).unwrap();
    assert!(p.returned());
    assert_eq!(
        f.log,
        [
            "scan",
            "slot0",
            "metadata",
            "mode",
            "completion",
            "completion_notify",
            "register",
            "link",
            "user38",
            "canonical",
            "v13c"
        ]
    );
    assert!(!p.slot_notified() && !p.mode_metadata_applied());
    assert_eq!(p.dependency(), "phase21_completion_poll");
}

#[test]
fn full_slots_skip_store_and_notification() {
    let mut f = Fake {
        slots: [1; 8],
        interface: Some(true),
        ..Fake::default()
    };
    let mut p = Pending::begin(true).unwrap();
    p.advance(&mut f).unwrap();
    assert_eq!(p.slot(), Some(None));
    assert!(
        !f.log
            .iter()
            .any(|s| s.starts_with("slot") || s == "notify2")
    );
}

#[test]
fn present_interface_is_notified_and_unknown_pauses() {
    let mut f = Fake {
        interface: Some(true),
        ..Fake::default()
    };
    let mut p = Pending::begin(true).unwrap();
    p.advance(&mut f).unwrap();
    assert!(p.slot_notified());

    let mut f = Fake {
        interface: None,
        ..Fake::default()
    };
    let mut p = Pending::begin(true).unwrap();
    p.advance(&mut f).unwrap();
    assert_eq!(p.dependency(), "completion_interface_unknown");
    assert!(!f.log.contains(&"metadata".to_string()));
}

#[test]
fn modes_one_and_two_run_both_alternate_branches() {
    for mode in [1, 2] {
        let mut f = Fake {
            mode: (mode, false),
            ..Fake::default()
        };
        let mut p = Pending::begin(true).unwrap();
        p.advance(&mut f).unwrap();
        assert!(f.log.contains(&"mode_meta".to_string()));
        assert_eq!(f.log.last().unwrap(), "mode_tail");
    }
    assert!(!mode_branch_runs(1, true));
}

#[test]
fn null_completion_skips_registration_but_still_publishes() {
    let mut f = Fake {
        completion: false,
        ..Fake::default()
    };
    let mut p = Pending::begin(true).unwrap();
    p.advance(&mut f).unwrap();
    assert_eq!(p.completion_present(), Some(false));
    assert!(!f.log.contains(&"register".to_string()));
    assert!(f.log.contains(&"user38".to_string()));
}

#[test]
fn pending_registration_resumes_without_reconstruction() {
    let mut f = Fake {
        pending_register: true,
        ..Fake::default()
    };
    let mut p = Pending::begin(true).unwrap();
    p.advance(&mut f).unwrap();
    assert_eq!(p.dependency(), "completion_registry_provider");
    assert!(!f.log.contains(&"user38".to_string()));
    f.pending_register = false;
    p.advance(&mut f).unwrap();
    assert!(p.returned());
    assert_eq!(f.log.iter().filter(|s| *s == "completion").count(), 1);
}

#[test]
fn phase21_requires_every_user_linked() {
    let linked = Some(CompletionObject {
        kind: 4,
        interface_linked: true,
    });
    let unlinked = Some(CompletionObject {
        kind: 4,
        interface_linked: false,
    });
    let user = |object| UserCompletion {
        user_present: true,
        object,
    };
    assert_eq!(
        poll_phase21(&[user(linked), user(unlinked)]),
        Phase21Poll::Waiting {
            complete: 1,
            users: 2
        }
    );
    assert_eq!(
        poll_phase21(&[user(linked)]),
        Phase21Poll::Ready { users: 1 }
    );
    assert_eq!(
        poll_phase21(&[UserCompletion {
            user_present: false,
            object: linked
        }]),
        Phase21Poll::Waiting {
            complete: 0,
            users: 1
        }
    );
    assert_eq!(poll_phase21(&[]), Phase21Poll::Ready { users: 0 });
}

#[test]
fn binding_requires_kind_four_and_linked_interface() {
    assert!(binds_player(Some(CompletionObject {
        kind: 4,
        interface_linked: true
    })));
    assert!(!binds_player(Some(CompletionObject {
        kind: 3,
        interface_linked: true
    })));
    assert!(!binds_player(None));
}
