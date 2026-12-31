//! Native menu window. Window lifecycle stays separate from frontend assets and pure state.
use crate::character::{DrawnArms, DrawnEnemies, DrawnPlayers, Hands, Placement, Stance};
use crate::game::{
    enemies::Seen,
    split::{self, PlayerPose, PlayerView},
    status::Scene,
};
use crate::gameplay_input::{
    aim::AimStyle,
    bindings::Input as Binding,
    controls::{Device, PadCapture, Pressed},
    keyboard::HeldPointer,
    local_players::LocalPlayers,
    player::{MenuPress, Source},
};
use crate::menu::{
    session::Session,
    view::{Hit, hit},
};
use crate::profiles::menu::Menu;
use crate::{frontend::Assets, frontend_playback::Playback};
use anyhow::{Context, Result, bail, ensure};
use ge_assets::tpl::RgbaImage;
use ge_core::frontend::{Command, Effect, Input};
use ge_core::frontend_sequence::Stage;
use ge_core::versus::{EndingChoice, SplitLayout};
use ge_phone::Screen;
use ge_render::frontend::{Fit, Frontend, Layer, Quad};
use ge_render::{
    Clear, GpuScene, ViewTarget,
    figure::{Figure, Figures, Shape},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

use crate::viewer::Options;

#[derive(Serialize)]
pub struct Evidence {
    pub adapter: String,
    pub backend: String,
    pub surface_format: String,
    pub hidden: bool,
    pub frames_presented: u32,
    pub resize_count: u32,
    pub scene_uploads: u32,
    pub gameplay_scene_uploads: u32,
    pub gameplay_frames_presented: u32,
    pub developer_render_probe_frames: u32,
    pub acquisition_attempts: u32,
    pub acquisition_skips: BTreeMap<String, u32>,
    pub final_size: [u32; 2],
    pub menu: ge_core::frontend::State,
    pub menu_session: crate::menu::session::Evidence,
    pub game_session: crate::game::Evidence,
    pub game_session_shutdown_complete: bool,
    pub credits_lines: usize,
    pub menu_elapsed_seconds: f64,
    pub playback: super::frontend_playback::Evidence,
    pub title: super::frontend_title::Evidence,
    pub title_confirmation_accepted: bool,
    pub textures: usize,
    pub capture_rgba_sha256: Option<String>,
    pub capture_non_background_pixels: Option<usize>,
    pub scope: &'static str,
}
pub struct Viewed {
    pub evidence: Evidence,
    pub image: Option<RgbaImage>,
}

pub struct GameSession {
    pub developer_camera: Option<crate::game::presentation::CameraSnapshot>,
    pub developer_startpoint_camera: bool,
    pub movement_probe: Option<[f32; 2]>,
    pub aim_mode: u8,
    pub aim_style: Option<AimStyle>,
    /// Replaces the saved mouse speeds.
    pub mouse_sensitivity: Option<f64>,
    /// Present when phones may join, with an address to use instead of the
    /// detected one.
    pub phones: Option<Option<std::net::Ipv4Addr>>,
    pub gameplay_input: crate::gameplay_input::script::Script,
    pub menu: Session,
    pub game: crate::game::Controller,
}

pub fn run(
    assets: &Assets,
    options: &Options,
    playback: Playback,
    smoke_confirm_title: bool,
    title_aspect: ge_core::frontend_projection::Aspect,
    session: GameSession,
) -> Result<Viewed> {
    options.validate()?;
    let size = match options.capture_size.as_slice() {
        [width, height] => [*width, *height],
        _ => [960, 720],
    };
    ensure!(
        size.iter().all(|&n| (1..=4096).contains(&n)),
        "window size must be 1..4096 per axis"
    );
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        assets,
        menu: session.menu,
        game: session.game,
        playback,
        title: super::frontend_title::Scene::with_aspect(assets.title.clone(), title_aspect)?,
        smoke_confirm_title,
        title_confirmation_accepted: false,
        developer_camera: session.developer_camera,
        developer_startpoint_camera: session.developer_startpoint_camera,
        movement_probe: session.movement_probe,
        aim_override: [session.aim_style; 2],
        local_players: LocalPlayers::new(
            1,
            session.aim_mode,
            session.aim_style.unwrap_or_default(),
            session.mouse_sensitivity.unwrap_or(1.),
        ),
        mouse_speed_override: session.mouse_sensitivity,
        mouse_captured: false,
        mouse_hold_failed: false,
        gameplay_input: session.gameplay_input,
        keyboard_mouse: crate::gameplay_input::keyboard::KeyboardMouse::new(
            crate::gameplay_input::bindings::Bindings::default().keyboard,
        ),
        last_tick: Instant::now(),
        size,
        options,
        native: None,
        error: None,
        deadline: Instant::now()
            + Duration::from_secs(30).max(Duration::from_millis(
                u64::from(options.frames.unwrap_or(0)) * 50,
            )),
        scene_uploads: 0,
        last_cursor: None,
        active: true,
        retry_at: None,
        #[cfg(windows)]
        gamepads: start_gamepads(options),
        phones: session.phones.and_then(start_phones),
        pads: Default::default(),
        menu_pad: Default::default(),
        pad_capture: Default::default(),
        last_pump: Instant::now(),
    };
    let window_result = event_loop.run_app(&mut app);
    let result = (|| -> Result<Viewed> {
        window_result?;
        app.menu.flush()?;
        if let Some(error) = app.error.take() {
            return Err(error);
        }
        let state = app
            .native
            .take()
            .context("native window did not initialize")?;
        if let Some(frames) = options.frames {
            ensure!(
                state.frames >= frames,
                "window closed before bounded frame check finished"
            );
        }
        state.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(30)),
        })?;
        let capture_rgba_sha256 = state
            .capture
            .as_ref()
            .map(|i| format!("{:x}", Sha256::digest(&i.pixels)));
        let capture_non_background_pixels = state.capture.as_ref().map(|i| {
            i.pixels
                .chunks_exact(4)
                .filter(|p| *p != [0, 0, 0, 255])
                .count()
        });
        let menu = app.menu.state.clone();
        let menu_elapsed_seconds = app.menu.elapsed();
        let menu_session = app.menu.evidence();
        let game_session = app.game.evidence();
        Ok(Viewed {
            evidence: Evidence {
                adapter: state.adapter,
                backend: state.backend,
                surface_format: format!("{:?}", state.config.format),
                hidden: options.hidden,
                frames_presented: state.frames,
                resize_count: state.resize_count,
                scene_uploads: app.scene_uploads,
                gameplay_scene_uploads: state.gameplay_scene_uploads,
                gameplay_frames_presented: state.gameplay_frames_presented,
                developer_render_probe_frames: state.developer_render_probe_frames,
                acquisition_attempts: state.acquisition_attempts,
                acquisition_skips: state.acquisition_skips,
                final_size: [state.config.width, state.config.height],
                menu,
                menu_session,
                game_session,
                game_session_shutdown_complete: true,
                credits_lines: assets.credits.lines().len(),
                menu_elapsed_seconds,
                playback: app.playback.evidence()?,
                title: app.title.evidence,
                title_confirmation_accepted: app.title_confirmation_accepted,
                textures: assets.images.len(),
                capture_rgba_sha256,
                capture_non_background_pixels,
                scope: "Native startup media and animated frontend with local textures/fonts and PCM output. Host keyboard/mouse/probe inputs share one command boundary. Source difficulty selection can admit a host-local one-user session and retain mission resources in its CPU worker, with world/player/camera readiness separate. A detached retained-world payload can upload on the same device, but presentation remains camera-gated. Developer camera frames are render checks, not gameplay. Session music suspension is a host transition; accepted effect tails remain audible. Visible session evidence precedes unconditional post-window worker cleanup. Saves, controller configuration, cheat activation, gameplay and original reference synchronization remain incomplete.",
            },
            image: state.capture,
        })
    })();
    let shutdown = app.game.shutdown();
    match (result, shutdown) {
        (Ok(viewed), Ok(())) => Ok(viewed),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(cleanup)) => {
            Err(error.context(format!("session shutdown also failed: {cleanup:#}")))
        }
    }
}

struct Native {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    window: Arc<Window>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    gpu: Frontend,
    depth: wgpu::Texture,
    gameplay: Option<GameplayGpu>,
    adapter: String,
    backend: String,
    frames: u32,
    resize_count: u32,
    capture: Option<RgbaImage>,
    zero_size: bool,
    phone_views: crate::phone_view::PhoneViews,
    acquisition_attempts: u32,
    acquisition_skips: BTreeMap<String, u32>,
    gameplay_scene_uploads: u32,
    gameplay_frames_presented: u32,
    developer_render_probe_frames: u32,
}

struct GameplayGpu {
    scenes: Vec<GpuScene>,
    /// Drawn for a player without a character model.
    figures: Figures,
    characters: Option<DrawnPlayers>,
    arms: Option<DrawnArms>,
    enemies: DrawnEnemies,
    /// Boxes for the living enemies without a model.
    missing: Vec<Figure>,
    last_encode: Instant,
}

struct GameplayPresentation<'a> {
    snapshot: Option<&'a crate::game::Snapshot>,
    /// Drawn above everything else, menus included.
    overlay: Vec<Layer>,
    /// One entry per player on screen. The first one's camera decides whether
    /// the mission is drawn at all.
    views: Vec<PlayerView>,
    /// One name per player on screen.
    names: Vec<String>,
    enemies: &'a [Seen],
    /// The first player's hint text.
    hud: &'a [Layer],
    layout: SplitLayout,
}

/// Stand-in colors for the first and second player's figures.
const PLAYER_COLORS: [[f32; 3]; 2] = [[0.25, 0.5, 1.], [1., 0.45, 0.1]];

const ENEMY_COLOR: [f32; 3] = [0.7, 0.1, 0.1];
const BOARD_COLOR: [f32; 3] = [0.9, 0.9, 0.85];
const GUN_COLOR: [f32; 3] = [0.95, 0.85, 0.3];

impl GameplayGpu {
    /// Draws each player's view into its own part of the targets, which are
    /// `size` pixels.
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        [color, depth]: [&wgpu::TextureView; 2],
        size: [u32; 2],
        gameplay: &GameplayPresentation<'_>,
    ) -> Result<()> {
        let views = &gameplay.views;
        let rects = split::views(size, views.len(), gameplay.layout);
        // A stall must not skip through a clip.
        let seconds = self.last_encode.elapsed().as_secs_f32().min(0.1);
        self.last_encode = Instant::now();
        if let Some(characters) = &mut self.characters {
            for (player, view) in views.iter().enumerate() {
                let stance = if view.falling {
                    Stance::Falling
                } else if view.crouch > 0.5 {
                    Stance::Crouched
                } else {
                    Stance::Standing
                };
                let pose = view.pose.map(|pose| {
                    let PlayerPose { position, yaw } = pose;
                    (Placement { position, yaw }, stance)
                });
                characters.update(queue, player, pose, view.grip, seconds)?;
            }
        }
        self.enemies
            .update(device, queue, gameplay.enemies, seconds)?;
        let living = gameplay
            .enemies
            .iter()
            .filter(|enemy| enemy.dead_seconds.is_none());
        self.missing = living
            .filter(|enemy| !self.enemies.draws(enemy.id))
            .map(|enemy| Figure {
                shape: Shape::Player,
                feet: enemy.position,
                yaw: enemy.yaw,
                height: 1.,
                size: [1.; 2],
                color: ENEMY_COLOR,
            })
            .collect();
        let mut clear = Clear::ColorAndDepth;
        for (index, (view, rect)) in views.iter().zip(rects).enumerate() {
            // The second player can appear a frame after the first.
            let Some(camera) = view.camera else {
                continue;
            };
            let target = ViewTarget { index, rect };
            let parts = [color, depth];
            self.encode_view(queue, encoder, parts, target, camera, clear, views, seconds)?;
            clear = Clear::Nothing;
        }
        Ok(())
    }

    /// Draws what one player sees into one part of the targets.
    #[allow(
        clippy::too_many_arguments,
        reason = "one render pass needs all of its inputs"
    )]
    fn encode_view(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        [color, depth]: [&wgpu::TextureView; 2],
        target: ViewTarget,
        camera: crate::game::presentation::CameraSnapshot,
        mut clear: Clear,
        views: &[PlayerView],
        seconds: f32,
    ) -> Result<()> {
        let ViewTarget { index, rect } = target;
        let matrix = camera.view_projection(rect[2] as f32 / rect[3] as f32)?;
        for scene in &self.scenes {
            scene.update_view(queue, index, matrix)?;
            scene.encode_view(encoder, color, depth, clear, target);
            clear = Clear::Nothing;
        }
        self.enemies
            .encode(queue, encoder, [color, depth], matrix, target)?;
        let mut others = self.missing.clone();
        for (other, view) in views.iter().enumerate().filter(|&(i, _)| i != index) {
            if let Some(characters) = &self.characters {
                characters.encode(queue, encoder, [color, depth], other, matrix, target)?;
            } else if let Some(pose) = view.pose {
                others.push(Figure {
                    shape: Shape::Player,
                    feet: pose.position,
                    yaw: pose.yaw,
                    height: ge_core::combat::Body::player(pose.position, view.crouch).height
                        / ge_core::combat::STAND_IN_BODY.height,
                    size: [1.; 2],
                    color: PLAYER_COLORS[other],
                });
            }
        }
        others.extend(views[index].guns.iter().flatten().map(|&feet| Figure {
            shape: Shape::Gun,
            feet,
            yaw: 0.6,
            color: GUN_COLOR,
            height: 1.,
            size: [1.; 2],
        }));
        others.extend(views[index].boards.iter().flatten().map(|board| {
            let size: [f32; 3] = std::array::from_fn(|i| board.high[i] - board.low[i]);
            let middle = |axis: usize| (board.low[axis] + board.high[axis]) / 2.;
            Figure {
                shape: Shape::Board,
                feet: [middle(0), board.low[1], middle(2)],
                yaw: 0.,
                height: size[1],
                size: [size[0], size[2]],
                color: BOARD_COLOR,
            }
        }));
        let blocks = crate::game::live_grenades::blocks(&views[index].grenades);
        self.figures
            .update(queue, index, matrix, &others, &blocks)?;
        self.figures.encode(encoder, color, depth, target);
        // A living player with a weapon sees their own hands.
        let view = &views[index];
        let position = view.status.ammo.and(view.pose).map(|pose| pose.position);
        if let Some((arms, position)) = self.arms.as_mut().zip(position) {
            let hands = Hands {
                camera: &camera.view,
                matrix,
                position,
                grip: view.grip,
                seconds,
            };
            arms.encode(queue, encoder, [color, depth], hands, target)?;
        }
        Ok(())
    }
}

/// One player's reticle, shot marks and readouts for a view of `size` pixels.
fn status_layers(
    assets: &Assets,
    view: &PlayerView,
    names: &[String],
    size: [u32; 2],
    phone: bool,
) -> Result<Vec<Layer>> {
    let Some(camera) = &view.camera else {
        return Ok(Vec::new());
    };
    let aspect = size[0] as f32 / size[1] as f32;
    let aim = match view.aim {
        Some(aim) => aim.on_screen(camera, aspect)?,
        None => None,
    };
    let mut impacts = Vec::new();
    for point in view.impacts.points() {
        impacts.extend(camera.project(point, aspect)?);
    }
    let kit = &assets.match_kit;
    let look: [f32; 3] = std::array::from_fn(|i| camera.view.target[i] - camera.view.eye[i]);
    let scene = Scene {
        size,
        split: names.len() > 1 && !phone,
        phone,
        aim,
        impacts: &impacts,
        heading: look[0].atan2(look[2]),
        names,
        words: &kit.words,
    };
    Ok(crate::game::status::layers(
        &view.status,
        &scene,
        |out: &mut Vec<Layer>, face, line: &str, align, at, height, most, color| {
            kit.text(out, face, line, align, at, height, most, color);
        },
    ))
}

impl Native {
    async fn new(window: Arc<Window>, assets: &Assets, capture: bool) -> Result<Self> {
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .context("no surface-compatible native graphics adapter")?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("GoldenEye main menu"),
                ..Default::default()
            })
            .await?;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("native surface unsupported")?;
        let caps = surface.get_capabilities(&adapter);
        // Preserve the current inspection shader's linear UNORM output where supported.
        config.format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .unwrap_or(config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        if capture {
            ensure!(
                caps.usages.contains(wgpu::TextureUsages::COPY_SRC),
                "this surface cannot capture frames"
            );
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        let gpu = Frontend::upload(&device, &queue, &assets.images, config.format)?;
        let depth = ge_render::depth_texture(&device, config.width, config.height)?;
        surface.configure(&device, &config);
        if let Some(error) = validation.pop().await {
            bail!("native initialization validation: {error}");
        }
        Ok(Self {
            instance,
            surface,
            window,
            device,
            queue,
            config,
            gpu,
            depth,
            gameplay: None,
            adapter: info.name,
            backend: format!("{:?}", info.backend),
            frames: 0,
            resize_count: 0,
            capture: None,
            zero_size: false,
            phone_views: Default::default(),
            acquisition_attempts: 0,
            acquisition_skips: BTreeMap::new(),
            gameplay_scene_uploads: 0,
            gameplay_frames_presented: 0,
            developer_render_probe_frames: 0,
        })
    }
    fn upload_gameplay_world(&mut self, world: crate::game::presentation::World) -> Result<usize> {
        let mut scenes = Vec::with_capacity(world.scenes.len());
        for payload in world.scenes {
            let scene = GpuScene::upload(
                &self.device,
                &self.queue,
                &payload.scene,
                &payload.materials,
                self.config.format,
            )?;
            scenes.push(match payload.switches {
                Some(switches) => scene.switched(switches),
                None => scene,
            });
        }
        ensure!(!scenes.is_empty(), "gameplay render payload is empty");
        let count = scenes.len();
        let characters = (!world.characters.is_empty())
            .then(|| {
                DrawnPlayers::upload(
                    &self.device,
                    &self.queue,
                    world.characters,
                    self.config.format,
                )
            })
            .transpose()?;
        let arms = (!world.arms.is_empty())
            .then(|| DrawnArms::upload(&self.device, &self.queue, world.arms, self.config.format))
            .transpose()?;
        self.gameplay = Some(GameplayGpu {
            scenes,
            figures: Figures::new(&self.device, self.config.format),
            characters,
            arms,
            enemies: DrawnEnemies::new(world.enemies, self.config.format),
            missing: Vec::new(),
            last_encode: Instant::now(),
        });
        self.gameplay_scene_uploads += u32::try_from(count)?;
        Ok(count)
    }
    fn resize(&mut self, size: PhysicalSize<u32>) -> Result<()> {
        self.zero_size = size.width == 0 || size.height == 0;
        if self.zero_size {
            return Ok(());
        }
        if self.config.width == size.width && self.config.height == size.height {
            return Ok(());
        }
        let depth = ge_render::depth_texture(&self.device, size.width, size.height)?;
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.depth = depth;
        self.resize_count += 1;
        Ok(())
    }
    fn draw(
        &mut self,
        assets: &Assets,
        menu: &Session,
        playback: &mut Playback,
        capture: bool,
        title: &mut super::frontend_title::Scene,
        gameplay: GameplayPresentation<'_>,
    ) -> Result<bool> {
        if self.zero_size {
            return Ok(false);
        }
        self.acquisition_attempts += 1;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                drop(frame);
                self.surface.configure(&self.device, &self.config);
                return self.skip("suboptimal");
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.resize(self.window.inner_size())?;
                self.surface.configure(&self.device, &self.config);
                return self.skip("outdated");
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.surface = self.instance.create_surface(self.window.clone())?;
                self.surface.configure(&self.device, &self.config);
                return self.skip("lost");
            }
            wgpu::CurrentSurfaceTexture::Timeout => return self.skip("timeout"),
            wgpu::CurrentSurfaceTexture::Occluded => return self.skip("occluded"),
            wgpu::CurrentSurfaceTexture::Validation => {
                bail!("native surface acquisition validation failed")
            }
        };
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let color = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let size = [self.config.width, self.config.height];
        let camera = gameplay
            .views
            .first()
            .and_then(|view| view.camera)
            .filter(|_| gameplay.snapshot.is_some() && self.gameplay.is_some());
        let mut view_layers = Vec::new();
        let mut layers = if let Some(camera) = camera {
            match camera.source {
                crate::game::presentation::CameraSource::DeveloperProbe => {
                    crate::game::view::developer_render_probe_layers(assets)
                }
                crate::game::presentation::CameraSource::Live => {
                    let rects = split::views(size, gameplay.views.len(), gameplay.layout);
                    for (view, &rect) in gameplay.views.iter().zip(&rects) {
                        let layers = status_layers(
                            assets,
                            view,
                            &gameplay.names,
                            [rect[2], rect[3]],
                            false,
                        )?;
                        view_layers.push((rect, Fit::Fill, layers));
                    }
                    view_layers.push((rects[0], Fit::Letterbox, gameplay.hud.to_vec()));
                    Vec::new()
                }
            }
        } else if let Some(snapshot) = gameplay.snapshot {
            crate::game::view::layers(assets, snapshot)
        } else {
            assets.layers(playback.stage(), playback.elapsed(), title, menu)?
        };
        for cue in title.take_cues() {
            playback.play_intro_cue(&cue)?;
        }
        if let Some(camera) = camera {
            let depth = self.depth.create_view(&Default::default());
            self.gameplay
                .as_mut()
                .expect("checked gameplay payload")
                .encode(
                    &self.device,
                    &self.queue,
                    &mut encoder,
                    [&color, &depth],
                    size,
                    &gameplay,
                )?;
            for (rect, fit, layers) in &view_layers {
                if !layers.is_empty() {
                    self.gpu.encode_view_layers(
                        &self.device,
                        &mut encoder,
                        &color,
                        *rect,
                        *fit,
                        layers,
                    )?;
                }
            }
            if !layers.is_empty() {
                self.gpu.encode_layers_overlay(
                    &self.device,
                    &mut encoder,
                    &color,
                    [self.config.width, self.config.height],
                    &layers,
                )?;
            }
            self.gameplay_frames_presented += 1;
            if camera.source == crate::game::presentation::CameraSource::DeveloperProbe {
                self.developer_render_probe_frames += 1;
            }
        } else {
            crate::menu::view::brightness(&mut layers, menu.state.settings().brightness());
            let rgba = playback.sequence.overlay_rgba();
            if rgba[3] != 0 {
                layers.push(Layer::Quad(Quad {
                    texture: 0,
                    rect: [0., 0., 640., 480.],
                    uv: [0., 0., 1., 1.],
                    color: rgba.map(|byte| f32::from(byte) / 255.),
                }));
            }
            self.gpu.encode_layers(
                &self.device,
                &mut encoder,
                &color,
                [self.config.width, self.config.height],
                &layers,
            )?;
        }
        if !gameplay.overlay.is_empty() {
            self.gpu.encode_layers_overlay(
                &self.device,
                &mut encoder,
                &color,
                [self.config.width, self.config.height],
                &gameplay.overlay,
            )?;
        }
        self.queue.submit(Some(encoder.finish()));
        if capture {
            self.capture = Some(ge_render::readback(
                &self.device,
                &self.queue,
                &frame.texture,
            )?);
        }
        self.window.pre_present_notify();
        self.queue.present(frame);
        if let Some(error) = pollster::block_on(validation.pop()) {
            bail!("native frame validation: {error}");
        }
        self.frames += 1;
        Ok(true)
    }
    /// Sends each phone the view of the player it controls. Runs after the
    /// window's own submission, so it can reuse that player's camera slot.
    fn stream_views(
        &mut self,
        phones: &crate::phone_join::PhoneJoin,
        players: &[(u32, usize)],
        views: &[PlayerView],
        names: &[String],
        assets: &Assets,
        layout: SplitLayout,
    ) -> Result<()> {
        let Some(gameplay) = &mut self.gameplay else {
            return Ok(());
        };
        let (device, queue, gpu) = (&self.device, &self.queue, &self.gpu);
        self.phone_views.update(
            device,
            queue,
            self.config.format,
            phones,
            players,
            |encoder, [color, depth], size, index| {
                let Some(mut camera) = views[index].camera else {
                    return Ok(());
                };
                if views.len() > 1 {
                    camera = camera.for_whole(layout);
                }
                let rect = [0, 0, size[0], size[1]];
                let target = ViewTarget { index, rect };
                gameplay.encode_view(
                    queue,
                    encoder,
                    [color, depth],
                    target,
                    camera,
                    Clear::ColorAndDepth,
                    views,
                    // The window's own frame has already moved the arms on.
                    0.,
                )?;
                let whole = PlayerView {
                    camera: Some(camera),
                    ..views[index]
                };
                let layers = status_layers(assets, &whole, names, size, true)?;
                if !layers.is_empty() {
                    gpu.encode_view_layers(device, encoder, color, rect, Fit::Fill, &layers)?;
                }
                Ok(())
            },
        )
    }
    fn skip(&mut self, status: &str) -> Result<bool> {
        *self.acquisition_skips.entry(status.into()).or_default() += 1;
        Ok(false)
    }
}

struct App<'a> {
    assets: &'a Assets,
    menu: Session,
    game: crate::game::Controller,
    playback: Playback,
    title: super::frontend_title::Scene,
    smoke_confirm_title: bool,
    title_confirmation_accepted: bool,
    developer_camera: Option<crate::game::presentation::CameraSnapshot>,
    developer_startpoint_camera: bool,
    movement_probe: Option<[f32; 2]>,
    /// `--aim-style`, until the player changes style with a key.
    aim_override: [Option<AimStyle>; 2],
    mouse_speed_override: Option<f64>,
    /// Each local player's device and aiming style.
    local_players: LocalPlayers,
    /// The window holds and hides the cursor.
    mouse_captured: bool,
    /// Set when the system refused, so that it is not asked every frame.
    mouse_hold_failed: bool,
    gameplay_input: crate::gameplay_input::script::Script,
    keyboard_mouse: crate::gameplay_input::keyboard::KeyboardMouse,
    last_tick: Instant,
    size: [u32; 2],
    options: &'a Options,
    native: Option<Native>,
    error: Option<anyhow::Error>,
    deadline: Instant,
    scene_uploads: u32,
    last_cursor: Option<PhysicalPosition<f64>>,
    active: bool,
    retry_at: Option<Instant>,
    /// SDL gamepad backend; `None` when it is off or failed to start, which
    /// means no gamepad input.
    #[cfg(windows)]
    gamepads: Option<crate::gameplay_input::sdl::SdlInput>,
    /// Phones as controllers; `None` unless the player turned them on.
    phones: Option<crate::phone_join::PhoneJoin>,
    /// The latest pumped gamepad frame; empty without a backend.
    pads: crate::gameplay_input::devices::ChannelFrame,
    menu_pad: crate::gameplay_input::player::MenuPad,
    pad_capture: PadCapture,
    last_pump: Instant,
}

/// F6 changes the first player's aiming style and F7 the second's.
fn aim_style_key(key: PhysicalKey) -> Option<usize> {
    match key {
        PhysicalKey::Code(KeyCode::F6) => Some(0),
        PhysicalKey::Code(KeyCode::F7) => Some(1),
        _ => None,
    }
}

/// Only an explicit `--phones` gets here, also in a hidden check that uses a
/// local browser as the phone. A server that cannot start is reported, and the
/// game runs without phones.
fn start_phones(address: Option<std::net::Ipv4Addr>) -> Option<crate::phone_join::PhoneJoin> {
    crate::phone_join::PhoneJoin::start(address)
        .inspect_err(|error| eprintln!("phones cannot join: {error:#}"))
        .ok()
}

/// Bounded and hidden probes must not depend on host devices, so they never
/// start the gamepad backend. Each pad gets its player's bindings later.
#[cfg(windows)]
fn start_gamepads(options: &Options) -> Option<crate::gameplay_input::sdl::SdlInput> {
    use crate::gameplay_input::{bindings, sdl::SdlInput};
    if options.hidden || options.frames.is_some() {
        return None;
    }
    match SdlInput::new(bindings::Bindings::default().gamepad) {
        Ok(input) => Some(input),
        Err(error) => {
            eprintln!("gamepad input unavailable: {error:#}");
            None
        }
    }
}
impl App<'_> {
    /// All keyboard, pointer and bounded-probe commands cross this boundary.
    fn input(&mut self, input: Input) -> Result<Effect> {
        if self.game.is_active() {
            return if input == Input::Back {
                self.game.cancel();
                self.playback.set_session_suspended(false)?;
                self.menu.input(input, &mut self.playback)
            } else {
                Ok(Effect::None)
            };
        }
        let effect = self.menu.input(input, &mut self.playback)?;
        let start = match self.menu.take_command() {
            Some(Command::NewGame(request)) => Some((request, 1)),
            Some(Command::SplitScreen(request, setup)) => {
                self.game.set_match_setup(setup);
                Some((request, 2))
            }
            None => None,
        };
        if let Some((request, players)) = start {
            self.game.set_profile_name(self.menu.profiles.name(0));
            self.game.start(request, players)?;
            self.set_players(players);
            self.playback.set_session_suspended(true)?;
        }
        Ok(effect)
    }
    /// Gives a new session's players their devices and their own aiming styles.
    fn set_players(&mut self, players: usize) {
        self.mouse_hold_failed = false;
        self.local_players.set_count(players);
        for player in 0..players {
            let saved = self.menu.profiles.aim_style(player);
            let style = self.aim_override[player].or(saved).unwrap_or_default();
            self.local_players.set_style(player, style);
            let speed = self
                .mouse_speed_override
                .unwrap_or_else(|| self.menu.profiles.mouse_speed(player));
            self.local_players.set_mouse_speed(player, speed);
            self.local_players
                .set_stick(player, self.menu.profiles.stick(player));
        }
    }
    /// Gives every device the bindings of the player who uses it.
    fn sync_bindings(&mut self) {
        for player in 0..self.local_players.count() {
            let bindings = self.menu.profiles.bindings(player);
            // A single player can pick up any device at any time.
            let source =
                (self.local_players.count() > 1).then(|| self.local_players.source(player));
            if matches!(source, None | Some(Some(Source::KeyboardMouse))) {
                self.keyboard_mouse.set_bindings(&bindings.keyboard);
            }
            #[cfg(windows)]
            if let Some(gamepads) = &mut self.gamepads {
                for channel in 0..8 {
                    if source.is_none() || source == Some(Some(Source::Pad(channel))) {
                        gamepads.set_bindings(channel, &bindings.gamepad);
                    }
                }
            }
        }
    }
    /// The device a Controls page is waiting for.
    fn listening(&self) -> Option<Device> {
        self.menu.profiles.page().and_then(Menu::listening)
    }
    /// Gives the waiting Controls page its key or button.
    fn bind(&mut self, pressed: Option<Pressed>) -> Result<()> {
        if let Some(page) = self.menu.profiles.page_mut() {
            match pressed {
                Some(pressed) => {
                    if page.bind(pressed) {
                        self.playback.menu_effect(Effect::Accept)?;
                    }
                }
                None => page.set_notice("That key cannot be used. Try another one.".into()),
            }
        }
        Ok(())
    }
    /// The window holds the mouse while a mission is on screen and its player
    /// uses centred aim, or two players share the window. Hidden and bounded
    /// probes never touch the host cursor.
    fn sync_mouse_capture(&mut self) {
        let player = self.local_players.mouse_player(&self.pads);
        let players = self.local_players.count();
        // With no player on the mouse, the first player's style decides.
        let style = self.local_players.style(player.unwrap_or(0));
        let wanted = (style == AimStyle::Centred || players > 1)
            && !self.mouse_hold_failed
            && self.active
            && self.game.camera_snapshot().is_some();
        // A probe's authored mouse still moves a held pointer.
        let probe = self.options.hidden || self.options.frames.is_some();
        let grab = wanted && !probe;
        let Some(state) = self.native.as_ref() else {
            return;
        };
        let window = &state.window;
        if grab != self.mouse_captured {
            if grab {
                let grabbed = window
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
                if let Err(error) = grabbed {
                    eprintln!(
                        "cannot hold the mouse cursor; using the original aim style: {error}"
                    );
                    self.mouse_hold_failed = true;
                    self.local_players
                        .set_style(player.unwrap_or(0), AimStyle::Original);
                    return;
                }
            } else if let Err(error) = window.set_cursor_grab(CursorGrabMode::None) {
                eprintln!("cannot release the mouse cursor: {error}");
            }
            window.set_cursor_visible(!grab);
            self.mouse_captured = grab;
        }
        // The original style needs a pointer. In a split view the held mouse
        // moves one that cannot leave its player's part of the window.
        let size = [state.config.width, state.config.height];
        let pointer = player
            .filter(|_| wanted && players > 1 && style == AimStyle::Original)
            .map(|player| HeldPointer {
                area: split::views(size, players, self.game.split_layout())[player],
                window: size,
                speed: self.local_players.sensitivity(player),
            });
        self.keyboard_mouse.hold_pointer(pointer);
    }
    fn next_aim_style(&mut self, player: usize) {
        self.mouse_hold_failed = false;
        let style = self.local_players.style(player).next();
        self.local_players.set_style(player, style);
        self.aim_override[player] = None;
        self.menu.profiles.set_aim_style(player, style);
        self.sync_mouse_capture();
        if let Some(state) = &self.native {
            state.window.set_title(&format!(
                "GoldenEye 007 - player {} aim: {}",
                player + 1,
                style.label()
            ));
        }
    }
    fn confirm_title(&mut self) -> Result<()> {
        self.title_confirmation_accepted |= self.title.request_outro(self.playback.elapsed())?;
        Ok(())
    }
    /// Applies the latest gamepad pump: which device drives the player, and
    /// any menu press.
    fn gamepad_frame(&mut self) -> Result<()> {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_pump);
        self.last_pump = now;
        self.local_players
            .update(&self.pads, self.keyboard_mouse.take_activity());
        self.sync_bindings();
        let press = self.menu_pad.frame(&self.pads, elapsed);
        let captured = self.pad_capture.frame(&self.pads);
        if let Some(device) = self.listening() {
            if let Some(button) = captured.filter(|_| device == Device::Gamepad) {
                return self.bind(Some(Pressed::Pad(button)));
            }
            let cancel = press == Some(MenuPress::Start)
                || (device == Device::KeyboardMouse && press == Some(MenuPress::Menu(Input::Back)));
            if cancel {
                self.input(Input::Back)?;
            }
            return Ok(());
        }
        let Some(press) = press else {
            return Ok(());
        };
        match (self.playback.stage(), press) {
            (Stage::Title, MenuPress::Start | MenuPress::Menu(Input::Confirm)) => {
                self.confirm_title()?;
            }
            (Stage::Title, _) => {}
            (Stage::MainMenu, _) if self.game.is_active() => {
                // The other buttons belong to the mission.
                if press == MenuPress::Start {
                    self.input(Input::Back)?;
                }
            }
            (Stage::MainMenu, MenuPress::Start) => {
                self.input(Input::Confirm)?;
            }
            (Stage::MainMenu, MenuPress::Menu(input)) => {
                self.input(input)?;
            }
            (_, MenuPress::Start | MenuPress::Menu(Input::Confirm)) => {
                self.playback.confirm()?;
            }
            _ => {}
        }
        Ok(())
    }
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        self.error = Some(error);
        event_loop.exit();
    }
    fn redraw(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        // A queued OS paint/about-to-wait callback can arrive after the final
        // presentation. Do not advance diagnostics beyond the captured frame.
        if self.native.as_ref().is_some_and(|state| {
            self.options
                .frames
                .is_some_and(|limit| state.frames >= limit)
        }) {
            event_loop.exit();
            return Ok(());
        }
        let now = Instant::now();
        let ran = self.game.frames_ran();
        self.game.poll()?;
        if self.game.match_left() {
            // Back to the setup page, which keeps the last match's settings.
            self.input(Input::Back)?;
        }
        if !self.game.is_active() {
            self.keyboard_mouse.forget_unread();
        } else if self.game.frames_ran() > ran {
            self.keyboard_mouse.sample_read();
        }
        let elapsed = now.duration_since(self.last_tick);
        self.last_tick = now;
        self.game.advance_frame_clock(elapsed)?;
        if !self.gameplay_input.is_empty()
            && let Some(state) = self.native.as_ref()
            && state.gameplay_frames_presented > 0
        {
            self.gameplay_input.apply(
                state.gameplay_frames_presented,
                [state.config.width, state.config.height],
                &mut self.keyboard_mouse,
            );
        }
        self.sync_mouse_capture();
        let sample = self.keyboard_mouse.sample();
        let motion = self.keyboard_mouse.motion();
        let size = self
            .native
            .as_ref()
            .map_or(self.size, |state| [state.config.width, state.config.height]);
        let areas = split::areas(size, self.local_players.count(), self.game.split_layout());
        let mut players = self.local_players.inputs(&self.pads, sample, motion, areas);
        for (player, [_, _, width, height]) in players.iter_mut().zip(split::views(
            size,
            self.local_players.count(),
            self.game.split_layout(),
        )) {
            if let Some(player) = player {
                player.aim.aspect = width as f32 / height as f32;
            }
        }
        if self.game.request_frame(now, players, self.movement_probe)? {
            self.keyboard_mouse.sample_sent();
        }
        if let Some(banks) = self.game.take_sound_banks() {
            self.playback.enter_level(banks);
        }
        let sounds = self.game.take_sounds();
        self.playback.game_sounds(&sounds, &self.game.listeners());
        let image = self.playback.tick(elapsed)?;
        if self.smoke_confirm_title
            && !self.title_confirmation_accepted
            && self.playback.stage() == Stage::Title
        {
            self.confirm_title()?;
        }
        let frames = self.native.as_ref().map_or(0, |s| s.frames);
        if let Some(input) = self.menu.tick(frames)? {
            let effect = self.input(input.into())?;
            self.menu.record_probe(frames, input, effect);
        }
        let render_world = self.game.take_render_world();
        let Some(state) = self.native.as_mut() else {
            return Ok(());
        };
        if let Some(world) = render_world {
            if self.developer_startpoint_camera {
                self.developer_camera = world.developer_startpoint_camera()?;
            }
            self.scene_uploads += u32::try_from(state.upload_gameplay_world(world)?)?;
        }
        let mut views = self.game.views().to_vec();
        if views[0].camera.is_none() {
            views = vec![PlayerView {
                camera: self.developer_camera,
                ..Default::default()
            }];
        }
        let names: Vec<String> = (0..views.len())
            .map(|slot| {
                self.menu
                    .profiles
                    .name(slot)
                    .map(|name| String::from_utf16_lossy(name.units()))
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| format!("Player {}", slot + 1))
            })
            .collect();
        if let Some(image) = image {
            state.gpu.update_image(&state.queue, 1, &image)?;
        }
        if !self.playback.ready() {
            return Ok(());
        }
        let capture =
            self.options.capture.is_some() && self.options.frames == Some(state.frames + 1);
        // A bounded capture waits for the actual load result at its last frame;
        // disc I/O never runs on this callback and the existing deadline bounds it.
        if self.options.frames == Some(state.frames + 1)
            && self.game.snapshot().is_some_and(|snapshot| {
                matches!(
                    snapshot.stage,
                    crate::game::SessionStage::Admitting | crate::game::SessionStage::Loading
                )
            })
        {
            return Ok(());
        }
        let overlay = match &self.phones {
            Some(phones) if self.playback.stage() == Stage::MainMenu => phones.layers(self.assets),
            _ => Vec::new(),
        };
        let presented = self.active
            && state.draw(
                self.assets,
                &self.menu,
                &mut self.playback,
                capture,
                &mut self.title,
                GameplayPresentation {
                    snapshot: self.game.snapshot(),
                    overlay,
                    views,
                    names: names.clone(),
                    enemies: self.game.enemies(),
                    hud: self.game.hud_layers(),
                    layout: self.game.split_layout(),
                },
            )?;
        if let Some(phones) = &self.phones
            && self.active
        {
            let views = self.game.views();
            let mut players = self.local_players.phone_views(&self.pads);
            players
                .retain(|&(_, player)| views.get(player).is_some_and(|view| view.camera.is_some()));
            let layout = self.game.split_layout();
            state.stream_views(phones, &players, views, &names, self.assets, layout)?;
        }
        if self.playback.stage() == Stage::Title && self.title.complete() {
            self.playback.confirm()?;
        }
        self.retry_at = None;
        if presented {
            if state.frames == 1 && self.options.smoke_resize {
                let size =
                    PhysicalSize::new((self.size[0] * 3 / 4).max(1), (self.size[1] * 3 / 4).max(1));
                if let Some(actual) = state.window.request_inner_size(size) {
                    state.resize(actual)?;
                }
            }
            if self.options.frames.is_some_and(|n| state.frames >= n) {
                event_loop.exit();
            }
        } else if self.active && !state.zero_size {
            // Occluded/outdated surfaces need a later retry even in draw-on-demand mode.
            self.retry_at = Some(Instant::now() + Duration::from_millis(100));
        }
        Ok(())
    }
    fn event(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: WindowId,
        event: WindowEvent,
    ) -> Result<()> {
        let Some(state) = self.native.as_ref() else {
            return Ok(());
        };
        if state.window.id() != id {
            return Ok(());
        }
        let size = [state.config.width, state.config.height];
        let mut redraw = true;
        let mut title_confirmation = false;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => self
                .native
                .as_mut()
                .expect("checked native window")
                .resize(size)?,
            WindowEvent::Focused(focused) => {
                self.keyboard_mouse.focus(focused);
                if !self.options.hidden {
                    self.active = focused;
                    self.playback.set_paused(!focused)?;
                    self.last_tick = Instant::now();
                }
                self.last_cursor = None;
                self.sync_mouse_capture();
            }
            WindowEvent::CursorLeft { .. } => {
                self.keyboard_mouse.cursor_left();
                self.last_cursor = None;
                redraw = false;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.keyboard_mouse
                    .mouse_button(button, state == ElementState::Pressed);
                let on_back = || {
                    self.last_cursor.is_some_and(|position| {
                        hit([position.x, position.y], size, &self.menu) == Some(Hit::Back)
                    })
                };
                if state == ElementState::Pressed
                    && self.listening() == Some(Device::KeyboardMouse)
                    && !on_back()
                {
                    self.bind(Some(Pressed::Key(Binding::Mouse(button))))?;
                } else if state != ElementState::Pressed || button != MouseButton::Left {
                    redraw = false;
                } else {
                    if self.playback.stage() == Stage::Title {
                        title_confirmation = true;
                    } else if self.playback.stage() != Stage::MainMenu {
                        self.playback.confirm()?;
                    } else if self.game.is_active() {
                        // A click fires once the player sees through their eyes,
                        // so the Back label works only while loading.
                        if self.game.camera_snapshot().is_none()
                            && self.last_cursor.is_some_and(|position| {
                                crate::game::view::hit_back([position.x, position.y], size)
                            })
                        {
                            self.input(Input::Back)?;
                        }
                    } else if let Some(position) = self.last_cursor {
                        let target = hit([position.x, position.y], size, &self.menu);
                        match target {
                            Some(Hit::Row(index) | Hit::Decrease(index) | Hit::Increase(index)) => {
                                if self.menu.select(index, &mut self.playback)? {
                                    let input = match target {
                                        Some(Hit::Decrease(_)) => Input::Left,
                                        Some(Hit::Increase(_)) => Input::Right,
                                        _ => Input::Confirm,
                                    };
                                    self.input(input)?;
                                }
                            }
                            Some(Hit::Back) => {
                                self.input(Input::Back)?;
                            }
                            Some(Hit::Reset) => {
                                self.input(Input::Reset)?;
                            }
                            Some(Hit::Confirm) => {
                                self.input(Input::Confirm)?;
                            }
                            None => {}
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.last_cursor = Some(position);
                self.keyboard_mouse
                    .cursor_moved([position.x, position.y], size);
                if self.playback.stage() == Stage::MainMenu
                    && !self.game.is_active()
                    && let Some(Hit::Row(index) | Hit::Decrease(index) | Hit::Increase(index)) =
                        hit([position.x, position.y], size, &self.menu)
                {
                    self.menu.select(index, &mut self.playback)?;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.keyboard_mouse
                        .key(code, event.state == ElementState::Pressed);
                }
                if event.state != ElementState::Pressed {
                    redraw = false;
                } else {
                    if self.playback.stage() == Stage::Title {
                        title_confirmation = true;
                    } else if self.playback.stage() != Stage::MainMenu {
                        self.playback.confirm()?;
                    } else if event.physical_key == PhysicalKey::Code(KeyCode::F8)
                        && let Some(phones) = &mut self.phones
                    {
                        if !event.repeat {
                            phones.toggle();
                        }
                    } else if let Some(player) =
                        aim_style_key(event.physical_key).filter(|&player| {
                            self.game.is_active() && player < self.local_players.count()
                        })
                    {
                        if !event.repeat {
                            self.next_aim_style(player);
                        }
                    } else if let Some(device) = self.listening() {
                        if event.repeat {
                            redraw = false;
                        } else if event.physical_key == PhysicalKey::Code(KeyCode::Escape) {
                            self.input(Input::Back)?;
                        } else if device == Device::KeyboardMouse {
                            let key = match event.physical_key {
                                PhysicalKey::Code(code) => Binding::from_key(code),
                                PhysicalKey::Unidentified(_) => None,
                            };
                            self.bind(key.map(Pressed::Key))?;
                        }
                    } else if !self.game.is_active()
                        && let Some(page) = self.menu.profiles.page_mut()
                        && page.entry().is_some()
                        && let Some(typed) = typed_text(&event.logical_key)
                    {
                        // Letters that move the cursor elsewhere are text here.
                        let font = &self.assets.font.body;
                        match typed {
                            Typed::Erase => {
                                page.erase();
                            }
                            Typed::Text(text) => {
                                for character in text.chars() {
                                    let mut units = [0; 2];
                                    if character
                                        .encode_utf16(&mut units)
                                        .iter()
                                        .all(|&unit| font.glyph(unit).is_some())
                                    {
                                        page.type_char(character);
                                    }
                                }
                            }
                        }
                    } else if let Some(input) = key_input(&event.logical_key) {
                        if !event.repeat
                            || matches!(input, Input::Up | Input::Down | Input::Left | Input::Right)
                        {
                            self.input(input)?;
                        }
                    } else {
                        redraw = false;
                    }
                }
            }
            WindowEvent::RedrawRequested => return self.redraw(event_loop),
            _ => redraw = false,
        }
        if redraw {
            self.native
                .as_ref()
                .expect("checked native window")
                .window
                .request_redraw();
        }
        if title_confirmation {
            self.confirm_title()?;
        }
        Ok(())
    }
}
impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.active = true;
        self.last_tick = Instant::now();
        if let Err(error) = self.playback.set_paused(false) {
            self.fail(event_loop, error);
            return;
        }
        if self.native.is_none() {
            let result = (|| -> Result<Native> {
                let title = "GoldenEye 007";
                let window = Arc::new(
                    event_loop.create_window(
                        Window::default_attributes()
                            .with_title(title)
                            .with_inner_size(PhysicalSize::new(self.size[0], self.size[1]))
                            .with_visible(false),
                    )?,
                );
                let state = pollster::block_on(Native::new(
                    window,
                    self.assets,
                    self.options.capture.is_some(),
                ))?;
                if !self.options.hidden {
                    state.window.set_visible(true);
                }
                state.window.request_redraw();
                Ok(state)
            })();
            match result {
                Ok(state) => {
                    self.native = Some(state);
                    self.scene_uploads += 1;
                }
                Err(error) => self.fail(event_loop, error),
            }
        } else if let Some(state) = &self.native {
            state.window.request_redraw();
        }
    }
    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.playback.set_paused(true) {
            self.fail(event_loop, error);
        }
        self.active = false;
        self.keyboard_mouse.focus(false);
        self.last_cursor = None;
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Err(error) = self.event(event_loop, id, event) {
            self.fail(event_loop, error);
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if self.mouse_captured
            && let DeviceEvent::MouseMotion { delta } = event
        {
            self.keyboard_mouse.mouse_moved([delta.0, delta.1]);
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // An inactive window still pumps, so devices read as neutral and
        // hot-plug stays current.
        // Phones need a fresh frame even where no gamepad backend fills one: in
        // last pump's frame their own samples would take up the free channels.
        self.pads = Default::default();
        #[cfg(windows)]
        if let Some(gamepads) = &mut self.gamepads {
            self.pads = gamepads.pump(self.active).clone();
        }
        if let Some(phones) = &mut self.phones {
            let over = |view: &PlayerView| view.status.versus.is_some_and(|v| v.result.is_some());
            // One page for every phone. A press after a player's own does nothing.
            let open = |view: &PlayerView| {
                let versus = view.status.versus;
                versus.is_some_and(|v| v.ending == EndingChoice::Open)
            };
            let screen = if !self.game.is_active() {
                Screen::Menu
            } else if self.game.views().iter().any(open) {
                Screen::Continue
            } else if self.game.views().iter().any(over) {
                Screen::Ended
            } else {
                Screen::Mission
            };
            phones.pump(&mut self.pads, self.active, screen);
        }
        if let Err(error) = self.gamepad_frame() {
            self.fail(event_loop, error);
            return;
        }
        if !self.active && self.options.frames.is_none() {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        if self.options.frames.is_some() {
            if Instant::now() >= self.deadline {
                self.fail(
                    event_loop,
                    anyhow::anyhow!(
                        "bounded native menu timed out: {:?}",
                        self.native.as_ref().map(|n| (
                            n.frames,
                            n.acquisition_attempts,
                            &n.acquisition_skips
                        ))
                    ),
                );
                return;
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(16),
            ));
            if self.options.hidden {
                // Hidden windows may receive no OS paint events. Drive only this app's
                // bounded frame operation; do not synthesize desktop input or OS events.
                if let Err(error) = self.redraw(event_loop) {
                    self.fail(event_loop, error);
                }
            } else if let Some(state) = &self.native {
                state.window.request_redraw();
            }
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(8),
            ));
            if let Some(state) = &self.native {
                state.window.request_redraw();
            }
        }
    }
}

/// A key press while a name is being entered.
enum Typed<'a> {
    Text(&'a str),
    Erase,
}

/// `None` leaves the key to the menu: Enter, Esc and the arrows.
fn typed_text(key: &Key) -> Option<Typed<'_>> {
    match key {
        Key::Character(text) => Some(Typed::Text(text)),
        Key::Named(NamedKey::Space) => Some(Typed::Text(" ")),
        Key::Named(NamedKey::Backspace) => Some(Typed::Erase),
        _ => None,
    }
}

fn key_input(key: &Key) -> Option<Input> {
    match key {
        Key::Named(NamedKey::ArrowUp) => Some(Input::Up),
        Key::Named(NamedKey::ArrowDown) => Some(Input::Down),
        Key::Named(NamedKey::ArrowLeft) => Some(Input::Left),
        Key::Named(NamedKey::ArrowRight) => Some(Input::Right),
        Key::Named(NamedKey::Enter | NamedKey::Space) => Some(Input::Confirm),
        Key::Named(NamedKey::Escape | NamedKey::Backspace) => Some(Input::Back),
        Key::Character(c) if c.eq_ignore_ascii_case("w") => Some(Input::Up),
        Key::Character(c) if c.eq_ignore_ascii_case("s") => Some(Input::Down),
        Key::Character(c) if c.eq_ignore_ascii_case("a") => Some(Input::Left),
        Key::Character(c) if c.eq_ignore_ascii_case("d") => Some(Input::Right),
        Key::Character(c) if c.eq_ignore_ascii_case("r") => Some(Input::Reset),
        _ => None,
    }
}
#[cfg(test)]
#[path = "tests/frontend_window.rs"]
mod tests;
