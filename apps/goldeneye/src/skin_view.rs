//! Local inspection of skinned models: decoded binding reports, a whole-disc
//! audit and an offscreen render of one skin in its bind or a sampled pose.
use anyhow::{Context, Result, ensure};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    scene::{Geometry, Scene},
    skin::{
        self, Skin,
        mesh::SkinnedMesh,
        parts::{Influence, Part, WEIGHT_ONE},
    },
};
use ge_core::animation::{
    frame,
    skeleton::{self, BoneInput, LocalPose, Skeleton},
    skinning::{self, BoneMatrix},
};
use ge_render::MaterialImage;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

const MAXIMUM_BONES: usize = 128;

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

fn select(edb: &Edb, reference: u32) -> Result<Skin> {
    edb.skin(
        reference,
        skin::Budget {
            skins: 4096,
            bones: MAXIMUM_BONES,
        },
    )?
    .context("skin reference is absent")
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

/// The skin's hierarchy holding its bind pose, or `clip`'s frame when given.
fn pose(edb: &Edb, skin: &Skin, clip: Option<(&Edb, u32, u32)>) -> Result<Skeleton> {
    let inputs = skin
        .bones()
        .iter()
        .map(|bone| BoneInput {
            parent: bone.parent_raw,
            range_end: bone.range_raw,
            auxiliary_raw: [bone.word_4_raw, bone.word_6_raw],
        })
        .collect::<Vec<_>>();
    let mut locals = skin
        .fallback_translations(edb, MAXIMUM_BONES)?
        .vectors
        .into_iter()
        .map(|translation_bits| LocalPose {
            translation_bits,
            quaternion_bits: [0.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        })
        .collect::<Vec<_>>();
    if let Some((owner, reference, index)) = clip {
        sample(owner, reference, index, &mut locals)?;
    }
    let mut skeleton = Skeleton::initialize(
        &inputs,
        skeleton::Budget {
            bones: MAXIMUM_BONES,
            parent_visits: 4096,
        },
    )?;
    skeleton.commit_local_pose(&locals, None, MAXIMUM_BONES)?;
    Ok(skeleton)
}

fn sample(owner: &Edb, reference: u32, index: u32, locals: &mut [LocalPose]) -> Result<()> {
    let clip = owner
        .skeletal_animation(
            reference,
            ge_assets::skeletal_animation::Budget {
                directory_entries: 4096,
                rotation_channels: MAXIMUM_BONES,
                translation_channels: MAXIMUM_BONES,
                auxiliary_channels: 256,
                payload_bytes: 16 << 20,
            },
        )?
        .context("animation reference is absent")?;
    let header = clip.header();
    ensure!(
        usize::from(header.rotation_channels) == locals.len(),
        "animation has {} bones, the skin {}",
        header.rotation_channels,
        locals.len()
    );
    let decoded = frame::decode(
        clip.compressed_payload(owner)?,
        frame::Layout {
            frame_count: header.frame_count,
            rotation_count: header.rotation_channels,
            translation_mask: header.translation_mask_raw,
            auxiliary_count: header.auxiliary_channels,
        },
        index,
        [u32::MAX; 4],
        frame::Budget {
            scalar_records: 4096,
            keys: 65_536,
            coefficients: 65_536,
        },
    )?;
    for rotation in &decoded.rotations {
        locals[usize::from(rotation.bone_index)].quaternion_bits = rotation.quaternion_bits;
    }
    for translation in &decoded.translations {
        locals[usize::from(translation.bone_index)].translation_bits = translation.translation_bits;
    }
    if decoded.translations.iter().any(|t| t.bone_index == 0) {
        let bias = clip.root_bias_bits(owner)?;
        for (lane, bias) in locals[0].translation_bits.iter_mut().zip(bias) {
            *lane = (f32::from_bits(*lane) + f32::from_bits(bias)).to_bits();
        }
    }
    Ok(())
}

/// Append a part, moved by the palette, to one inspection geometry.
fn append(target: &mut Option<Geometry>, mesh: SkinnedMesh, palette: &[BoneMatrix]) -> Result<()> {
    let SkinnedMesh {
        mut geometry,
        influences,
    } = mesh;
    geometry.bounds = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    for (vertex, influence) in geometry.vertices.iter_mut().zip(influences) {
        vertex.position = skinning::position(
            palette,
            influence.bones,
            influence.weights(),
            vertex.position,
        )?;
        for (axis, value) in vertex.position.into_iter().enumerate() {
            geometry.bounds[0][axis] = geometry.bounds[0][axis].min(value);
            geometry.bounds[1][axis] = geometry.bounds[1][axis].max(value);
        }
    }
    let Some(target) = target else {
        *target = Some(geometry);
        return Ok(());
    };
    let first_vertex = u32::try_from(target.vertices.len())?;
    let first_index = u32::try_from(target.indices.len())?;
    target.vertices.extend(geometry.vertices);
    target
        .indices
        .extend(geometry.indices.into_iter().map(|i| i + first_vertex));
    target
        .batches
        .extend(geometry.batches.into_iter().map(|mut batch| {
            batch.first_index += first_index;
            batch
        }));
    target.meshes += geometry.meshes;
    for axis in 0..3 {
        target.bounds[0][axis] = target.bounds[0][axis].min(geometry.bounds[0][axis]);
        target.bounds[1][axis] = target.bounds[1][axis].max(geometry.bounds[1][axis]);
    }
    Ok(())
}

/// Append a rigid model carried by one bone. Its textures follow the skin's in
/// the merged table, so `first_texture` is the skin's table length.
fn append_attachment(
    target: &mut Option<Geometry>,
    mut model: Geometry,
    carrier: BoneMatrix,
    joint: [f32; 3],
    first_texture: usize,
) -> Result<()> {
    for batch in &mut model.batches {
        batch.binding_index += first_texture;
    }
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
    append(
        target,
        SkinnedMesh {
            geometry: model,
            influences,
        },
        &[carrier],
    )
}

/// Textures may live in another EDB; follow them as the texture command does.
fn materials(
    assets: &mut GameAssets,
    edb: &Edb,
    geometry: &Geometry,
) -> Result<BTreeMap<usize, MaterialImage>> {
    let used = geometry
        .batches
        .iter()
        .map(|batch| batch.binding_index)
        .collect::<BTreeSet<_>>();
    let mut result = BTreeMap::new();
    for binding in used {
        let mut hash = geometry.texture_bindings[binding];
        let mut external: Option<Edb> = None;
        for _ in 0..16 {
            let info = external.as_ref().unwrap_or(edb).texture_info(hash)?;
            let Some(file) = info.external_file else {
                break;
            };
            hash = *info
                .frames
                .first()
                .context("external texture has no target")?;
            external = Some(assets.load_edb(&format!("0x{file:08x}"))?);
        }
        let tpl = external.as_ref().unwrap_or(edb).texture_tpl(hash, 0)?;
        result.insert(
            binding,
            MaterialImage {
                image: tpl.decode(0, 0)?,
                wrap_s: tpl.images[0].wrap_s,
                wrap_t: tpl.images[0].wrap_t,
            },
        );
    }
    Ok(result)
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
        .transpose()?;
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
            carrier = Some((palette[bone], joints[bone]));
        }
        for part in edb.skin_parts(&skin, Default::default())? {
            append(&mut geometry, edb.skinned_mesh(&part)?, &palette)?;
            parts_drawn += 1;
        }
    }
    let mut materials = materials(
        &mut assets,
        &edb,
        geometry.as_ref().context("selected skins have no parts")?,
    )?;
    if let Some(((owner, reference), (matrix, joint))) =
        attachment.as_ref().zip(args.attach).zip(carrier)
    {
        let index = owner
            .entity_reference_index(reference)?
            .context("attached entity reference is absent")?;
        let model = owner.entity_geometry_at(index)?;
        let first_texture = edb.textures.len();
        for (binding, image) in self::materials(&mut assets, owner, &model)? {
            materials.insert(first_texture + binding, image);
        }
        if let Some(geometry) = &mut geometry {
            geometry.texture_bindings.extend(&model.texture_bindings);
        }
        append_attachment(&mut geometry, model, matrix, joint, first_texture)?;
    }
    let geometry = geometry.context("selected skins have no parts")?;
    let bounds = geometry.bounds;
    let scene = Scene {
        map_hash: 0,
        zones: Vec::new(),
        placements_not_loaded: 0,
        placements_loaded: 0,
        render_placements: 0,
        navigation_placements: 0,
        nav_meshes: Vec::new(),
        placements: Vec::new(),
        geometry,
    };
    let camera = super::inspection_camera(&scene, args.eye, args.target)?;
    let rendered = pollster::block_on(ge_render::render(
        &scene,
        &materials,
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
