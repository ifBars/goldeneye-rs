use super::*;

#[derive(Default)]
struct Fake {
    log: Vec<String>,
    other_handler: bool,
    restart: u8,
    pending: Option<&'static str>,
}

impl Fake {
    fn call(&mut self, label: &'static str) -> Result<Step<()>> {
        if self.pending == Some(label) {
            return Ok(Step::Pending(label));
        }
        self.log.push(label.to_owned());
        Ok(Step::Done(()))
    }
}

impl StartPointTarget for Fake {
    fn animator_event_100(&mut self) -> Result<Step<()>> {
        self.call("event")
    }
    fn handler_is_player(&mut self) -> Result<bool> {
        Ok(!self.other_handler)
    }
    fn call_8010ff60(&mut self) -> Result<Step<()>> {
        self.call("ff60")
    }
    fn call_80157650(&mut self, animation: u32) -> Result<Step<()>> {
        self.log.push(format!("anim {animation:#010x}"));
        Ok(Step::Done(()))
    }
    fn game_byte_37c(&mut self) -> Result<u8> {
        Ok(self.restart)
    }
    fn player_virtual_138(&mut self) -> Result<Step<()>> {
        self.call("v138")
    }
    fn store_player_byte_1030(&mut self, value: u8) -> Result<()> {
        self.log.push(format!("byte {value}"));
        Ok(())
    }
    fn store_numeric1(&mut self, value: u32) -> Result<()> {
        self.log.push(format!("numeric1 {value:#010x}"));
        Ok(())
    }
}

const FIELDS: StartPointFields = StartPointFields {
    mask: ANIMATOR_PROPERTY,
    flags: 2,
    numeric1: 9,
    numeric6: 0x0900_0042,
};

#[test]
fn every_branch_runs_in_source_order() {
    let mut fake = Fake {
        restart: 1,
        ..Fake::default()
    };
    assert_eq!(attached(FIELDS, &mut fake).unwrap(), Step::Done(()));
    assert_eq!(
        fake.log,
        [
            "event",
            "ff60",
            "anim 0x09000042",
            "v138",
            "byte 1",
            "numeric1 0xa0000009"
        ]
    );
}

#[test]
fn clear_inputs_only_store_the_two_results() {
    let mut fake = Fake::default();
    let fields = StartPointFields {
        mask: 0,
        flags: 0,
        // Bit 2 suppresses the 0x8010ff60 branch even with bit 3 set.
        numeric1: 0xc,
        numeric6: 0x0900_0000,
    };
    assert_eq!(attached(fields, &mut fake).unwrap(), Step::Done(()));
    assert_eq!(fake.log, ["byte 0", "numeric1 0x2000000c"]);
}

#[test]
fn another_handler_only_marks_the_trigger() {
    let mut fake = Fake {
        other_handler: true,
        ..Fake::default()
    };
    attached(FIELDS, &mut fake).unwrap();
    assert_eq!(fake.log, ["event", "numeric1 0x20000009"]);
}

#[test]
fn a_pending_call_stops_before_every_store() {
    let mut fake = Fake {
        pending: Some("ff60"),
        ..Fake::default()
    };
    assert_eq!(attached(FIELDS, &mut fake).unwrap(), Step::Pending("ff60"));
    assert_eq!(fake.log, ["event"]);
}
