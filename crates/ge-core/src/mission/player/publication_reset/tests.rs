use super::*;

#[derive(Default)]
struct Fake {
    multiplayer: u8,
    code: u32,
    action_ready: bool,
    fail_flush: bool,
    log: Vec<String>,
}

impl Fake {
    fn tutorial() -> Self {
        Self {
            code: 0x4540_0015,
            ..Self::default()
        }
    }
    fn note(&mut self, entry: impl Into<String>) {
        self.log.push(entry.into());
    }
}

impl Target for Fake {
    fn multiplayer_byte(&mut self) -> Result<u8> {
        Ok(self.multiplayer)
    }
    fn clear_inventory(&mut self) -> Result<()> {
        self.note("clear");
        Ok(())
    }
    fn level_code(&mut self) -> Result<u32> {
        Ok(self.code)
    }
    fn grant_weapon(&mut self, key: u32) -> Result<Step<()>> {
        self.note(format!("weapon {key:08x}"));
        Ok(Step::Done(()))
    }
    fn grant_gadget(&mut self, key: u32) -> Result<()> {
        self.note(format!("gadget {key:08x}"));
        Ok(())
    }
    fn mark_dirty(&mut self, mask: u32) -> Result<()> {
        self.note(format!("dirty {mask:x}"));
        Ok(())
    }
    fn reselect(&mut self) -> Result<()> {
        self.note("reselect");
        Ok(())
    }
    fn flush_component(&mut self, component: Component) -> Result<Step<()>> {
        ensure!(!self.fail_flush, "authored flush failure");
        self.note(format!("flush {component:?}"));
        Ok(Step::Done(()))
    }
    fn store_mode_word(&mut self, word: u32) -> Result<()> {
        self.note(format!("mode {word}"));
        Ok(())
    }
    fn reset_action(&mut self) -> Result<Step<()>> {
        self.note("action");
        Ok(if self.action_ready {
            Step::Done(())
        } else {
            Step::Pending("action")
        })
    }
    fn mode_virtual(&mut self) -> Result<Step<()>> {
        self.note("virtual");
        Ok(Step::Done(()))
    }
    fn select_script(&mut self) -> Result<Step<()>> {
        self.note("script");
        Ok(Step::Done(()))
    }
}

#[test]
fn level_codes_select_their_loadout() {
    assert_eq!(loadout(0x4540_0015), Loadout::DefaultWeapon);
    assert_eq!(loadout(0x4540_0013), Loadout::DefaultWeapon);
    assert_eq!(loadout(0x4540_0007), Loadout::SizedWeapon);
    assert_eq!(loadout(0x4540_0014), Loadout::SizedWeapon);
    assert_eq!(loadout(0x4540_0001), Loadout::GadgetOnly);
    assert_eq!(loadout(0x4540_0000), Loadout::Full);
    assert_eq!(loadout(0x4541_0015), Loadout::Full);
}

#[test]
fn effects_run_in_source_order_and_resume_at_the_pending_action() {
    let mut fake = Fake::tutorial();
    let mut cursor = Pending::new();
    assert_eq!(cursor.advance(&mut fake).unwrap(), Step::Pending("action"));
    assert_eq!(
        fake.log,
        [
            "clear",
            "weapon 02000830",
            "gadget 02000551",
            "dirty 20",
            "reselect",
            "dirty 40",
            "dirty 80",
            "dirty 100",
            "flush FirstPerson",
            "flush ThirdPerson",
            "mode 2",
            "action",
        ]
    );
    assert_eq!(
        (cursor.stage(), cursor.pending()),
        (Stage::ResetAction, Some("action"))
    );
    fake.log.clear();
    fake.action_ready = true;
    assert_eq!(cursor.advance(&mut fake).unwrap(), Step::Done(()));
    assert_eq!(fake.log, ["action", "virtual", "script"]);
    assert!(cursor.returned());
    fake.log.clear();
    assert_eq!(cursor.advance(&mut fake).unwrap(), Step::Done(()));
    assert!(fake.log.is_empty());
}

#[test]
fn unreconstructed_branches_stop_before_their_effects() {
    let mut fake = Fake::tutorial();
    fake.multiplayer = 1;
    let mut cursor = Pending::new();
    cursor.advance(&mut fake).unwrap();
    assert!(fake.log.is_empty());
    assert_eq!(cursor.stage(), Stage::Multiplayer);
    let mut fake = Fake::tutorial();
    fake.code = 0;
    let mut cursor = Pending::new();
    assert!(matches!(
        cursor.advance(&mut fake).unwrap(),
        Step::Pending(_)
    ));
    assert_eq!(fake.log, ["clear"]);
    assert_eq!(cursor.level_code(), Some(0));
}

#[test]
fn a_level_with_a_gun_leaves_it_to_the_host() {
    for (code, gun) in [(0x4540_0007, true), (0x4540_0015, false)] {
        let mut fake = Fake::tutorial();
        fake.code = code;
        fake.action_ready = true;
        let mut cursor = Pending::new();
        assert_eq!(cursor.advance(&mut fake).unwrap(), Step::Done(()));
        assert_eq!(fake.log[1], "weapon 02000830");
        assert_eq!(cursor.host_gun(), gun);
    }
}

#[test]
fn a_failed_effect_latches() {
    let mut fake = Fake::tutorial();
    fake.fail_flush = true;
    let mut cursor = Pending::new();
    assert!(cursor.advance(&mut fake).is_err());
    assert_eq!(cursor.stage(), Stage::Failed);
    fake.fail_flush = false;
    assert!(cursor.advance(&mut fake).is_err());
}
