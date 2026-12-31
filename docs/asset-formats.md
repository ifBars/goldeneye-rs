# Asset format observations

Observed image: SJBE52 revision 0, RVZ; title `James Bond: Golden Eye`. Data
partition: 46 files, 3,802,534,697 file bytes. Original image is unchanged.

| Index | Entries | Observed role |
| --- | ---: | --- |
| Filelist.bin | 919 | 903 EDB resources plus other data |
| File_COM.bin | 1,326 | Common audio; some hash-only entries |
| File_USA.bin | 5,060 | US audio/data |
| File_FRE.bin | 3,585 | French audio/data |
| File_SPA.bin | 3,585 | Spanish audio/data |

These are entries, not necessarily unique resources; duplicate storage locations
reduce optical seek times. Every indexed base range fits its companion `.000`.

## EngineX Filelist v7 (big-endian)

Header: version u32, total index size u32, count u32, packed build flag u16,
archive-count field u16, signed self-relative name-table pointer i32. The observed
archive-count field is zero; it is not used to reject the present archive.

Each entry: base length u32, hash u32, resource version u32, flags u32, location
count u32, then that many `(offset u32, container number u32)` pairs. Name table:
one self-relative i32 pointer per entry. Strings decode bytewise modulo 256 by
adding 0x16 and subtracting the entry index and character index. A decoded zero
terminates the name; empty names are valid for hash-addressed audio.

Virtual paths like `x:\bondx\binary\...` describe the original build layout, not
host paths. Never use them directly for filesystem writes. The parser does not
extract files, execute code, or infer resource types from names alone.

**EDB length caveat:** the index length may cover only a base section. A full EDB
reader must validate its own header/section lengths; index validation is not full
resource validation. Most main EDB entries report version 263; one bundled test
resource uses 262. Their observed metadata layout is shared.

## EDB metadata and texture loading

Big-endian `GEOM`: resource hash at 0x04, version at 0x08, flags at 0x0c, raw
timestamp at 0x10, declared payload size at 0x14 and base size at 0x18. Six
platform words at 0x1c and three reserved words at 0x34 are preserved. Some
platform words point at a relocation trailer beyond the declared payload; we do
not treat that trailer as decoded resource data or execute/relocate disc code.

Sixteen 8-byte directory descriptors start at 0x40: signed count i16, unknown
hash-table-size i16, and signed self-relative pointer i32. Counts and descriptor
targets are checked. **Unknown section record layouts/bodies are not validated**
merely because their descriptor is in range. Texture records (descriptor 15 at
0xb8) are 28 bytes: hash u32, section/debug u16, absolute body address u32, runtime
pointer u32, logical width/height u16, game flags u32, flags u32.

Texture bodies contain dimensions/depth, flags, scroll, frame/image counts,
framerate, mip count, EngineX format, color and external-file hash. For these
versions, 0xffffffff means local; local image pointers at 0x2c are self-relative.
An external record stores **one target texture hash** there, even when its image
count describes a longer animation (observed count 20). The loader follows
file/texture hashes, rejects cycles, limits depth to 16, and checks dimensions.
The full external graph has not yet been audited against original runtime use.

Payloads are checked against the next physical resource/container boundary. One
character EDB declares 95,718,048 payload bytes while its base is only 463,904.
The loader reads 16 MiB chunks with a 256 MiB resource cap and never substitutes
the indexed base length for the declared payload length.

## Wii textures

Local images are TPL containers (`0x0020af30`), including sampler state, storage
dimensions, GX format and image/palette offsets. All mip byte ranges are checked
using padded GX tile sizes. The API decodes I4, I8, IA4, IA8, RGB565, RGB5A3,
RGBA8, CI4, CI8, C14X2 and CMPR; C14X2 currently has synthetic-test evidence only.
Palette formats IA8/RGB565/RGB5A3 are supported.

GX storage uses tile rows, AR/GB planes for RGBA8 and 8x8 macroblocks containing
four CMPR subblocks. CMPR uses big-endian endpoints/selectors and GX's 5/8–3/8
interpolation. The transparent selector retains the endpoint-average RGB with
zero alpha. I4/I8 replicate intensity into alpha as well as RGB; material/channel
operations remain a future rendering responsibility.

EDB logical sizes sometimes differ from TPL storage sizes: e.g. 257x512 stored
as 512x512, or 2x2 stored as 4x4. The reader preserves both. TPL decoding returns
the stored image; EDB PNG export crops to the logical extent at each mip. Future
rendering must establish UV/sampler behavior from geometry/material evidence.

Observed local audit: 903 EDB metadata records, 17,756 texture records, 18,711
local images and 124,164 decoded mip images, with 1,541 external references
counted separately. No unknown resource-body or original-reference parity claim
is implied. Regenerate source-bound evidence with `cargo xtask resources <disc>`.

## Static map geometry (observed Wii v263)

The map directory uses 16-byte common records, with an absolute body address at
+8. Map body type 0x500 has a zone count at 0x84 and 0x8c-byte zone records at
0x88. Each zone starts with a reference-table index, an identifier relative
pointer, and has bounds at +0x68. The reference table also uses common records;
local entries have hash zero and an absolute entity address at +8. Other forms
are rejected until implemented.

Entity types encountered in the Dam's static zone graph:

- 0x608: zone link, following another reference index at +0x58.
- 0x603: split, child count at +0x54 and relative child pointers at +0x5c.
- 0x601: mesh, using separate position/UV/color pools and indexed strips.

Traversal checks cycles, sharing, depth and node budgets. Unsupported types fail
explicitly. Type 0x607 occurs in the root entity directory but is not traversed by
this static-zone path. Static factory/type metadata identifies it as navigation
mesh data. Its arrays decode separately; original traversal behavior and remaining
body fields are unresolved. No actor/script behavior is run.

For Wii mesh type 0x601, the relevant relative pointers are +0x54 material remap,
+0x58 strip batches, +0x5c positions, +0x60 UVs and +0x64 colors. Batch count is
at +0xa4, position count +0xa8, and the raw index-format/UV-scale word +0xb0.
Only the observed low-bit format 0x203 is accepted. UVs are signed i16 pairs
scaled by 2^(16 - ((word >> 28) & 7)). Positions occupy 16 bytes: three floats
and one preserved packed-normal/unknown word. Normal indices remain preserved;
normal decoding and dynamic lighting are not implemented.

Each batch has a 32-byte header and a declared stream byte length. The observed
stream uses 16-bit 0x0098 commands, a corner count, then four u16 indices per
corner: position, normal/unknown, color and UV. Position/UV/color indices are
independent. Zero padding must remain zero; unknown commands are rejected.
Strips become alternating-winding triangle lists without dropping degenerates;
decoded counts must match each batch's declared triangle count.

Batch texture IDs address the EDB texture table directly, optionally after a
per-mesh u16 remap (entity flag bit 0). The Dam has 104 textures and 103 separate
material-reference records; a placed prop uses valid texture index 103. This
corrects the earlier preview's mistaken material-reference indirection. A synthetic
regression covers unequal table lengths and nonidentity references.

Material-reference common records point to observed 12-byte bodies: source file
hash (0xffffffff local), texture index and an unknown word. Reference 74 targets
texture 75, but this is not a remap for batch 74. References are retained separately
as `MaterialReference`; their full runtime purpose remains unresolved. Batch
flags/transparency and unknown words are retained for later state decoding.

The tested Dam map resolves 20 zone links and 20 splits into 132 mesh leaves,
69,368 expanded corners, 51,808 triangles and 381 batches. Nine material images
are used by this static graph. Skies, effects, collision, actors and draw-state
parity remain separate work.

## Map placements (observed Wii v263)

Map fields +0x48/+0x4c provide the placement count and relative record pointer.
Each 60-byte record preserves hash (+0), position (+4), flags (+16), Euler rotation
(+20), scale (+32), engine flags (+44), map-on (+46), object hash (+48), light set
(+52), signed group (+54), and unknown word (+56). Object hashes resolve against
the root entity directory, not the zone reference table.

The Dam has 241 placements. Strict `--placements` loading decodes all records:
240 resolve to mesh/split prototypes; record 167 resolves to a 0x607 navigation
mesh retained separately. `placements_loaded` counts both kinds; `render_placements`
and `navigation_placements` distinguish them. Navmesh instances retain model/status
records and share graph data, without adding GPU triangles or changing render
bounds. Corrupt known navmeshes and missing hashes still fail even in explicitly
incomplete mode. No original navigation behavior, collision or actor logic is implemented.

See [triangle graph layouts and diagnostics](triangle-graphs.md) for the separate
0x607 reader, static type-identity evidence and full root-directory corpus audit.
Static classification does not establish original navigation/traversal behavior.

Prototype vertices/indices are decoded once per object hash and reused by draws
with model matrices. Initial T * S * Rz * Rx * Ry and its Euler polynomial now
follow static native builder evidence; see [placement transforms](placement-transforms.md).
Original-runtime rendering, later mutation and visibility parity remain unverified.
Raw flags, angles and scale remain available. This path submits 213,085 triangles
in 1,996 draws from 135,003 unique buffer triangles, 177,811 corners and 91 textures.
These counts include the static zones and supported placements, not a complete level.

## Skinned meshes (observed Wii v263)

Skin body `+0x6c` addresses 0x14-byte part records, counted by the words at
`+0x68`, `+0x70` and `+0x78`. Each record holds a relative pointer to and a count
of binding pointers, an opaque word, the root entity reference of the part's mesh
at `+0xc`, and another opaque word. There is one binding for each 0x601 mesh under
that entity, in split order.

A binding covers the mesh's position pool, not its strip corners:

| Offset | Type | Meaning |
| --- | --- | --- |
| 0 | u32 | Byte offset from the binding to its weights |
| 4 | 6-byte runs | u16 position count, then four u8 bone indices; 0xff is unused |
| weights | u16 pairs | One pair per position, in run order; 0x2000 is one |

Zero padding aligns the weights to four bytes. Runs apply to consecutive position
indices, so a corner finds its bones through its own position index. No mesh on
the image uses the third or fourth bone slot, and the reader rejects them because
a weight pair could not describe them.

Positions are in the bind pose. Adding the `+0x44` translations from the root down
to a bone gives that bone's bind joint. A posed position is the weighted sum, over
its bones, of `bone transform * (position - bind joint)`.
`Skin::bind_joints` and `Edb::skinned_mesh` supply the inputs, and
`ge_core::animation::skinning` computes the result for `GpuScene::update_vertices`.

**Checked on the supported image:** `scan-skins` decodes 555 of 556 directory
skins across 903 resources: 1,155 meshes, 549,451 positions (284,281 of them
blended) and 1,026,549 corners. In every mesh the run counts add up to exactly the
mesh's own position count, every bone index is inside the skeleton and every
weight pair adds up to one, within two of 0x2000. The remaining skin, in
`as_bx_arc_100.edb`, names an entity in a resource that has none and is reported
as an error. Positions blended evenly between a bone and its parent lie a median
0.08 units from the joint they share, against 0.63 from a typical joint. A player
character and first-person arms posed from their own clips were rendered and
looked whole, with bent limbs and closed joints. No comparison with the original
game has been made.

**Inferred:** the hierarchy stores no bind rotation, and identity is the reading
that puts the joints inside the mesh. The original skinning code was not examined,
so its arithmetic and precision are not matched. The opaque words are raw: `+8`
names a bone index in every record of the second group and is -2 in the first,
and `+0x10` looks like a slot number for interchangeable parts. Which parts
the game shows together is not decoded, nor is moving the packed normals.

Third-person clips declare auxiliary channels. Their frame payload holds records
for the bones only, so bone poses decode; the auxiliary data does not.

```powershell
goldeneye skin-parts <disc> <resource> <skin>
goldeneye scan-skins <disc>
goldeneye render-skin <disc> <resource> <output.png> --skin <skin> `
  --animation-resource <resource> --animation <animation> --frame <n>
```

The first two print counts only. `render-skin` writes an unlit local PNG.

## Zone records, fog and map skies

Each map zone's word +4 is a relative pointer to a common record:

- +0x00 fog start, +0x04 fog end, +0x10 fog switch, +0x2c fog color (RGB).
- +0x20 flags. Bit 0 makes the zone's sky follow the camera's X and Z, at the
  height in +0x3c.
- +0x38 signed index into the map's sky list. A negative index means no sky.

The zone setup (`803165d0`) and fog call (`802bfeb0`) use a GX exponential curve
with the end distance doubled: the fog amount is `1 - 2^(-8 d)`, where `d` is
`(depth - start) / (2 end - start)` held between 0 and 1. A display byte selects
a linear curve instead when it is one; its constructor clears it and no other
writer was found. Additive and subtractive surfaces and meshes with flag 0x10
get no fog. Multiplied layers fade to white, which leaves the target unchanged.
Of the ten split-screen maps and the Tutorial, only Railyard switches fog on.

Map words +0x40/+0x44 hold a count and a relative pointer to sky references. A
reference is a root entity (0x82...) or an animation script (0x84...) whose
entity commands place the parts. The original shows the skies of zones in view
(`8032d820`). The reader adds every selected sky at its first-frame pose. No
checked sky has more than one key on a track. Industrial, Outpost, Jungle and
the Tutorial use this list; Railyard, Statue Park and Docks place theirs as
ordinary objects.

## Moving textures

A texture body's scroll pair is signed. The update (`802ab340`) adds
`scroll / 30000` of the texture's size every sixtieth of a second and wraps at
one. Bodies with several images show them in order at the stored rate per second.

## Native inspection rendering

`ge-render` uploads decoded corner attributes, triangle indices and padded TPL
RGBA images through wgpu, following the surface draw state below. Sampler wrap
modes are read from TPL. Exact filters and mips, environment maps and dynamic
lights remain pending.

### Surface draw state

Static reading of the mesh submitter (`802a0210`), its batch loop (`8029e0d0`)
and the texture-stage setup (`802bc900`) establishes these rules:

- Color and alpha are texture times vertex color times two, clamped to one. The
  doubling flag at `806e9db8` is one in the image, so vertex color 128 is full
  brightness. Map vertex colors already hold the baked light.
- Mesh flag 0x400 and batch flag 0x10 mean the surface is never drawn.
- The high byte of the batch transparency word selects the blend: 0 source
  alpha, 1 additive with source alpha, 2 subtract, 3 multiply the target by the
  source. Batches with 3 are light layers over the same corners, so equal depth
  must pass. The low byte is a fade layer and does not affect a full-alpha view.
- Alpha must exceed 185 of 255 on ordinary surfaces. It must only exceed 1 with
  batch flag 0x8, any blend other than 0, or mesh flag 0x40000000.
- Back faces are culled unless batch flag 0x40 is set. Fronts are clockwise.
- Mesh flags 0x40000000 and 0x20000000 put a mesh in the list drawn after the
  opaque one. Only 0x40000000 stops depth writes. Mesh flag 0x800 also stops
  them, 0x8 forces them and 0x1000 disables the depth test.
- A nonzero signed halfword at mesh +8 replaces distance in the sort key.

The sort routine itself was not read. Drawing the later list far to near, with
negative priorities first and positive ones last, is inferred from the key's
values. Mesh flag 0x2 asks for the level's ambient and three directional lights;
no mesh of the four multiplayer maps checked or the Tutorial sets it, and it is
not implemented. Full-screen effects after the world were not examined, so
overall brightness against the original is unverified.

The local RTX 3060 Ti/Vulkan run confirms texture sampling, depth occlusion,
alpha discard, shared geometry with distinct instance transforms, and padded
readback with a synthetic GPU regression, separately
from a real-map render. No original-reference image comparator has run.

The [native inspection window](native-viewer.md) and PNG path share a persistent
`GpuScene` encoder. View/projection and model uniforms are separate so camera
changes do not recreate model/geometry buffers. Decoded textures always upload as
RGBA8; BGRA swapchain targets are handled independently, with normalized RGBA
readback. The synthetic GPU check exercises that channel-order distinction.

The Dam's large black surface with material 0, batch flags 0x190 and geometry
extending down to y=-224.631 carries the hidden batch flag, so previews no longer
draw it. The documented close camera is an inspection viewpoint, not an
inferred original spawn/cutscene camera.

## Format references

- [nod API](https://docs.rs/nod/1.4.4/nod/)
- [Dolphin RVZ specification](https://github.com/dolphin-emu/dolphin/blob/master/docs/WiaAndRvz.md)
- [EngineXFilelistUtil](https://github.com/BrinchEbsen/EngineXFilelistUtil), Filelist reader
- [Swyter's Filelist description](https://github.com/Swyter/sphinxtools/blob/master/sphinx_filelistbin.bt), earlier versions
- [Eurochef metadata descriptions](https://github.com/eurotools/eurochef/tree/main/eurochef-edb/src), independently studied layout references
- [Dolphin GX format reference](https://github.com/dolphin-emu/dolphin/blob/master/Source/Core/VideoCommon/TextureDecoder_Generic.cpp), hardware color/tile behavior; no source copied

## Reader limits and regression inputs

Run `cargo test --locked -p ge-assets --lib binary::tests` and then
`cargo test --locked -p ge-assets --lib disc::tests`. The tables in
`src/tests/{binary_bounds,disc}.rs` are authored in source. Replay requires
no corpus, external tool or disc. Extend these deterministic cases before
adding a separate fuzz runner. They exercise parser behavior only.

The wrapper checks component names and nested directory ends after metadata
loading. It rejects executable reads, limits each requested read to 64 MiB,
checks the offset and clips to remaining file bytes. This is no aggregate or
open-time memory guarantee. In nod 1.4.4, see `src/disc/gcn.rs` where
`read_box_slice` receives the header-derived FST size and `src/disc/mod.rs`
where Wii size units are scaled by four. That allocation happens upstream
before our traversal. Neither these fixtures nor the read cap establishes a
safe metadata budget for arbitrary images.
