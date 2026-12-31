//! Everything sent to one phone after its request: a writer thread owns the
//! sending side of the socket, so a picture never waits for the reader and two
//! messages never interleave.
use crate::video::{self, Frame};
use std::{
    io::{self, Read, Write},
    net::TcpStream,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
};

/// Pictures sent but not yet shown. A second one hides the round trip; more
/// would only add delay when the network is slow.
const MAX_IN_FLIGHT: u32 = 2;

#[derive(Default)]
struct State {
    /// Whole WebSocket messages, sent before any picture.
    control: Vec<u8>,
    /// Only the newest picture matters.
    frame: Option<Frame>,
    in_flight: u32,
    /// The picture size the phone asked for.
    view: Option<[u32; 2]>,
    closed: bool,
}

#[derive(Default)]
pub(crate) struct Outbox {
    state: Mutex<State>,
    changed: Condvar,
}

enum Item {
    Control(Vec<u8>),
    Frame(Frame),
}

impl Outbox {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send_control(&self, bytes: &mut Vec<u8>) {
        self.state().control.append(bytes);
        self.changed.notify_one();
    }

    pub fn set_view(&self, view: Option<[u32; 2]>) {
        let mut state = self.state();
        state.view = view;
        state.frame = None;
    }

    pub fn shown(&self) {
        let mut state = self.state();
        state.in_flight = state.in_flight.saturating_sub(1);
        self.changed.notify_one();
    }

    /// The picture size to draw now; `None` while the phone wants none or
    /// still has enough to show.
    pub fn wanted(&self) -> Option<[u32; 2]> {
        let state = self.state();
        state
            .view
            .filter(|_| !state.closed && state.in_flight < MAX_IN_FLIGHT)
    }

    pub fn send_frame(&self, frame: Frame) {
        let mut state = self.state();
        if state.view.is_some() {
            state.frame = Some(frame);
            self.changed.notify_one();
        }
    }

    /// Ends the writer once the waiting messages are sent.
    pub fn close(&self) {
        self.state().closed = true;
        self.changed.notify_one();
    }

    fn next(&self) -> Option<Item> {
        let mut state = self.state();
        loop {
            if !state.control.is_empty() {
                return Some(Item::Control(std::mem::take(&mut state.control)));
            }
            if state.closed {
                return None;
            }
            if state.in_flight < MAX_IN_FLIGHT
                && let Some(frame) = state.frame.take()
            {
                state.in_flight += 1;
                return Some(Item::Frame(frame));
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Runs until closed or the phone stops accepting data.
    pub fn write_to(&self, stream: &mut impl Write) -> anyhow::Result<()> {
        while let Some(item) = self.next() {
            match item {
                Item::Control(bytes) => stream.write_all(&bytes)?,
                Item::Frame(frame) => {
                    let jpeg = video::encode(&frame)?;
                    stream.write_all(&video::message_head(jpeg.len()))?;
                    stream.write_all(&jpeg)?;
                }
            }
        }
        Ok(())
    }
}

/// The reader's view of the socket: reads come from it, writes go to the
/// outbox in whole messages.
pub(crate) struct Duplex {
    stream: TcpStream,
    pending: Vec<u8>,
    outbox: Arc<Outbox>,
}

impl Duplex {
    pub fn new(stream: TcpStream, outbox: Arc<Outbox>) -> Self {
        Self {
            stream,
            pending: Vec::new(),
            outbox,
        }
    }
}

impl Read for Duplex {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buffer)
    }
}

impl Write for Duplex {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            self.outbox.send_control(&mut self.pending);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/outbox.rs"]
mod tests;
