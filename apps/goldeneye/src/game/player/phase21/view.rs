//! Owners the view tail writes (0x8000f0f0..f48c): the game display object,
//! the first user's render view, the map's view point and the application's
//! position history. The display size is the game's own boot video mode; GX
//! view application, portal visibility and the asynchronous load wait are the
//! host renderer's and loader's work and are counted as host adaptations.
use anyhow::{Context, Result, ensure};
use ge_core::camera::{
    ViewConfig, configure_view,
    display::{
        GAME_BOOT_RECT, LOADER_VIEW_SCALARS, TAIL_GAME_VIEW_RADIANS, VIEW_FOV_DEGREES, Viewport,
    },
};

/// The radius 0x8000f1f4 stores into the map's view point entry.
const VIEW_POINT_RADIUS: f32 = 23.0;
const DEGREES_TO_RADIANS: f32 = f32::from_bits(0x3c8e_fa35);

/// The game display object's view fields.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GameView {
    pub viewport: Viewport,
    /// View +0x190 as configured last.
    pub config: ViewConfig,
    /// View +0x48/+0x4c.
    pub scalars: [f32; 2],
    /// +0x1fc/+0x200 once the tail copies the render view centre.
    pub tail_center: Option<[f32; 2]>,
}

/// The first user's render view (0x80170a30).
#[derive(Debug, Clone, Copy)]
pub(crate) struct RenderView {
    pub viewport: Viewport,
    /// +0x32c.
    pub fov_degrees: f32,
    /// View +0x18, +0x28 and +0x38.
    pub eye: [f32; 4],
    pub target: [f32; 4],
    pub up: [f32; 4],
    /// The camera handler's +0x694 points here.
    pub camera_linked: bool,
}

/// The first map's view point entry written by 0x8000ab50 and the tail.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ViewPoint {
    pub position: [f32; 4],
    pub radius: f32,
}

/// Application +0xe0/+0xf0/+0x100 as 0x800081e0 stores them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AppPosition {
    pub previous: Option<[f32; 4]>,
    pub current: [f32; 4],
    pub zone: u16,
}

#[derive(Debug, Default)]
pub(crate) struct ViewTail {
    /// Game byte +0x646.
    pub game_initialized: bool,
    pub game: Option<GameView>,
    pub render: Option<RenderView>,
    pub view_point: Option<ViewPoint>,
    pub position: Option<AppPosition>,
    pub world_view_registered: bool,
    pub registration_finished: bool,
    /// Source calls the host performs in its own renderer or loader.
    pub host_adaptations: u32,
}

impl ViewTail {
    pub fn render_mut(&mut self) -> Result<&mut RenderView> {
        self.render.as_mut().context("render view owner absent")
    }

    pub fn record_position(&mut self, position: [f32; 4], zone: u16) {
        self.position = Some(AppPosition {
            previous: self.position.map(|history| history.current),
            current: position,
            zone,
        });
    }

    /// The display half of 0x80009a40: the boot rectangle, then the view
    /// configured with the constructor field of view.
    pub fn initialize_game_view(&mut self) -> Result<()> {
        ensure!(!self.game_initialized, "game view initialization replays");
        self.game_initialized = true;
        let viewport = Viewport::root(GAME_BOOT_RECT, [0, 0]);
        self.game = Some(GameView {
            viewport,
            config: configure_view(
                viewport.rect.map(|word| word as f32),
                VIEW_FOV_DEGREES * DEGREES_TO_RADIANS,
            ),
            scalars: LOADER_VIEW_SCALARS,
            tail_center: None,
        });
        // The view virtual loads the view into GX.
        self.host_adaptations += 1;
        Ok(())
    }

    /// 0x80170c90 for one local user: one view over the frame buffer.
    pub fn create_render_view(&mut self, camera_position: Option<[f32; 4]>) -> Result<()> {
        ensure!(self.render.is_none(), "render view creation replays");
        self.render = Some(RenderView {
            viewport: Viewport::single_view(),
            fov_degrees: VIEW_FOV_DEGREES,
            eye: camera_position.unwrap_or([0.0; 4]),
            target: [0.0; 4],
            up: [0.0, 1.0, 0.0, 0.0],
            camera_linked: camera_position.is_some(),
        });
        Ok(())
    }

    pub fn write_view_point(&mut self) -> Result<()> {
        let position = self.render_mut()?.eye;
        self.view_point = Some(ViewPoint {
            position,
            radius: VIEW_POINT_RADIUS,
        });
        Ok(())
    }

    fn game_mut(&mut self) -> Result<&mut GameView> {
        self.game.as_mut().context("game view owner absent")
    }

    pub fn store_game_defaults(&mut self) -> Result<()> {
        let center = self.render_mut()?.viewport.center;
        self.game_mut()?.tail_center = Some(center);
        Ok(())
    }

    pub fn configure_game(&mut self, rect: [f32; 4]) -> Result<()> {
        self.game_mut()?.config = configure_view(rect, TAIL_GAME_VIEW_RADIANS);
        Ok(())
    }
}
