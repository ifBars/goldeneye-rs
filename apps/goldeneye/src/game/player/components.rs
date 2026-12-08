//! Live TP entry uses the existing inventory, definition registry and resource
//! wrappers. No diagnostic layer initializer or elapsed prewarm runs here.
mod first_person;
mod postbind;
mod skeleton;
mod textures;
use super::{
    super::{actors::Definitions, world::post_trigger_resources, world_hooks},
    Owned as Player,
};
use anyhow::{Context, Result, ensure};
use ge_core::mission::{
    player::{
        components::{self, Preparation, TextureRequest},
        world::World,
    },
    session::Session,
};

pub(crate) struct Sources<'a> {
    pub session: &'a Session,
    pub definitions: &'a mut Definitions,
    pub resources: &'a mut post_trigger_resources::Owned,
    pub assets: &'a mut ge_assets::resource::GameAssets,
    pub identities: &'a mut components::Registry,
}
pub(super) struct Owned {
    pub preparation: Preparation,
    pub target: Option<post_trigger_resources::Target>,
    pub textures: Vec<post_trigger_resources::Target>,
    pub skeleton_source: Option<post_trigger_resources::FileBinding>,
    pub component_source: Option<post_trigger_resources::FileBinding>,
    pub skin: Option<ge_assets::skin::Skin>,
    pub postbind: postbind::Owned,
    pub first_person: first_person::Assets,
}
impl Owned {
    pub fn new() -> Self {
        Self {
            preparation: Preparation::new(),
            target: None,
            textures: Vec::new(),
            skeleton_source: None,
            component_source: None,
            skin: None,
            postbind: postbind::Owned::new(),
            first_person: first_person::Assets::default(),
        }
    }
}
pub(super) fn initialize(
    player: &mut Player,
    sources: Sources<'_>,
    world: &mut World,
    hook: &world_hooks::Attempt,
) -> Result<()> {
    hook.ensure_current()?;
    if player.flag.is_none() {
        return Ok(());
    }
    let receipt = player
        .virtual_init
        .completion()
        .context("components require the actual basic initializer return")?;
    let item = world.item(receipt.item())?;
    player.components.preparation.prepare(
        components::Bindings {
            base: &player.base,
            basic: receipt,
            reset: &mut player.reset,
            prelude: &mut player.prelude,
            item,
        },
        &mut Provider {
            session: sources.session,
            hook,
            identities: &mut *sources.identities,
        },
    )?;
    hook.ensure_current()?;
    let visual = sources.definitions.visual(
        player
            .reset
            .character()
            .context("component character owner is absent")?,
    )?;
    player.components.preparation.bind_visual(visual)?;
    // The real helper requests the skin before enumerating its texture refs.
    // Store the returned owner before any subsequent generation/provider check.
    player.components.target = Some(sources.resources.request_player_target(
        visual.file(),
        visual.skin(),
        sources.assets,
    )?);
    hook.ensure_current()?;
    let target = player
        .components
        .target
        .as_ref()
        .context("component target owner disappeared")?;
    ensure!(
        visual.texture_request() == TextureRequest::EnumerateSkin,
        "explicit component texture requests require their actual source provider"
    );
    player
        .components
        .preparation
        .skin_requested(target.file(), target.target())?;
    // The same retained file owner supplies the geometry texture traversal.
    let textures = target.skin_texture_dependencies()?;
    hook.ensure_current()?;
    player
        .components
        .preparation
        .textures_enumerated(target.file(), target.target(), textures)?;
    textures::resolve(
        &mut player.components.preparation,
        target,
        &mut player.components.textures,
        sources.resources,
        sources.assets,
        hook,
    )?;
    skeleton::bind(
        &mut player.components,
        sources.resources,
        sources.assets,
        hook,
    )?;
    hook.finish_tp_bind(&mut player.components.preparation)?;
    hook.ensure_current()?;
    player
        .components
        .preparation
        .attach_tp(world.item_mut(receipt.item())?, 65_536)?;
    hook.ensure_current()?;
    postbind::initialize(
        &mut player.components,
        &mut player.base,
        world.item_mut(receipt.item())?,
        sources.resources,
        sources.assets,
        hook,
    )?;
    player.components.preparation.finish_third_person(
        &player.base,
        world.item_mut(receipt.item())?,
        hook.animation_callbacks()?,
    )?;
    hook.ensure_current()?;
    // Actual TP helper return precedes the separate FP construction call. No
    // animation event or pose postprocessor is invoked by the source tail.
    first_person::initialize(player, sources, world, hook)
}
struct Provider<'a> {
    session: &'a Session,
    hook: &'a world_hooks::Attempt,
    identities: &'a mut components::Registry,
}
impl components::Provider for Provider<'_> {
    fn allocate_animator(
        &mut self,
        player: ge_core::mission::player::identity::PlayerId,
    ) -> Result<components::Identity> {
        self.hook.ensure_current()?;
        self.identities.allocate(player)
    }
    fn session_manager_present(&mut self) -> Result<bool> {
        self.hook.ensure_current()?;
        ensure!(
            self.session.active() == Some(self.session.identity()),
            "component cleanup lost active session ownership"
        );
        Ok(self.session.managers().is_some())
    }
    fn mark_interface_dirty(&mut self, _: u32) -> Result<()> {
        self.hook.ensure_current()?;
        anyhow::bail!("bound component interface requires its actual dirty-channel provider")
    }
}
