use super::*;

/// Authored receiver boundary for dispatcher tests. The app integration test
/// covers construction/reset/basic initialization before this boundary.
pub(crate) fn owner(player: PlayerId, item: Option<ItemId>) -> Owner {
    let mut owner = Owner::new(player);
    owner.stage = Stage::VirtualBasicComplete;
    owner.item = item;
    owner.bindings.insert(0x4fc, Binding::EmbeddedInterface);
    owner
}

/// Authored post-constructor words for the publication cursor fixture.
impl Owner {
    pub(crate) fn publication_fixture(player: PlayerId, interface: Option<u32>) -> Self {
        let mut owner = owner(player, None);
        owner.w(0x998, u32::MAX);
        owner.bindings.insert(0x4e8, Binding::EmbeddedInterface);
        owner.w(0x4ec, 4);
        if let Some(word) = interface {
            owner.w(0x4f8, word);
        }
        owner
    }
}

impl Owner {
    pub(crate) fn publication_fixture_without_embedded_interface(player: PlayerId) -> Self {
        let mut owner = Self::publication_fixture(player, Some(0));
        owner.bindings.remove(&0x4e8);
        owner.words.remove(&0x4ec);
        owner
    }
}
