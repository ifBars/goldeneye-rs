//! Test-only resident clip provider and header builder. Independent synthetic
//! data: authored payloads, keys and skin vectors, no original resources.
use super::super::{
    ClipPointer, Stage as HeaderStage,
    initialization::{Record, Storage},
    position,
};
use super::*;
use crate::animation::{context::SkinKey, frame::fixtures};

pub(crate) const ANIMATION_FILE: u32 = 0x0102_00ab;
pub(crate) const SKIN: SkinPair = SkinPair {
    file: 0x010a_0037,
    reference: 0x0d00_016f,
};

/// Configures an actual returned header as resident with `keys.len()` heap
/// records (blend keys `keys`, range 0..4, all referencing `animation`),
/// current clip record 0 and count byte +0x74, as clip setup leaves it.
pub(crate) fn make_resident(store: &mut Store, id: NodeId, keys: &[u32], animation: u32) {
    let header = store.headers.get_mut(&id).expect("authored header");
    header.clips = Some(Storage::Heap(
        keys.iter().map(|_| Record::unwritten()).collect(),
    ));
    header.current_clip = ClipPointer::Record(0);
    header.bytes[0x74] = Some(keys.len() as u8);
    header.bytes[0x76] = Some(1);
    for (index, key) in keys.iter().enumerate() {
        header.bind_clip_file(index, ANIMATION_FILE).unwrap();
        header
            .clip_write(index, 4, &animation.to_be_bytes())
            .unwrap();
        header
            .clip_write(index, 8, &u32::MAX.to_be_bytes())
            .unwrap();
        header
            .clip_write(index, 0x10, &u32::MAX.to_be_bytes())
            .unwrap();
        header.clip_write(index, 0x14, &key.to_be_bytes()).unwrap();
        header.clip_write(index, 0x18, &0i16.to_be_bytes()).unwrap();
        header.clip_write(index, 0x1a, &4i16.to_be_bytes()).unwrap();
    }
    if !header.initializer_returned() {
        header.stage = HeaderStage::ReturnedInitialized;
    }
}
/// Authored word store on a header (test only).
pub(crate) fn store_word(store: &mut Store, id: NodeId, at: usize, bits: Option<u32>) {
    let header = store.headers.get_mut(&id).expect("authored header");
    match bits {
        Some(bits) => header.w(at, bits),
        None => header.bytes[at..at + 4].fill(None),
    }
}
pub(crate) fn store_byte(store: &mut Store, id: NodeId, at: usize, byte: Option<u8>) {
    store.headers.get_mut(&id).expect("authored header").bytes[at] = byte;
}

/// Resident synthetic animation and same-pair skin. Every call is logged.
pub(crate) struct Clips {
    pub facts: AnimationFacts,
    pub payload: Vec<u8>,
    pub vectors: SkinVectors,
    pub wrapper: Residency,
    pub binding: Option<position::Binding>,
    pub body: position::Body,
    pub skins: Vec<Read<Option<SkinVectors>>>,
    pub fail: Option<&'static str>,
    pub log: Vec<&'static str>,
}
impl Clips {
    /// `bones` rotation channels, packed root translation only, value `v`.
    pub(crate) fn resident(bones: u8, value: f32) -> Self {
        let layout = fixtures::layout(bones, [1, 0, 0, 0]);
        Self {
            facts: AnimationFacts {
                frames: layout.frame_count,
                word10: 0,
                self_index: 0,
                partner_wrapper: u32::MAX,
                partner_reference: u32::MAX,
                skin_reference: u32::MAX,
                rotation_count: bones,
                translation_mask: layout.translation_mask,
                auxiliary_count: 0,
                auxiliary_word: 0,
                root_bias_bits: [0x3f00_0000, 0, 0],
            },
            payload: fixtures::constant_payload(layout, value),
            vectors: SkinVectors {
                key: SkinKey {
                    file: SKIN.file,
                    skin: SKIN.reference,
                },
                vectors: (0..bones)
                    .map(|i| [(f32::from(i) + 2.0).to_bits(), 0, 0, 0x3f80_0000])
                    .collect(),
                auxiliary_count: 0,
            },
            wrapper: Residency::Resident,
            binding: Some(position::Binding { directory_index: 9 }),
            body: position::Body::Resident,
            skins: Vec::new(),
            fail: None,
            log: Vec::new(),
        }
    }
    fn read(&mut self, name: &'static str) -> Result<()> {
        anyhow::ensure!(
            self.fail != Some(name),
            "authored provider failure at {name}"
        );
        self.log.push(name);
        Ok(())
    }
}
impl ClipSource for Clips {
    fn budget(&self) -> Budget {
        Budget {
            frame: fixtures::budget(),
            keys: 64,
            bones: 128,
        }
    }
    fn wrapper(&mut self, _: u32) -> Result<Residency> {
        self.read("wrapper")?;
        Ok(self.wrapper)
    }
    fn generation(&mut self, _: u32) -> Result<Option<u32>> {
        self.read("generation")?;
        Ok(Some(5))
    }
    fn resolve(&mut self, file: u32, _: u32) -> Result<Option<position::Binding>> {
        anyhow::ensure!(file == ANIMATION_FILE, "authored animation file differs");
        self.read("resolve")?;
        Ok(self.binding)
    }
    fn body(&mut self, _: u32, _: position::Binding) -> Result<position::Body> {
        self.read("body")?;
        Ok(self.body)
    }
    fn animation(&mut self, _: u32, _: position::Binding) -> Result<AnimationFacts> {
        self.read("animation")?;
        Ok(self.facts)
    }
    fn payload(&mut self, _: u32, _: position::Binding) -> Result<&[u8]> {
        self.read("payload")?;
        Ok(&self.payload)
    }
    fn skin(&mut self, pair: SkinPair) -> Result<Read<Option<SkinVectors>>> {
        anyhow::ensure!(pair == SKIN, "authored skin pair differs");
        self.read("skin")?;
        Ok(if self.skins.is_empty() {
            Read::Known(Some(self.vectors.clone()))
        } else {
            self.skins.remove(0)
        })
    }
}
