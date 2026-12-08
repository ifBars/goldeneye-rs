use super::*;
use anyhow::bail;

#[derive(Default)]
struct Fake {
    name: Vec<u16>,
    calls: Vec<&'static str>,
    receiver: Option<bool>,
    fail_notify: bool,
}
impl NameTarget for Fake {
    fn current_name(&mut self) -> Result<Step<&[u16]>> {
        self.calls.push("compare");
        Ok(Step::Done(&self.name))
    }

    fn write_name(&mut self, name: &[u16]) -> Result<Step<()>> {
        self.calls.push("write");
        self.name = name.to_vec();
        Ok(Step::Done(()))
    }

    fn has_receiver(&mut self) -> Result<Step<bool>> {
        self.calls.push("receiver");
        Ok(self.receiver.map_or(Step::Pending("receiver"), Step::Done))
    }

    fn notify(&mut self, event: u8) -> Result<Step<()>> {
        assert_eq!(event, 2);
        self.calls.push("notify");
        if self.fail_notify {
            bail!("notification failed");
        }
        Ok(Step::Done(()))
    }
}

#[test]
fn empty_and_equal_names_still_allow_notification() {
    for incoming in [&[][..], &[0x58][..]] {
        let mut target = Fake {
            name: vec![0x58],
            receiver: Some(true),
            ..Fake::default()
        };
        assert_eq!(
            Application::new(incoming, false)
                .unwrap()
                .advance(&mut target)
                .unwrap(),
            Step::Done(())
        );
        assert_eq!(target.name, [0x58]);
        if incoming.is_empty() {
            assert_eq!(target.calls, ["receiver", "notify"]);
        } else {
            assert_eq!(target.calls, ["compare", "receiver", "notify"]);
        }
    }
}

#[test]
fn waiting_for_receiver_never_replays_the_completed_write() {
    let mut target = Fake::default();
    let mut apply = Application::new(&[0x59], false).unwrap();
    assert_eq!(
        apply.advance(&mut target).unwrap(),
        Step::Pending("receiver")
    );
    assert_eq!(target.name, [0x59]);
    target.receiver = Some(true);
    assert_eq!(apply.advance(&mut target).unwrap(), Step::Done(()));
    assert_eq!(apply.advance(&mut target).unwrap(), Step::Done(()));
    assert_eq!(
        target.calls,
        ["compare", "write", "receiver", "receiver", "notify"]
    );
}

#[test]
fn suppressed_or_absent_receiver_never_delivers_an_event() {
    for suppress in [false, true] {
        let mut target = Fake {
            receiver: Some(false),
            ..Fake::default()
        };
        let mut apply = Application::new(&[0x5a], suppress).unwrap();
        assert_eq!(apply.advance(&mut target).unwrap(), Step::Done(()));
        assert_eq!(target.name, [0x5a]);
        assert_eq!(
            target.calls,
            if suppress {
                &["compare", "write"][..]
            } else {
                &["compare", "write", "receiver"][..]
            }
        );
    }
}

#[test]
fn callback_error_keeps_the_written_name_and_is_not_replayed() {
    let mut target = Fake {
        receiver: Some(true),
        fail_notify: true,
        ..Fake::default()
    };
    let mut apply = Application::new(&[0x5a], false).unwrap();
    assert!(apply.advance(&mut target).is_err());
    assert!(apply.advance(&mut target).is_err());
    assert_eq!(target.name, [0x5a]);
    assert_eq!(target.calls, ["compare", "write", "receiver", "notify"]);
}
