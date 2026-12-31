//! Menu input application, bounded developer probes and debounced preferences.
use super::{match_setup::SavedSetup, preferences::Preferences};
use crate::{
    frontend_playback::Playback,
    profiles::{Closed, Profiles},
};
use anyhow::Result;
use ge_core::frontend::{Command, Effect, Input, Screen, Settings, State};
use serde::Serialize;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeInput {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    Reset,
}
impl From<ProbeInput> for Input {
    fn from(value: ProbeInput) -> Self {
        match value {
            ProbeInput::Up => Self::Up,
            ProbeInput::Down => Self::Down,
            ProbeInput::Left => Self::Left,
            ProbeInput::Right => Self::Right,
            ProbeInput::Confirm => Self::Confirm,
            ProbeInput::Back => Self::Back,
            ProbeInput::Reset => Self::Reset,
        }
    }
}
#[derive(Serialize)]
pub struct ProbeStep {
    frame: u32,
    input: ProbeInput,
    effect: Effect,
    screen: Screen,
    selected: usize,
    settings: Settings,
}
#[derive(Serialize)]
pub struct Evidence {
    pub writes: u64,
    pub dirty: bool,
    pub probe: Vec<ProbeStep>,
    pub scope: &'static str,
}
pub struct Session {
    pub state: State,
    pub profiles: Profiles,
    /// A split screen waiting for the second player's answers.
    waiting: Option<Command>,
    ready: Option<Command>,
    preferences: Preferences,
    saved_setup: SavedSetup,
    changed_at: Option<Instant>,
    writes: u64,
    inputs: Vec<ProbeInput>,
    probe: Vec<ProbeStep>,
    screen_started: Instant,
}
impl Session {
    pub fn open(
        path: Option<PathBuf>,
        saved_setup: SavedSetup,
        inputs: Vec<ProbeInput>,
        profiles: Profiles,
    ) -> Result<Self> {
        let (preferences, settings) = Preferences::open(path)?;
        let mut state = State::with_settings(false, settings);
        state.set_match_setup(saved_setup.setup());
        Ok(Self {
            state,
            profiles,
            waiting: None,
            ready: None,
            preferences,
            saved_setup,
            changed_at: None,
            writes: 0,
            inputs,
            probe: Vec::new(),
            screen_started: Instant::now(),
        })
    }
    pub fn elapsed(&self) -> f64 {
        self.screen_started.elapsed().as_secs_f64()
    }
    /// Drains one accepted request. The first split screen asks who the second
    /// player is before it starts.
    pub fn take_command(&mut self) -> Option<Command> {
        if let Some(command) = self.ready.take() {
            return Some(command);
        }
        let command = self.state.take_command()?;
        if matches!(command, Command::SplitScreen(..)) && self.profiles.ask(1) {
            self.waiting = Some(command);
            return None;
        }
        Some(command)
    }
    pub fn input(&mut self, input: Input, playback: &mut Playback) -> Result<Effect> {
        let before = *self.state.settings();
        let effect = self.step(input);
        if before != *self.state.settings() {
            self.changed_at = Some(Instant::now());
            playback.set_settings(*self.state.settings())?;
        }
        playback.menu_effect(effect)?;
        Ok(effect)
    }
    fn step(&mut self, input: Input) -> Effect {
        if self.profiles.page().is_some() {
            return self.profile_input(input);
        }
        let screen = self.state.screen();
        let setup = *self.state.match_setup();
        let effect = self.state.input(input);
        if setup != *self.state.match_setup() {
            self.changed_at = Some(Instant::now());
        }
        if self.state.screen() != screen {
            self.screen_started = Instant::now();
            if self.state.screen() == Screen::SelectProfile {
                self.profiles.open_list();
            }
        }
        effect
    }
    fn profile_input(&mut self, input: Input) -> Effect {
        let (effect, closed) = self.profiles.input(input);
        match closed {
            None => {}
            Some(Closed::Answered) => self.ready = self.waiting.take(),
            Some(Closed::Backed) => {
                let cancelled = self.waiting.take().is_some();
                if cancelled || self.state.screen() == Screen::SelectProfile {
                    self.state.input(Input::Back);
                }
            }
        }
        effect
    }
    pub fn select(&mut self, index: usize, playback: &mut Playback) -> Result<bool> {
        let previous = self.selected_index();
        let selected = match self.profiles.page_mut() {
            Some(page) => page.select_index(index),
            None => self.state.select_index(index),
        };
        if !selected {
            return Ok(false);
        }
        if previous != self.selected_index() {
            playback.menu_effect(Effect::Navigate)?;
        }
        Ok(true)
    }
    fn selected_index(&self) -> usize {
        match self.profiles.page() {
            Some(page) => page.cursor(),
            None => self.state.selected_index(),
        }
    }
    pub fn tick(&mut self, frames: u32) -> Result<Option<ProbeInput>> {
        if self
            .changed_at
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(350))
        {
            self.flush()?;
        }
        Ok(
            (self.probe.len() < self.inputs.len() && frames >= (self.probe.len() as u32 + 1) * 6)
                .then(|| self.inputs[self.probe.len()]),
        )
    }
    pub fn record_probe(&mut self, frame: u32, input: ProbeInput, effect: Effect) {
        self.probe.push(ProbeStep {
            frame,
            input,
            effect,
            screen: self.state.screen(),
            selected: self.state.selected_index(),
            settings: *self.state.settings(),
        });
    }
    pub fn flush(&mut self) -> Result<()> {
        if self.changed_at.is_some() {
            self.writes += u64::from(self.preferences.save(*self.state.settings())?);
            self.saved_setup.save(*self.state.match_setup());
            self.changed_at = None;
        } else if self.saved_setup.failed() {
            // Reached on the way out, or it would be written again above.
            self.saved_setup.save(*self.state.match_setup());
        }
        Ok(())
    }
    pub fn evidence(self) -> Evidence {
        Evidence {
            writes: self.writes,
            dirty: self.changed_at.is_some(),
            probe: self.probe,
            scope: "Source-backed menu rows and slider values with host input and versioned Windows preferences. Developer inputs use the same handler; no OS input automation or original runtime comparison. Host profile pages stand in for the original ones; Wii saves and unavailable leaves remain unimplemented.",
        }
    }
}

#[cfg(test)]
#[path = "tests/session.rs"]
mod tests;
