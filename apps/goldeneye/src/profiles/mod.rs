//! Saved player profiles and the first-time questions.
//!
//! A native extension: the original's profile pages and Wii save are not
//! reconstructed (see `docs/profiles.md`). Hidden and bounded runs neither
//! read saved profiles nor ask anything unless they are told to.
pub mod menu;
pub mod store;

use crate::gameplay_input::{
    aim::{AimStyle, StickSettings},
    bindings::{self, Bindings},
};
use anyhow::Result;
use ge_core::{
    frontend::{Effect, Input},
    profile::Name,
};
use menu::{Command, Menu, Outcome};
use std::path::PathBuf;
use store::{Profile, Settings, Slots, Store};

#[derive(clap::Args, Default)]
pub struct ProfileOptions {
    /// Folder for saved profiles. Defaults to the game's folder under
    /// LOCALAPPDATA; hidden and bounded runs save nothing unless this is set.
    #[arg(long, value_name = "FOLDER")]
    pub profiles_dir: Option<PathBuf>,
    /// Ask the first-time questions again, even in a hidden or bounded run.
    #[arg(long)]
    pub first_time_questions: bool,
}

/// Why the pages closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Answered,
    Backed,
}

/// What Select Profile shows after a change.
enum Next {
    /// The list, or one profile's page.
    Open(Option<usize>),
    /// The page that is already open.
    Stay,
}

pub struct Profiles {
    /// `None` keeps everything in memory only.
    store: Option<Store>,
    profiles: Vec<Profile>,
    slots: Slots,
    /// `gameplay-input.json`, for guests and profiles without their own.
    shared: Bindings,
    page: Option<Menu>,
    /// The player being asked the first-time questions.
    asking: Option<usize>,
}

impl Profiles {
    /// `interactive` is false for hidden and bounded runs.
    pub fn open(options: ProfileOptions, interactive: bool) -> Self {
        let root = match options.profiles_dir {
            Some(root) => Some(root),
            None if interactive => store::default_root()
                .inspect_err(|error| eprintln!("profiles will not be saved: {error:#}"))
                .ok(),
            None => None,
        };
        // A damaged file is reported and left unchanged.
        let shared = root.as_ref().map(|root| {
            bindings::load(&root.join("gameplay-input.json")).unwrap_or_else(|error| {
                eprintln!("using the default controls: {error:#}");
                Bindings::default()
            })
        });
        let mut this = match root.map(Store::open) {
            Some(loaded) => {
                for problem in &loaded.problems {
                    eprintln!("profile file left unchanged: {problem}");
                }
                Self::new(Some(loaded.store), loaded.profiles, loaded.slots)
            }
            None => Self::new(None, Vec::new(), Slots::default()),
        };
        this.shared = shared.unwrap_or_default();
        // Answers for this run only are not worth a question.
        let ask = options.first_time_questions;
        for slot in &mut this.slots {
            slot.asked = !ask && (slot.asked || !interactive || this.store.is_none());
        }
        this.ask(0);
        this
    }

    fn new(store: Option<Store>, profiles: Vec<Profile>, slots: Slots) -> Self {
        Self {
            store,
            profiles,
            slots,
            shared: Bindings::default(),
            page: None,
            asking: None,
        }
    }

    /// Opens the questions if this player has not had them. Returns whether
    /// they opened.
    pub fn ask(&mut self, player: usize) -> bool {
        if self.slots[player].asked {
            return false;
        }
        self.asking = Some(player);
        self.page = Some(Menu::ask(self.profiles.clone(), self.players(), player));
        true
    }

    pub fn open_list(&mut self) {
        self.asking = None;
        self.page = Some(self.list(None));
    }

    fn list(&self, open: Option<usize>) -> Menu {
        Menu::list(self.profiles.clone(), self.players(), open).with_shared(self.shared.clone())
    }

    /// The open page, which takes all menu input.
    pub fn page(&self) -> Option<&Menu> {
        self.page.as_ref()
    }

    pub fn page_mut(&mut self) -> Option<&mut Menu> {
        self.page.as_mut()
    }

    /// `None` for a guest.
    pub fn name(&self, player: usize) -> Option<&Name> {
        self.player(player).map(|index| &self.profiles[index].name)
    }

    /// `None` when this player has not chosen.
    pub fn aim_style(&self, player: usize) -> Option<AimStyle> {
        match self.player(player) {
            Some(index) => self.profiles[index].settings.aim_style,
            None => self.slots[player].guest_aim,
        }
    }

    fn settings(&self, player: usize) -> Option<&Settings> {
        self.player(player)
            .map(|index| &self.profiles[index].settings)
    }

    /// 1 is the ordinary speed.
    pub fn mouse_speed(&self, player: usize) -> f64 {
        self.settings(player)
            .and_then(|settings| settings.mouse_speed)
            .unwrap_or(1.)
    }

    pub fn stick(&self, player: usize) -> StickSettings {
        self.settings(player)
            .and_then(|settings| settings.stick)
            .unwrap_or_default()
    }

    pub fn bindings(&self, player: usize) -> &Bindings {
        self.settings(player)
            .and_then(|settings| settings.bindings.as_ref())
            .unwrap_or(&self.shared)
    }

    /// Saves a style changed during play. A failed write is reported and the
    /// style still applies for this run.
    pub fn set_aim_style(&mut self, player: usize, aim: AimStyle) {
        let saved = match self.player(player) {
            Some(index) => {
                self.profiles[index].settings.aim_style = Some(aim);
                self.save_profile(&self.profiles[index])
            }
            None => {
                self.slots[player].guest_aim = Some(aim);
                self.save_slots()
            }
        };
        if let Err(error) = saved {
            eprintln!("aiming style not saved: {error:#}");
        }
    }

    /// Input for the open page. `Some` means the pages closed.
    pub fn input(&mut self, input: Input) -> (Effect, Option<Closed>) {
        let Some(page) = &mut self.page else {
            return (Effect::None, None);
        };
        match page.input(input) {
            Outcome::Effect(effect) => (effect, None),
            Outcome::Leave => {
                self.page = None;
                // Skipping the opening questions means playing as a guest. A
                // second player who backs out is asked again next time.
                if self.asking.take() == Some(0) {
                    self.slots[0].asked = true;
                    self.report_slots();
                }
                (Effect::Back, Some(Closed::Backed))
            }
            Outcome::Command(command) => match self.apply(command) {
                Ok(Next::Stay) => {
                    let profiles = self.profiles.clone();
                    if let Some(page) = &mut self.page {
                        page.refresh(profiles);
                    }
                    (Effect::Back, None)
                }
                Ok(Next::Open(open)) => {
                    if self.asking.take().is_some() {
                        self.page = None;
                        return (Effect::Accept, Some(Closed::Answered));
                    }
                    self.page = Some(self.list(open));
                    (Effect::Accept, None)
                }
                Err(error) => {
                    eprintln!("profile not changed: {error:#}");
                    if let Some(page) = &mut self.page {
                        page.set_notice(format!("Could not save: {error}"));
                    }
                    (Effect::None, None)
                }
            },
        }
    }

    fn apply(&mut self, command: Command) -> Result<Next> {
        let open = match command {
            Command::Create { name, aim, player } => {
                let settings = Settings {
                    aim_style: Some(aim),
                    ..Settings::default()
                };
                let profile = match &self.store {
                    Some(store) => store.create(self.profiles.len(), name, settings)?,
                    None => Profile {
                        id: format!("memory-{}", self.profiles.len()),
                        name,
                        settings,
                    },
                };
                let id = profile.id.clone();
                self.profiles.push(profile);
                store::sort(&mut self.profiles);
                if let Some(player) = player {
                    self.assign(player, Some(id.clone()));
                }
                self.index(&id)
            }
            Command::Assign {
                player,
                profile,
                aim,
            } => {
                let id = profile.map(|index| self.profiles[index].id.clone());
                self.assign(player, id);
                if let Some(aim) = aim {
                    self.set_aim_style(player, aim);
                }
                profile
            }
            Command::SaveSettings(index, settings) => {
                self.change(index, |profile| profile.settings = settings)?;
                return Ok(Next::Stay);
            }
            Command::Rename(index, name) => {
                let id = self.profiles[index].id.clone();
                self.change(index, |profile| profile.name = name)?;
                store::sort(&mut self.profiles);
                self.index(&id)
            }
            Command::Delete(index) => {
                if let Some(store) = &self.store {
                    store.delete(&self.profiles[index].id)?;
                }
                let id = self.profiles.remove(index).id;
                for slot in &mut self.slots {
                    slot.profile.take_if(|profile| *profile == id);
                }
                self.report_slots();
                None
            }
        };
        Ok(Next::Open(open))
    }

    /// A profile belongs to one player, so the other one gives it up.
    fn assign(&mut self, player: usize, id: Option<String>) {
        if id.is_some() {
            self.slots[1 - player]
                .profile
                .take_if(|other| Some(&*other) == id.as_ref());
        }
        self.slots[player].profile = id;
        self.slots[player].asked = true;
        self.report_slots();
    }

    /// Applies a change only once it is saved.
    fn change(&mut self, index: usize, change: impl FnOnce(&mut Profile)) -> Result<()> {
        let mut profile = self.profiles[index].clone();
        change(&mut profile);
        self.save_profile(&profile)?;
        self.profiles[index] = profile;
        Ok(())
    }

    fn save_profile(&self, profile: &Profile) -> Result<()> {
        self.store
            .as_ref()
            .map_or(Ok(()), |store| store.save(profile))
    }

    fn save_slots(&self) -> Result<()> {
        self.store
            .as_ref()
            .map_or(Ok(()), |store| store.save_slots(&self.slots))
    }

    /// The choice still applies for this run when it cannot be saved.
    fn report_slots(&self) {
        if let Err(error) = self.save_slots() {
            eprintln!("player choice not saved: {error:#}");
        }
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.profiles.iter().position(|profile| profile.id == id)
    }

    /// A missing or unreadable profile plays as a guest.
    fn player(&self, player: usize) -> Option<usize> {
        self.index(self.slots[player].profile.as_deref()?)
    }

    fn players(&self) -> [Option<usize>; 2] {
        [self.player(0), self.player(1)]
    }
}

#[cfg(test)]
pub(crate) mod tests;
