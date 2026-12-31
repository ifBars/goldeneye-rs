//! First visible game checkpoint: a reconstructed main-menu layout using local assets.
use crate::menu::view::sprite;
use anyhow::{Context, Result, ensure};
use ge_assets::{frontend_font::FrontendFont, resource::GameAssets, tpl::RgbaImage};
use ge_core::frontend_sequence::Stage;
use ge_render::frontend::{Layer, Quad};
use std::sync::Arc;
use std::{collections::BTreeMap, path::PathBuf};

pub const WHITE: [f32; 4] = [0.97, 0.91, 0.82, 1.];
pub const BLUE: [f32; 4] = [0.39, 0.65, 0.78, 1.];

#[derive(clap::Args, Default)]
pub struct PlayOptions {
    /// User-owned SJBE52 revision-zero image. Auto-detected beside the executable or in the current directory when omitted.
    pub disc: Option<PathBuf>,
    /// Developer shortcut: open the menu directly instead of playing startup screens.
    #[arg(long)]
    pub skip_startup: bool,
    /// Disable native audio output explicitly.
    #[arg(long)]
    pub mute: bool,
    /// Begin at a named stage for an explicit bounded media check.
    #[arg(long, value_enum, requires = "frames", conflicts_with = "skip_startup")]
    pub start_at: Option<StartupStage>,
    /// Bounded developer probe: confirm the title when its source intro finishes.
    #[arg(long, requires_all = ["frames", "start_at"])]
    pub smoke_confirm_title: bool,
    /// Bounded developer inputs through the normal menu handler, six presented frames apart.
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        requires = "frames",
        conflicts_with = "smoke_confirm_title"
    )]
    pub menu_inputs: Vec<crate::menu::session::ProbeInput>,
    /// Windows preferences file; independent of Wii saves. Defaults under LOCALAPPDATA.
    #[arg(long)]
    pub settings_file: Option<PathBuf>,
    /// Original title projection setting; independent of the host capture canvas.
    #[arg(long, value_enum, default_value = "wide")]
    pub title_aspect: TitleAspect,
    /// Developer-only bounded render probe: authored eye, target and FOV. This is not a gameplay camera.
    #[arg(
        long,
        num_args = 7,
        value_names = ["EYE_X", "EYE_Y", "EYE_Z", "TARGET_X", "TARGET_Y", "TARGET_Z", "FOV"],
        allow_hyphen_values = true,
        requires_all = ["frames", "mute"]
    )]
    pub dev_gameplay_camera: Vec<f32>,
    /// Developer-only bounded render probe from the retained StartPoint position and yaw. This is not a gameplay camera.
    #[arg(
        long,
        requires_all = ["frames", "mute"],
        conflicts_with = "dev_gameplay_camera"
    )]
    pub dev_gameplay_startpoint_camera: bool,
    /// Developer-only bounded movement probe. Injects one authored Nunchuk stick pair.
    #[arg(
        long,
        num_args = 2,
        value_names = ["STICK_X", "STICK_Y"],
        allow_hyphen_values = true,
        requires_all = ["frames", "mute", "hidden"]
    )]
    pub dev_movement_stick: Vec<f32>,
    /// Developer-only authored keyboard and mouse events for the ordinary
    /// input path, counted from the first gameplay view:
    /// FRAME:down:KEY, FRAME:up:KEY, FRAME:cursor:X,Y (window fractions) or
    /// FRAME:mouse:X,Y (raw counts, y down, as from a held mouse).
    #[arg(
        long,
        value_name = "EVENT",
        requires_all = ["frames", "mute", "hidden"]
    )]
    pub dev_gameplay_input: Vec<String>,
    /// Developer-only split-screen match that plays itself: the first player
    /// shoots the second, who follows it to every spawn.
    #[arg(long, requires_all = ["frames", "mute", "hidden"])]
    pub dev_versus_duel: bool,
    /// Makes the first player of `--dev-versus-duel` a gamepad that aims down
    /// the sights and sidesteps, with aim assist `on` or `off`.
    #[arg(long, value_name = "ASSIST", requires = "dev_versus_duel", conflicts_with = "dev_duel_collect", value_parser = ["on", "off"])]
    pub dev_duel_pad: Option<String>,
    /// Sends the first player of `--dev-versus-duel` to every gun the second
    /// one drops. Both carry one gun, and the second one's changes each time,
    /// so drops give ammunition and ask for swaps in turn.
    #[arg(long, requires = "dev_versus_duel")]
    pub dev_duel_collect: bool,
    /// Developer-only: one-player games open this campaign level at an
    /// entrance (1 unless named): LEVEL or LEVEL:ENTRANCE, such as
    /// 0181013f:1 for Dam.
    #[arg(long, value_name = "LEVEL", value_parser = campaign_entrance)]
    pub dev_level: Option<crate::game::Entrance>,
    /// Developer-only Tutorial placement, counted in completed mission frames:
    /// FRAME:ROW stands the first player before the trigger of that map row,
    /// looking along it.
    #[arg(long, value_name = "VISIT", requires_all = ["frames", "mute", "hidden"])]
    pub dev_visit: Vec<String>,
    /// Developer-only: the first player aims at the Tutorial's range targets in
    /// turn while they are up, and shoots.
    #[arg(long, requires_all = ["frames", "mute", "hidden"])]
    pub dev_aim_targets: bool,
    /// Developer-only HUD events, counted in completed mission frames:
    /// FRAME:hint:ROW (sorted hint table row) or FRAME:notice:TOKEN (hex text
    /// token). They bypass the mission's own triggers.
    #[arg(long, value_name = "EVENT", requires_all = ["frames", "mute"])]
    pub dev_hud: Vec<String>,
    /// Aim option value the pointer turn uses. The host default, 0, pitches
    /// with the pointer. The fresh profile stores 1 (`8022c160`, profile
    /// +0x15c), which levels the pitch unless aiming.
    #[arg(long, value_name = "MODE", default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=1))]
    pub aim_mode: u8,
    /// How the mouse and sticks aim. `original` treats the cursor as the Wii
    /// pointer; `centred` captures it for ordinary mouse-look. F6 switches in
    /// a mission. Overrides the players' saved choices.
    #[arg(long, value_enum)]
    pub aim_style: Option<crate::gameplay_input::aim::AimStyle>,
    /// Mouse speed for the centred style; 1 by default.
    #[arg(long, value_name = "SCALE", value_parser = mouse_sensitivity)]
    pub mouse_sensitivity: Option<f64>,
    /// Multiplayer level resource the split screen plays on, in place of the menu's choice.
    #[arg(long, value_name = "HASH", value_parser = crate::parse_hash)]
    pub versus_level: Option<u32>,
    /// Start missions with a gun, the P99 unless another is named, or with the
    /// default multiplayer loadout's two. Their numbers come from the disc,
    /// except the reload time. Left mouse or the right trigger fires; R or the
    /// left face button reloads; 1 or the top face button switches. A split
    /// screen uses the loadout unless told otherwise.
    #[arg(
        long,
        value_enum,
        value_name = "GUNS",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "p99"
    )]
    pub stand_in_weapon: Option<crate::game::original_gun::StartingGuns>,
    /// Let phones on the home network join as touch controllers. The game then
    /// accepts connections on this computer's local address; the main menu
    /// shows how to join.
    #[arg(long)]
    pub phones: bool,
    /// The local address phones connect to, if the detected one is wrong.
    #[arg(long, value_name = "ADDRESS", requires = "phones")]
    pub phone_address: Option<std::net::Ipv4Addr>,
    #[command(flatten)]
    pub profiles: crate::profiles::ProfileOptions,
    #[command(flatten)]
    pub window: crate::viewer::Options,
}

fn campaign_entrance(text: &str) -> Result<crate::game::Entrance, String> {
    let (level, entrance) = text.split_once(':').unwrap_or((text, "1"));
    let level = crate::parse_hash(level)?
        .try_into()
        .map_err(|error: anyhow::Error| error.to_string())?;
    let start_point = entrance.parse().map_err(|_| "expected LEVEL:ENTRANCE")?;
    Ok(crate::game::Entrance { level, start_point })
}

fn mouse_sensitivity(text: &str) -> Result<f64, String> {
    text.parse()
        .ok()
        .filter(|scale| (0.01..=100.).contains(scale))
        .ok_or_else(|| "expected a number from 0.01 to 100".to_owned())
}

#[derive(Clone, Copy, Default, clap::ValueEnum)]
pub enum TitleAspect {
    #[default]
    Wide,
    Standard,
}
impl From<TitleAspect> for ge_core::frontend_projection::Aspect {
    fn from(value: TitleAspect) -> Self {
        match value {
            TitleAspect::Wide => Self::Wide,
            TitleAspect::Standard => Self::Standard,
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum StartupStage {
    Strap,
    StrapFade,
    Zapper,
    ZapperFade,
    Activision,
    Eurocom,
    Mgm,
    Legal,
    Title,
    MainMenu,
}

pub struct Assets {
    pub images: BTreeMap<u32, RgbaImage>,
    pub font: FrontendFont,
    pub font_texture: u32,
    pub title: Arc<crate::frontend_title::Program>,
    pub credits: crate::menu::credits::Credits,
    pub credits_font: FrontendFont,
    pub credits_texture: u32,
    /// What the match display draws with.
    pub match_kit: crate::hud::MatchKit,
}
impl Assets {
    pub fn load(assets: &mut GameAssets) -> Result<Self> {
        let menu = assets.load_edb("fe_main.edb")?;
        let fonts = assets.load_edb("o_bondfont.edb")?;
        let boot = assets.load_edb("fe_boot.edb")?;
        let title = crate::frontend_title::Program::load(&menu)?;
        let font = fonts
            .frontend_font(0x0700002f)?
            .context("main menu font missing")?;
        let font_texture = fonts
            .textures
            .get(font.body.texture_selector_raw as usize)
            .context("font texture selector outside directory")?
            .hash;
        let credits = crate::menu::credits::Credits::load(assets)?;
        let credits_font = fonts
            .frontend_font(0x0700002e)?
            .context("credits font missing")?;
        let credits_texture = fonts
            .textures
            .get(credits_font.body.texture_selector_raw as usize)
            .context("credits font texture selector outside directory")?
            .hash;
        let mut images = BTreeMap::new();
        for hash in [
            0x86000020, 0x86000025, 0x86000029, 0x8600002b, 0x8600002d, 0x8600002e,
        ] {
            images.insert(hash, menu.decode_texture(hash, 0, 0)?);
        }
        for hash in title.textures() {
            images.insert(hash, menu.decode_texture(hash, 0, 0)?);
        }
        for index in [7, 15, 16, 17, 18, 19, 20] {
            images.insert(
                0x1000 + index,
                boot.decode_texture(0x86000000 + index, 0, 0)?,
            );
        }
        images.insert(font_texture, fonts.decode_texture(font_texture, 0, 0)?);
        images.insert(
            credits_texture,
            fonts.decode_texture(credits_texture, 0, 0)?,
        );
        // The in-mission HUD draws with these on the same device.
        let match_kit = crate::hud::MatchKit::load(assets, &fonts, &mut images);
        images.insert(
            0,
            RgbaImage {
                width: 1,
                height: 1,
                pixels: vec![255; 4],
            },
        );
        // One persistent movie target; asynchronous decoding supplies its frames.
        images.insert(
            1,
            RgbaImage {
                width: 640,
                height: 448,
                pixels: vec![0; 640 * 448 * 4],
            },
        );
        Ok(Self {
            images,
            font,
            font_texture,
            title,
            credits,
            credits_font,
            credits_texture,
            match_kit,
        })
    }
    pub(crate) fn text(
        &self,
        out: &mut Vec<Layer>,
        text: &str,
        mut x: f32,
        y: f32,
        height: f32,
        color: [f32; 4],
    ) {
        for code in text.encode_utf16() {
            if let Some(g) = self.font.body.glyph(code) {
                let scale = height / f32::from(g.height.max(1));
                let width = f32::from(g.width) * scale;
                out.push(
                    Quad {
                        texture: self.font_texture,
                        rect: [x, y, width, height],
                        uv: [g.uv_min[0], g.uv_min[1], g.uv_max[0], g.uv_max[1]],
                        color,
                    }
                    .into(),
                );
                x += width;
            }
        }
    }
    pub fn layers(
        &self,
        stage: Stage,
        elapsed: f64,
        title: &mut crate::frontend_title::Scene,
        menu: &crate::menu::session::Session,
    ) -> Result<Vec<Layer>> {
        let mut q = Vec::new();
        match stage {
            Stage::Strap | Stage::Zapper => {
                let left = if stage == Stage::Zapper {
                    19
                } else if elapsed * 30. < 170. || (325. ..480.).contains(&(elapsed * 30.)) {
                    15
                } else {
                    17
                };
                // Two checked source tiles form the warning image; layout refinement
                // remains separate from the confirmed boot state/timing contract.
                sprite(&mut q, 0x1000 + left, [-83.5, -29.3, 403.4, 538.6], [1.; 4]);
                q.push(
                    Quad {
                        texture: 0x1000 + left + 1,
                        rect: [319.9, -29.3, 403.4, 538.6],
                        uv: [0., 0., 1., 1.],
                        color: [1.; 4],
                    }
                    .into(),
                );
                return Ok(q);
            }
            Stage::Activision | Stage::Eurocom | Stage::Mgm => {
                sprite(&mut q, 1, [0., 0., 640., 480.], [1.; 4]);
                return Ok(q);
            }
            Stage::Legal => {
                sprite(&mut q, 0x1007, [0., 0., 640., 480.], [1.; 4]);
                return Ok(q);
            }
            Stage::Title => {
                sprite(&mut q, 1, [0., 0., 640., 480.], [1.; 4]);
                q.extend(title.layers(elapsed)?);
                self.text(
                    &mut q,
                    "PRESS ANY BUTTON",
                    175.,
                    349.,
                    19.,
                    [WHITE[0], WHITE[1], WHITE[2], title.evidence.prompt_alpha],
                );
                return Ok(q);
            }
            Stage::MainMenu => {}
        }
        q.extend(crate::menu::view::layers(
            self,
            &menu.state,
            &menu.profiles,
            menu.elapsed(),
        ));
        Ok(q)
    }
}
pub fn disc_path(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    let mut roots = vec![std::env::current_dir()?];
    if let Some(parent) = std::env::current_exe()?.parent() {
        roots.push(parent.to_path_buf());
    }
    roots.sort();
    roots.dedup();
    let mut candidates = Vec::new();
    for root in roots {
        for entry in std::fs::read_dir(root)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("rvz") || e.eq_ignore_ascii_case("iso"))
            {
                candidates.push(path);
            }
        }
    }
    candidates.sort();
    candidates.dedup();
    ensure!(
        candidates.len() == 1,
        "Place one user-owned SJBE52 revision-zero RVZ/ISO beside the executable, or launch: goldeneye.exe play <disc path>"
    );
    Ok(candidates.remove(0))
}
pub fn run(options: PlayOptions) -> Result<()> {
    options.window.validate()?;
    ensure!(
        !options.smoke_confirm_title || matches!(options.start_at, Some(StartupStage::Title)),
        "--smoke-confirm-title requires --start-at title"
    );
    ensure!(
        options.menu_inputs.is_empty()
            || options.skip_startup
            || matches!(options.start_at, Some(StartupStage::MainMenu)),
        "--menu-inputs requires --skip-startup or --start-at main-menu"
    );
    ensure!(
        options.menu_inputs.len() <= 256
            && (options.menu_inputs.is_empty()
                || options
                    .window
                    .frames
                    .is_some_and(|n| u64::from(n) > options.menu_inputs.len() as u64 * 6)),
        "--frames must exceed six times the menu input count (maximum 256 inputs)"
    );
    ensure!(
        options.dev_movement_stick.is_empty()
            || (options.dev_movement_stick.len() == 2
                && options
                    .dev_movement_stick
                    .iter()
                    .all(|value| value.is_finite())
                && options.dev_movement_stick[0].hypot(options.dev_movement_stick[1]) <= 1.0),
        "--dev-movement-stick needs two finite values inside the unit circle"
    );
    let movement_probe = (!options.dev_movement_stick.is_empty())
        .then(|| [options.dev_movement_stick[0], options.dev_movement_stick[1]]);
    let hud_probe = crate::game::live_hud::probe::Script::parse(&options.dev_hud)?;
    let visits = crate::game::tour::Visits::parse(&options.dev_visit)?;
    let developer_camera =
        crate::game::presentation::CameraSnapshot::developer_probe(&options.dev_gameplay_camera)?;
    let interactive = !options.window.hidden && options.window.frames.is_none();
    let saved_setup = crate::menu::match_setup::SavedSetup::open(crate::menu::match_setup::path(
        options.settings_file.as_deref(),
        interactive,
    ));
    let mut session = crate::menu::session::Session::open(
        options.settings_file,
        saved_setup,
        options.menu_inputs,
        crate::profiles::Profiles::open(options.profiles, interactive),
    )?;
    let path = disc_path(options.disc)?;
    let mut source = GameAssets::open(&path, "Filelist.bin")?;
    ensure!(
        source.disc.identity.game_id == "SJBE52" && source.disc.identity.revision == 0,
        "The main-menu checkpoint currently supports SJBE52 revision zero only"
    );
    let assets = Assets::load(&mut source)?;
    let catalog = super::frontend_media::Catalog::load(&mut source)?;
    let profile = match crate::game::profile::FreshCampaignProfile::load(&mut source) {
        Ok(profile) => Some(profile),
        Err(error) => {
            eprintln!("fresh campaign profile unavailable: {error:#}");
            None
        }
    };
    let weapon = options
        .stand_in_weapon
        .map(|guns| guns.load(&mut source))
        .transpose()?;
    let versus_guns = match crate::game::original_gun::StartingGuns::Loadout.load(&mut source) {
        Ok(guns) => guns,
        Err(error) => {
            eprintln!("the split screen uses a made-up pistol: {error:#}");
            crate::game::original_gun::stand_in()?
        }
    };
    let loadouts = crate::game::original_gun::choices(&mut source).unwrap_or_else(|error| {
        eprintln!("loadouts are unavailable: {error:#}");
        Vec::new()
    });
    drop(source);
    let mut playback = super::frontend_playback::Playback::new(
        path.clone(),
        catalog,
        options.skip_startup,
        options.mute,
        options.start_at,
    )?;
    playback.set_settings(*session.state.settings())?;
    playback.expect_guns(
        weapon
            .iter()
            .chain([&versus_guns])
            .flat_map(|guns| guns.guns())
            .map(|gun| gun.id().inventory_key),
    );
    let mut game = crate::game::Controller::new(path, profile).with_hud_probe(hud_probe);
    game.arm(weapon);
    game.arm_versus(versus_guns);
    session.state.set_loadouts(
        loadouts
            .iter()
            .map(|loadout| ge_core::versus::Listed {
                key: loadout.key,
                name: loadout.name.clone(),
            })
            .collect(),
    );
    game.set_loadouts(
        loadouts
            .into_iter()
            .map(|loadout| (loadout.key, loadout.guns)),
    );
    game.set_duel_probe(
        options
            .dev_versus_duel
            .then_some(match options.dev_duel_pad.as_deref() {
                Some(assist) => crate::game::duel::DuelProbe::Pad {
                    assist: assist == "on",
                },
                None => crate::game::duel::DuelProbe::Pointer,
            }),
    );
    game.set_duel_collect(options.dev_duel_collect);
    game.set_tour(visits, options.dev_aim_targets);
    game.set_entrance(options.dev_level);
    if let Some(level) = options.versus_level {
        game.set_versus_level(level);
    }
    let result = super::frontend_window::run(
        &assets,
        &options.window,
        playback,
        options.smoke_confirm_title,
        options.title_aspect.into(),
        super::frontend_window::GameSession {
            developer_camera,
            developer_startpoint_camera: options.dev_gameplay_startpoint_camera,
            movement_probe,
            aim_mode: options.aim_mode,
            aim_style: options.aim_style,
            mouse_sensitivity: options.mouse_sensitivity,
            phones: options.phones.then_some(options.phone_address),
            gameplay_input: crate::gameplay_input::script::Script::parse(
                &options.dev_gameplay_input,
            )?,
            menu: session,
            game,
        },
    )?;
    if let (Some(path), Some(image)) = (&options.window.capture, &result.image) {
        super::write_new(path, &super::encode_png(image)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&result.evidence)?);
    Ok(())
}
