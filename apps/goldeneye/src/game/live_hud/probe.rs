//! Authored HUD events for bounded developer probes. They enter `LiveHud` the
//! way a trigger's request does, but no trigger issued them.
use super::LiveHud;
use anyhow::{Context, Result, bail, ensure};
use std::collections::VecDeque;

const MAXIMUM_EVENTS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// Row of the key-sorted hint table.
    Hint(usize),
    /// Text token.
    Notice(u32),
}

impl Event {
    pub(in crate::game) fn apply(self, hud: &mut LiveHud) -> Result<()> {
        match self {
            Self::Hint(row) => {
                let key = hud
                    .hint_key(row)
                    .with_context(|| format!("hint row {row} is outside the table"))?;
                hud.show_hint(key).map(|_| ())
            }
            Self::Notice(token) => hud.notice(token),
        }
    }
}

/// Events in frame order, handed over one per mission frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Script(VecDeque<(u64, Event)>);

fn event(text: &str) -> Result<(u64, Event)> {
    let mut parts = text.splitn(3, ':');
    let (Some(frame), Some(kind), Some(value)) = (parts.next(), parts.next(), parts.next()) else {
        bail!("expected FRAME:hint:ROW or FRAME:notice:TOKEN");
    };
    let event = match kind {
        "hint" => Event::Hint(value.parse().context("hint row")?),
        "notice" => {
            let digits = value.strip_prefix("0x").unwrap_or(value);
            Event::Notice(u32::from_str_radix(digits, 16).context("notice token")?)
        }
        other => bail!("unknown HUD event {other:?}"),
    };
    Ok((frame.parse().context("frame number")?, event))
}

impl Script {
    pub fn parse(texts: &[String]) -> Result<Self> {
        ensure!(texts.len() <= MAXIMUM_EVENTS, "too many HUD events");
        let mut events = texts
            .iter()
            .map(|text| event(text).with_context(|| format!("--dev-hud {text:?}")))
            .collect::<Result<Vec<_>>>()?;
        events.sort_by_key(|&(frame, _)| frame);
        Ok(Self(events.into()))
    }

    /// The next event, once `frame` mission frames have run.
    pub fn due(&self, frame: u64) -> Option<Event> {
        self.0
            .front()
            .filter(|(due, _)| *due <= frame)
            .map(|&(_, event)| event)
    }

    /// The worker accepted the event `due` returned.
    pub fn sent(&mut self) {
        self.0.pop_front();
    }
}
