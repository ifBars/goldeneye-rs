//! Who has joined, and each phone's latest controls. Time is an argument, so
//! every rule here is testable without a socket.
use crate::{
    outbox::Outbox,
    protocol::{Join, PadState, Refusal, StateMessage},
};
use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::Arc,
    time::{Duration, Instant},
};

/// Split screen has two players, so more phones than that have nothing to do.
pub const MAX_PHONES: usize = 2;
/// A phone whose messages stop for this long is read as neutral, so a Wi-Fi
/// stall cannot keep a player walking or firing.
const STALE: Duration = Duration::from_millis(1000);
/// How long a phone that dropped keeps its place as a neutral controller.
const GRACE: Duration = Duration::from_secs(30);
const WRONG_CODES: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(60);
const MAX_TRACKED_ADDRESSES: usize = 256;
/// Phone controllers use ids no SDL device reaches in practice.
const FIRST_ID: u32 = 0x8000_0000;

/// One phone as a controller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhonePad {
    /// Stays the same when this phone drops and joins again.
    pub id: u32,
    /// False while the phone's place is being kept for it.
    pub connected: bool,
    pub state: PadState,
}

struct Seat {
    id: u32,
    /// Where pictures for this phone go while it is connected.
    outbox: Option<Arc<Outbox>>,
    token: String,
    /// The connection that owns the seat; a newer one replaces it.
    connection: Option<u64>,
    /// When the phone was last heard from.
    seen: Instant,
    state: PadState,
    /// Buttons pressed since the host last read the seat. A tap can begin and
    /// end between two reads.
    tapped: u16,
}

impl Seat {
    fn present(&self, now: Instant) -> bool {
        self.connection.is_some() || now.duration_since(self.seen) < GRACE
    }

    fn release(&mut self) {
        self.state.buttons = 0;
        self.state.stick = [0; 2];
        self.tapped = 0;
    }
}

struct Attempts {
    wrong: u32,
    last: Instant,
}

pub(crate) struct Lobby {
    code: String,
    seats: Vec<Seat>,
    next_id: u32,
    attempts: HashMap<Ipv4Addr, Attempts>,
}

impl Lobby {
    pub fn new(code: String) -> Self {
        Self {
            code,
            seats: Vec::new(),
            next_id: FIRST_ID,
            attempts: HashMap::new(),
        }
    }

    /// Gives `connection` a seat and returns the token that reclaims it.
    /// `fresh_token` is used only for a new seat.
    pub fn join(
        &mut self,
        join: &Join,
        connection: u64,
        address: Ipv4Addr,
        fresh_token: String,
        now: Instant,
    ) -> Result<String, Refusal> {
        self.attempts
            .retain(|_, tried| now.duration_since(tried.last) < LOCKOUT);
        let locked = match self.attempts.get(&address) {
            Some(tried) => tried.wrong >= WRONG_CODES,
            None => self.attempts.len() >= MAX_TRACKED_ADDRESSES,
        };
        if locked {
            return Err(Refusal::Wait);
        }
        if let Some(token) = &join.token
            && let Some(index) = self.seats.iter().position(|seat| seat.token == *token)
        {
            let returning = !self.seats[index].present(now);
            if returning && self.present(now) >= MAX_PHONES {
                return Err(Refusal::Full);
            }
            let seat = &mut self.seats[index];
            seat.release();
            seat.connection = Some(connection);
            seat.outbox = None;
            seat.seen = now;
            return Ok(seat.token.clone());
        }
        if join.code.as_ref() != Some(&self.code) {
            // A forgotten token alone is not a guess at the code.
            if join.code.is_some() {
                let tried = self.attempts.entry(address).or_insert(Attempts {
                    wrong: 0,
                    last: now,
                });
                tried.wrong += 1;
                tried.last = now;
            }
            return Err(Refusal::Code);
        }
        self.attempts.remove(&address);
        if self.present(now) >= MAX_PHONES {
            return Err(Refusal::Full);
        }
        if self.seats.len() >= MAX_PHONES {
            // Someone new takes the place of the phone gone longest.
            let gone = (0..self.seats.len())
                .filter(|&index| !self.seats[index].present(now))
                .min_by_key(|&index| self.seats[index].seen)
                .expect("a seat is free");
            self.seats.remove(gone);
        }
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or(FIRST_ID);
        self.seats.push(Seat {
            id,
            outbox: None,
            token: fresh_token.clone(),
            connection: Some(connection),
            seen: now,
            state: PadState::default(),
            tapped: 0,
        });
        Ok(fresh_token)
    }

    fn present(&self, now: Instant) -> usize {
        self.seats.iter().filter(|seat| seat.present(now)).count()
    }

    fn seat(&mut self, connection: u64) -> Option<&mut Seat> {
        self.seats
            .iter_mut()
            .find(|seat| seat.connection == Some(connection))
    }

    pub fn attach(&mut self, connection: u64, outbox: Arc<Outbox>) {
        if let Some(seat) = self.seat(connection) {
            seat.outbox = Some(outbox);
        }
    }

    pub fn outbox(&self, id: u32) -> Option<&Arc<Outbox>> {
        self.seats
            .iter()
            .find(|seat| seat.id == id)
            .and_then(|seat| seat.outbox.as_ref())
    }

    /// Returns false when another connection has taken the seat over.
    pub fn update(&mut self, connection: u64, message: StateMessage, now: Instant) -> bool {
        let Some(seat) = self.seat(connection) else {
            return false;
        };
        seat.tapped |= message.buttons & !seat.state.buttons;
        seat.state.buttons = message.buttons;
        seat.state.stick = message.stick;
        for (total, look) in seat.state.motion.iter_mut().zip(message.look) {
            *total += f64::from(look);
        }
        seat.seen = now;
        true
    }

    pub fn leave(&mut self, connection: u64, now: Instant) {
        if let Some(seat) = self.seat(connection) {
            seat.connection = None;
            seat.outbox = None;
            seat.release();
            seat.seen = now;
        }
    }

    /// The controllers to read this frame, in join order.
    pub fn read(&mut self, now: Instant) -> Vec<PhonePad> {
        let mut pads = Vec::with_capacity(self.seats.len());
        for seat in &mut self.seats {
            if !seat.present(now) {
                continue;
            }
            if now.duration_since(seat.seen) >= STALE {
                seat.release();
            }
            let mut state = seat.state;
            state.buttons |= std::mem::take(&mut seat.tapped);
            pads.push(PhonePad {
                id: seat.id,
                connected: seat.connection.is_some(),
                state,
            });
        }
        pads
    }
}

#[cfg(test)]
#[path = "tests/lobby.rs"]
mod tests;
