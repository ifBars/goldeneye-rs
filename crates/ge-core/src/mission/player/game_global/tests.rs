use super::*;

#[test]
fn slot_reference_is_typed_owner_epoch_and_index_only() {
    let owner = Owner::established(7, Provenance::HostReconstructed).unwrap();
    let slot = owner.settings_slot(0).unwrap();
    assert_eq!(slot.owner(), owner.id());
    assert_eq!((slot.epoch(), slot.slot()), (1, 0));
    owner.validate(slot).unwrap();
    let mut words = Vec::new();
    slot.visit_state_words(|w| words.push(w));
    assert_eq!(words, vec![0, 7, 0, 1, 0]);
    assert_eq!(owner.provenance(), Provenance::HostReconstructed);
}

#[test]
fn foreign_owner_and_out_of_table_slots_are_rejected() {
    let owner = Owner::established(1, Provenance::HostReconstructed).unwrap();
    let other = Owner::established(2, Provenance::HostReconstructed).unwrap();
    assert!(owner.validate(other.settings_slot(0).unwrap()).is_err());
    assert!(owner.settings_slot(SETTINGS_SLOTS).is_err());
    assert!(Owner::established(0, Provenance::SourceBootState15).is_err());
}
