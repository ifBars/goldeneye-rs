//! Local inspection of skinned models: decoded binding reports, a whole-disc
//! audit and an offscreen render of one skin in its bind or a sampled pose.
use crate::character::{self, MAXIMUM_BONES, materials, pose, select};
use anyhow::{Context, Result, ensure};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    scene::Geometry,
    skin::{
        mesh::SkinnedMesh,
        parts::{Influence, Part, WEIGHT_ONE},
    },
};
use ge_core::animation::skinning::{self, BoneMatrix};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(clap::Args)]
pub struct RenderArgs {
    disc: PathBuf,
    /// Resource virtual name or hash holding the skins, for example a character EDB.
    resource: String,
    output: PathBuf,
    /// Skin reference; repeat to draw several skins that share one skeleton.
    #[arg(long = "skin", value_parser = super::parse_hash, default_value = "0")]
    skins: Vec<u32>,
    /// Resource holding the clip; the bind pose is drawn without one.
    #[arg(long, requires = "animation")]
    animation_resource: Option<String>,
    #[arg(long, value_parser = super::parse_hash, requires = "animation_resource")]
    animation: Option<u32>,
    #[arg(long, default_value_t = 0)]
    frame: u32,
    /// Resource holding a rigid model to hang on a tagged bone, such as a weapon.
    #[arg(long, requires = "attach")]
    attach_resource: Option<String>,
    /// Entity hash or index-form reference of the attached model.
    #[arg(long, value_parser = super::parse_hash, requires = "attach_resource")]
    attach: Option<u32>,
    /// Skin tag of the bone it follows.
    #[arg(long, value_parser = super::parse_hash, default_value = "70")]
    attach_tag: u32,
    #[arg(long, default_value_t = 1280)]
    width: u32,
    #[arg(long, default_value_t = 720)]
    height: u32,
    #[arg(long, num_args = 3, allow_hyphen_values = true)]
    eye: Option<Vec<f32>>,
    #[arg(long, num_args = 3, allow_hyphen_values = true)]
    target: Option<Vec<f32>>,
}

/// Counts only: no position, weight or other game data is exported.
pub fn report(edb: &Edb, reference: u32) -> Result<serde_json::Value> {
    let skin = select(edb, reference)?;
    let parts = edb.skin_parts(&skin, Default::default())?;
    let parts = parts.iter().map(describe).collect::<Vec<_>>();
    Ok(serde_json::json!({
        "resource_hash": edb.header.hash,
        "skin_hash": skin.descriptor().hash,
        "bones": skin.bone_count(),
        "parts": parts,
        "scope": "Part records and decoded vertex-to-bone bindings, as counts. Opaque part words are raw.",
    }))
}

fn describe(part: &Part) -> serde_json::Value {
    let meshes = part
        .bindings
        .iter()
        .map(|binding| {
            let used = binding
                .influences
                .iter()
                .flat_map(|influence| influence.bones)
                .collect::<BTreeSet<_>>();
            serde_json::json!({
                "positions": binding.influences.len(),
                "runs": binding.runs,
                "blended": binding.influences.iter().filter(|i| i.weights_raw[1] != 0).count(),
                "bones": used,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "group": part.group,
        "word_8_raw": part.word_8_raw,
        "word_10_raw": part.word_10_raw,
        "entity_index": part.entity_index,
        "entity_type": part.entity_type,
        "meshes": meshes,
    })
}

#[derive(Default, serde::Serialize)]
struct Audit {
    resources: usize,
    /// Skin count of every resource that has any.
    skins_by_resource: BTreeMap<String, usize>,
    skins: usize,
    parts: usize,
    meshes: usize,
    positions: usize,
    blended_positions: usize,
    corners: usize,
    errors: Vec<serde_json::Value>,
}

/// Decode every skin in the main index and pair each corner with its bones.
pub fn audit(disc: &std::path::Path) -> Result<serde_json::Value> {
    let mut assets = GameAssets::open(disc, "Filelist.bin")?;
    let names = assets
        .index
        .entries
        .iter()
        .filter(|entry| entry.path.to_ascii_lowercase().ends_with(".edb"))
        .map(|entry| entry.path.clone())
        .collect::<Vec<_>>();
    let mut audit = Audit::default();
    for name in names {
        let edb = assets.load_edb(&name)?;
        audit.resources += 1;
        let count = usize::from(edb.tables.get(4).context("missing skin directory")?.count);
        if count != 0 {
            audit.skins_by_resource.insert(name.clone(), count);
        }
        for index in 0..count {
            audit.skins += 1;
            if let Err(error) = include(&edb, index, &mut audit) {
                audit.errors.push(serde_json::json!({
                    "resource": name, "skin_index": index, "error": format!("{error:#}"),
                }));
            }
        }
    }
    let mut result = serde_json::to_value(&audit)?;
    result["scope"] = serde_json::json!(
        "Every directory skin decoded to one influence per mesh corner, plus finite bind joints. Not a comparison with the original game."
    );
    Ok(result)
}

fn include(edb: &Edb, index: usize, audit: &mut Audit) -> Result<()> {
    // A local reference selects by directory index, so duplicated hashes and
    // skins stored outside the base section are still visited once each.
    let skin = select(edb, 0x8000_0000 | u32::try_from(index)?)?;
    ensure!(
        skin.descriptor().directory_index == index,
        "skin reference selected another entry"
    );
    skin.bind_joints(edb, MAXIMUM_BONES)?;
    for part in edb.skin_parts(&skin, Default::default())? {
        audit.parts += 1;
        for binding in &part.bindings {
            audit.meshes += 1;
            audit.positions += binding.influences.len();
            audit.blended_positions += binding
                .influences
                .iter()
                .filter(|influence| influence.weights_raw[1] != 0)
                .count();
        }
        audit.corners += edb.skinned_mesh(&part)?.influences.len();
    }
    Ok(())
}

/// Append a part, moved by the palette, to one inspection geometry.
fn append(target: &mut Option<Geometry>, mesh: SkinnedMesh, palette: &[BoneMatrix]) -> Result<()> {
    let SkinnedMesh {
        mut geometry,
        influences,
    } = mesh;
    for (vertex, influence) in geometry.vertices.iter_mut().zip(influences) {
        vertex.position = skinning::position(
            palette,
            influence.bones,
            influence.weights(),
            vertex.position,
        )?;
    }
    geometry.bounds = character::bounds(&geometry);
    character::join(target, geometry)
}

/// Append a rigid model carried by one bone, with its textures after the skin's.
fn append_attachment(
    target: &mut Option<Geometry>,
    mut model: Geometry,
    carrier: BoneMatrix,
    joint: [f32; 3],
) -> Result<()> {
    let bindings = &mut target
        .as_mut()
        .context("selected skins have no parts")?
        .texture_bindings;
    for batch in &mut model.batches {
        batch.binding_index += bindings.len();
    }
    bindings.append(&mut model.texture_bindings);
    // The palette starts from the bind pose, so give it a point there.
    for vertex in &mut model.vertices {
        for (value, joint) in vertex.position.iter_mut().zip(joint) {
            *value += joint;
        }
    }
    let whole = Influence {
        bones: [0; 2],
        weights_raw: [WEIGHT_ONE, 0],
    };
    let influences = vec![whole; model.vertices.len()];
    let mesh = SkinnedMesh {
        geometry: model,
        influences,
    };
    append(target, mesh, &[carrier])
}

pub fn render(args: RenderArgs) -> Result<serde_json::Value> {
    let mut assets = GameAssets::open(&args.disc, "Filelist.bin")?;
    let edb = assets.load_edb(&args.resource)?;
    let clips = args
        .animation_resource
        .as_deref()
        .map(|name| assets.load_edb(name))
        .transpose()?;
    let clip = clips
        .as_ref()
        .zip(args.animation)
        .map(|(owner, reference)| (owner, reference, args.frame));
    let attachment = args
        .attach_resource
        .as_deref()
        .map(|name| assets.load_edb(name))
        .transpose()?
        .zip(args.attach);
    let mut geometry = None;
    let mut carrier = None;
    let mut parts_drawn = 0;
    for &reference in &args.skins {
        let skin = select(&edb, reference)?;
        let joints = skin.bind_joints(&edb, MAXIMUM_BONES)?;
        let palette = skinning::palette(&pose(&edb, &skin, clip)?, &joints)?;
        if attachment.is_some() && carrier.is_none() {
            let tag = skin
                .find_tag(&edb, args.attach_tag, 4096)?
                .context("skin has no bone with the attachment tag")?;
            let bone = usize::from(tag.bone_index);
            let (matrix, joint) = palette
                .get(bone)
                .zip(joints.get(bone))
                .context("attachment bone is outside the skeleton")?;
            carrier = Some((*matrix, *joint));
        }
        for part in edb.skin_parts(&skin, Default::default())? {
            append(&mut geometry, edb.skinned_mesh(&part)?, &palette)?;
            parts_drawn += 1;
        }
    }
    let skin_geometry = geometry.as_ref().context("selected skins have no parts")?;
    let first_texture = skin_geometry.texture_bindings.len();
    let mut images = materials(&mut assets, &edb, skin_geometry)?;
    if let Some(((owner, reference), (matrix, joint))) = attachment.zip(carrier) {
        let index = owner
            .entity_reference_index(reference)?
            .context("attached entity reference is absent")?;
        let model = owner.entity_geometry_at(index)?;
        for (binding, image) in materials(&mut assets, &owner, &model)? {
            images.insert(first_texture + binding, image);
        }
        append_attachment(&mut geometry, model, matrix, joint)?;
    }
    let geometry = geometry.context("selected skins have no parts")?;
    let bounds = geometry.bounds;
    let scene = character::scene(geometry);
    let camera = super::inspection_camera(&scene, args.eye, args.target)?;
    let rendered = pollster::block_on(ge_render::render(
        &scene,
        &images,
        camera,
        args.width,
        args.height,
    ))?;
    super::write_new(&args.output, &super::encode_png(&rendered.image)?)?;
    Ok(serde_json::json!({
        "resource_hash": edb.header.hash,
        "skins": args.skins,
        "parts": parts_drawn,
        "animation": args.animation,
        "frame": args.animation.map(|_| args.frame),
        "bounds": bounds,
        "adapter": rendered.evidence.adapter,
        "triangles": rendered.evidence.triangles,
        "scope": "Unlit local preview with every part drawn, including alternatives. Not a comparison with the original game.",
    }))
}
