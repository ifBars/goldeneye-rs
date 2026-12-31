use super::registry::{FactoryProbe, budget, common, finish, map, row};
use crate::mission::triggers::{Reference, Registry, Unsupported};

#[test]
fn catalog_ready_requires_actual_rebuild_even_for_empty_maps_and_resets_on_begin_map() {
    let mut empty = Registry::new(budget());
    empty.begin_map(map(1), 0, None).unwrap();
    finish(&mut empty);
    assert!(empty.is_complete());
    assert!(empty.catalog().is_empty());
    assert!(!empty.catalog_ready());
    empty.rebuild_catalog().unwrap();
    assert!(empty.catalog_ready());
    assert!(empty.catalog().is_empty());
    empty.begin_map(map(2), 0, None).unwrap();
    assert!(!empty.catalog_ready());
    finish(&mut empty);
    assert!(empty.is_complete());
    assert!(!empty.catalog_ready());
    empty.rebuild_catalog().unwrap();
    assert!(empty.catalog_ready());

    let mut registry = Registry::new(budget());
    registry.begin_map(map(1), 1, None).unwrap();
    registry
        .visit(row(0), || Ok(common(7)), &mut FactoryProbe::default())
        .unwrap();
    finish(&mut registry);
    assert!(registry.is_complete());
    assert!(!registry.catalog_ready());
    registry.rebuild_catalog().unwrap();
    assert!(registry.catalog_ready());
    assert_eq!(registry.catalog().len(), 1);
    registry.begin_map(map(2), 0, None).unwrap();
    assert!(!registry.catalog_ready());
    finish(&mut registry);
    assert!(registry.is_complete());
    assert!(!registry.catalog_ready());
    registry.rebuild_catalog().unwrap();
    assert!(registry.catalog_ready());
    assert_eq!(registry.catalog().len(), 1);
}

/// A start point and a row of an unknown kind, visited in order.
fn with_unknown_kind(registry: &mut Registry) {
    registry.begin_map(map(1), 2, None).unwrap();
    let mut linked = common(7);
    linked.reference_ordinals[0] = 1;
    registry
        .visit(row(0), || Ok(linked), &mut FactoryProbe::default())
        .unwrap();
    let native_type_index = 117;
    registry
        .mark_unsupported(1, Unsupported::Unclassified { native_type_index })
        .unwrap();
}

#[test]
fn accepted_gaps_let_a_level_run_without_inventing_their_triggers() {
    let mut strict = Registry::new(budget());
    with_unknown_kind(&mut strict);
    finish(&mut strict);
    assert!(!strict.is_usable());
    assert!(strict.rebuild_catalog().is_err());

    let mut registry = Registry::new(budget());
    registry.accept_gaps();
    with_unknown_kind(&mut registry);
    assert!(!registry.is_usable(), "its passes are unfinished");
    finish(&mut registry);
    assert!(registry.is_usable());
    assert!(!registry.is_complete());
    registry.rebuild_catalog().unwrap();
    assert!(registry.catalog_ready());
    assert_eq!(registry.objects().len(), 1);
    assert_eq!(
        registry.objects()[0].references()[0],
        Reference::Blocked { ordinal: 1 }
    );
    let gaps: Vec<_> = registry.gaps().map(|(map, row, _)| (map, row)).collect();
    assert_eq!(gaps, [(0, 1)]);
}
