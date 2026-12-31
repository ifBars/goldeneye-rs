//! Authored keyboard and mouse events for hidden probes. They enter the same
//! `KeyboardMouse` mapper as real window events, so a probe exercises the
//! ordinary input path. Events are timed in presented gameplay frames.
use super::{bindings::Input, keyboard::KeyboardMouse};
use anyhow::{Context, Result, bail, ensure};

const MAXIMUM_EVENTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    Press(Input, bool),
    /// Window fractions, x right and y down.
    Cursor([f64; 2]),
    /// Raw mouse counts, x right and y down.
    Mouse([f64; 2]),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Script {
    /// Sorted by frame, keeping the authored order within a frame.
    events: Vec<(u32, Action)>,
    next: usize,
}

fn event(text: &str) -> Result<(u32, Action)> {
    let mut parts = text.splitn(3, ':');
    let (Some(frame), Some(kind), Some(value)) = (parts.next(), parts.next(), parts.next()) else {
        bail!("expected FRAME:down|up|cursor|mouse:VALUE");
    };
    let frame = frame.parse().context("frame number")?;
    let action = match kind {
        "down" | "up" => {
            let input = Input::try_from(value.to_owned()).map_err(anyhow::Error::msg)?;
            Action::Press(input, kind == "down")
        }
        "cursor" => {
            let (x, y) = value.split_once(',').context("cursor needs X,Y")?;
            let position: [f64; 2] = [x.parse()?, y.parse()?];
            ensure!(
                position.iter().all(|v| (0.0..=1.0).contains(v)),
                "cursor fractions lie in 0..=1"
            );
            Action::Cursor(position)
        }
        "mouse" => {
            let (x, y) = value.split_once(',').context("mouse needs X,Y")?;
            let counts: [f64; 2] = [x.parse()?, y.parse()?];
            ensure!(
                counts.iter().all(|v| v.is_finite()),
                "mouse counts are finite"
            );
            Action::Mouse(counts)
        }
        other => bail!("unknown event kind {other:?}"),
    };
    Ok((frame, action))
}

impl Script {
    pub fn parse(texts: &[String]) -> Result<Self> {
        ensure!(texts.len() <= MAXIMUM_EVENTS, "too many authored events");
        let mut events = texts
            .iter()
            .map(|text| event(text).with_context(|| format!("--dev-gameplay-input {text:?}")))
            .collect::<Result<Vec<_>>>()?;
        events.sort_by_key(|&(frame, _)| frame);
        Ok(Self { events, next: 0 })
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Applies every event due at `frame` to the mapper once.
    pub fn apply(&mut self, frame: u32, window: [u32; 2], mapper: &mut KeyboardMouse) {
        while let Some(&(due, action)) = self.events.get(self.next) {
            if due > frame {
                return;
            }
            mapper.focus(true);
            match action {
                Action::Press(Input::Key(key), pressed) => mapper.key(key, pressed),
                Action::Press(Input::Mouse(button), pressed) => {
                    mapper.mouse_button(button, pressed);
                }
                Action::Mouse(counts) => mapper.mouse_moved(counts),
                Action::Cursor([x, y]) => {
                    // The last column and row stay inside the window.
                    let position = [
                        x * f64::from(window[0].saturating_sub(1)),
                        y * f64::from(window[1].saturating_sub(1)),
                    ];
                    mapper.cursor_moved(position, window);
                }
            }
            self.next += 1;
        }
    }
}

#[cfg(test)]
#[path = "tests/script.rs"]
mod tests;
