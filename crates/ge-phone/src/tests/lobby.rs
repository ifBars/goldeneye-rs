use super::*;
use crate::protocol::Button;

const HOME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20);

struct Table {
    lobby: Lobby,
    start: Instant,
}

impl Table {
    fn new() -> Self {
        Self {
            lobby: Lobby::new("123456".into()),
            start: Instant::now(),
        }
    }
    fn at(&self, seconds: f32) -> Instant {
        self.start + Duration::from_secs_f32(seconds)
    }
    fn code(&mut self, connection: u64, code: &str, seconds: f32) -> Result<String, Refusal> {
        let join = Join {
            code: Some(code.into()),
            token: None,
        };
        let now = self.at(seconds);
        self.lobby
            .join(&join, connection, HOME, format!("token{connection}"), now)
    }
    fn token(&mut self, connection: u64, token: &str, seconds: f32) -> Result<String, Refusal> {
        let join = Join {
            token: Some(token.into()),
            code: None,
        };
        let now = self.at(seconds);
        self.lobby.join(&join, connection, HOME, "new".into(), now)
    }
    fn send(&mut self, connection: u64, buttons: u16, look: [f32; 2], seconds: f32) -> bool {
        let message = StateMessage {
            buttons,
            stick: [1000, -2000],
            look,
        };
        let now = self.at(seconds);
        self.lobby.update(connection, message, now)
    }
    fn read(&mut self, seconds: f32) -> Vec<PhonePad> {
        let now = self.at(seconds);
        self.lobby.read(now)
    }
}

#[test]
fn a_joined_phone_becomes_a_controller() {
    let mut table = Table::new();
    assert!(table.read(0.).is_empty());
    assert_eq!(table.code(1, "000000", 0.), Err(Refusal::Code));
    assert!(!table.send(1, 1, [0.; 2], 0.), "not joined");
    table.code(2, "123456", 0.).unwrap();
    assert!(table.send(2, 1 << Button::West as u8, [0.5, 0.25], 0.1));
    assert!(table.send(2, 1 << Button::West as u8, [0.5, 0.25], 0.2));
    let pads = table.read(0.2);
    assert_eq!(pads.len(), 1);
    assert!(pads[0].connected && pads[0].id >= FIRST_ID);
    assert!(pads[0].state.held(Button::West));
    assert_eq!(pads[0].state.stick, [1000, -2000]);
    assert_eq!(pads[0].state.motion, [1., 0.5], "drags add up");
    assert_eq!(table.read(0.3)[0].state.motion, [1., 0.5]);
}

#[test]
fn a_tap_between_two_reads_is_seen_once() {
    let mut table = Table::new();
    table.code(1, "123456", 0.).unwrap();
    table.send(1, 1, [0.; 2], 0.01);
    table.send(1, 0, [0.; 2], 0.02);
    assert_eq!(table.read(0.03)[0].state.buttons, 1);
    assert_eq!(table.read(0.04)[0].state.buttons, 0);
}

#[test]
fn a_silent_phone_lets_go() {
    let mut table = Table::new();
    table.code(1, "123456", 0.).unwrap();
    table.send(1, 1, [0.1, 0.], 0.);
    assert_eq!(table.read(0.9)[0].state.buttons, 1);
    let state = table.read(1.1)[0].state;
    assert_eq!((state.buttons, state.stick), (0, [0; 2]));
    assert!(state.motion[0] > 0., "the total never jumps back");
}

#[test]
fn a_dropped_phone_keeps_its_place_and_identity() {
    let mut table = Table::new();
    let token = table.code(1, "123456", 0.).unwrap();
    table.send(1, 1, [0.; 2], 0.);
    let id = table.read(0.)[0].id;
    let leaving = table.at(1.);
    table.lobby.leave(1, leaving);
    let kept = table.read(20.);
    assert_eq!((kept[0].id, kept[0].connected), (id, false));
    assert_eq!(kept[0].state.buttons, 0);
    assert_eq!(table.token(2, &token, 25.), Ok(token.clone()));
    assert!(table.read(25.)[0].connected);
    let leaving = table.at(26.);
    table.lobby.leave(2, leaving);
    assert!(table.read(60.).is_empty(), "the place is given up");
    table.token(3, &token, 100.).unwrap();
    assert_eq!(table.read(100.)[0].id, id, "but not forgotten");
}

#[test]
fn a_newer_connection_replaces_the_old_one() {
    let mut table = Table::new();
    let token = table.code(1, "123456", 0.).unwrap();
    table.token(2, &token, 1.).unwrap();
    assert!(!table.send(1, 1, [0.; 2], 1.));
    let late = table.at(2.);
    table.lobby.leave(1, late);
    assert!(table.read(2.)[0].connected, "the old exit changes nothing");
}

#[test]
fn places_are_limited_and_reused() {
    let mut table = Table::new();
    let first = table.code(1, "123456", 0.).unwrap();
    table.code(2, "123456", 0.).unwrap();
    assert_eq!(table.code(3, "123456", 1.), Err(Refusal::Full));
    let leaving = table.at(1.);
    table.lobby.leave(1, leaving);
    assert_eq!(table.code(3, "123456", 20.), Err(Refusal::Full));
    table.send(2, 0, [0.; 2], 40.);
    table.code(3, "123456", 40.).unwrap();
    assert_eq!(table.read(40.).len(), 2);
    assert_eq!(table.token(4, &first, 41.), Err(Refusal::Code), "replaced");
}

#[test]
fn a_returning_phone_does_not_exceed_the_limit() {
    let mut table = Table::new();
    let first = table.code(1, "123456", 0.).unwrap();
    let leaving = table.at(0.);
    table.lobby.leave(1, leaving);
    table.code(2, "123456", 40.).unwrap();
    // The absent seat is still remembered, so it can come back beside the new one.
    table.token(3, &first, 41.).unwrap();
    assert_eq!(table.read(41.).len(), 2);
}

#[test]
fn guessing_the_code_locks_an_address_out() {
    let mut table = Table::new();
    for guess in 0..WRONG_CODES {
        let guessed = table.code(u64::from(guess), "999999", 0.);
        assert_eq!(guessed, Err(Refusal::Code));
    }
    assert_eq!(table.code(9, "123456", 59.), Err(Refusal::Wait));
    let other = Join {
        code: Some("123456".into()),
        token: None,
    };
    let now = table.at(59.);
    let elsewhere = Ipv4Addr::new(192, 168, 1, 21);
    assert!(
        table
            .lobby
            .join(&other, 10, elsewhere, "t".into(), now)
            .is_ok()
    );
    assert!(table.code(11, "123456", 61.).is_ok());
}

#[test]
fn a_forgotten_token_is_not_a_guess() {
    let mut table = Table::new();
    for connection in 0..10 {
        assert_eq!(table.token(connection, "old", 0.), Err(Refusal::Code));
    }
    assert!(table.code(11, "123456", 0.).is_ok());
}
