use crate::mission::triggers::runtime::{Graph, KindSeed, Link, NodeSeed, state};
use crate::mission::triggers::*;

use super::registry::{FactoryProbe, budget, common, finish, map, row};

fn generic_row(ordinal: usize) -> RowInput {
    let mut row = row(ordinal);
    row.descriptor.native_type_index = 0;
    row.descriptor.class = 0x1e00_0001;
    row.descriptor.subtype = 0x1f00_0001;
    row
}

fn be_row(ordinal: usize) -> RowInput {
    let mut row = row(ordinal);
    row.descriptor.native_type_index = 89;
    row.descriptor.class = 0x1e00_0004;
    row.descriptor.subtype = 0x1f00_00be;
    row
}

#[test]
fn registered_generic_and_common_be_seed_runtime_nodes_with_derived_values_only() {
    let mut registry = Registry::new(budget());
    registry.begin_map(map(1), 3, None).unwrap();
    let mut factory = FactoryProbe::default();
    let mut generic = common(0);
    generic.header_flags_raw = 0x31;
    generic.reference_ordinals[2] = 2;
    generic.numeric[15] = 0x4108_0022;
    registry
        .visit(generic_row(0), || Ok(generic), &mut factory)
        .unwrap();
    let mut disabled = be_row(1);
    disabled.descriptor.enable_byte_raw = 0;
    registry
        .visit(disabled, || panic!("disabled payload"), &mut factory)
        .unwrap();
    let mut hint = common(0x4700_0011);
    hint.header_flags_raw = 0x201;
    registry
        .visit(be_row(2), || Ok(hint), &mut factory)
        .unwrap();
    finish(&mut registry);

    let seeds: Vec<_> = registry
        .objects()
        .iter()
        .map(|object| NodeSeed::from_trigger(object).unwrap())
        .collect();
    assert_eq!(seeds.len(), 2);
    let generic = &seeds[0];
    assert_eq!(generic.kind, TriggerKind::Generic);
    assert_eq!(generic.factory_status, FactoryStatus::Status1);
    assert_eq!(generic.header, 0x31);
    assert_eq!(generic.numeric[15], 0x4108_0022);
    // Zero radius derives radius² MAX; no resource leaves the mode bytes zero.
    assert_eq!(generic.radius_squared_bits, Some(f32::MAX.to_bits()));
    assert_eq!(
        generic.kind_seed,
        KindSeed::Generic {
            radius_bits: 0,
            resource: 0
        }
    );
    assert_eq!((generic.mode_byte, generic.variant_byte), (0, 0));
    assert_eq!(generic.links[2], Link::Trigger(seeds[1].id));
    assert_eq!(generic.links[0], Link::Null);

    let hint = &seeds[1];
    assert_eq!(hint.kind, TriggerKind::CommonBe);
    assert_eq!(hint.radius_squared_bits, None, "not derived for CommonBe");
    assert_eq!(hint.kind_seed, KindSeed::Common);
    assert_eq!(hint.numeric[0], 0x4700_0011);
    assert_eq!(hint.zone, 0x1234);

    let graph = Graph::new(seeds).unwrap();
    assert!(
        graph
            .nodes()
            .iter()
            .all(|node| node.state() & state::ACTIVE == 0)
    );
}

#[test]
fn unfixed_references_are_not_seeded_as_null() {
    let mut registry = Registry::new(budget());
    registry.begin_map(map(1), 1, None).unwrap();
    let mut factory = FactoryProbe::default();
    registry
        .visit(generic_row(0), || Ok(common(0)), &mut factory)
        .unwrap();
    assert!(NodeSeed::from_trigger(&registry.objects()[0]).is_err());
}

#[test]
fn handler_kinds_seed_the_radius_their_constructor_derived() {
    let mut registry = Registry::new(budget());
    registry.begin_map(map(1), 2, None).unwrap();
    let mut factory = FactoryProbe::default();
    let mut exit = row(0);
    exit.descriptor.class = 0x1e00_0004;
    exit.descriptor.subtype = 0x1f00_001b;
    let mut source = common(30);
    source.header_flags_raw = 1;
    registry.visit(exit, || Ok(source), &mut factory).unwrap();
    let mut marker = row(1);
    marker.descriptor.class = 0x1e00_0004;
    marker.descriptor.subtype = 0x1f00_00a3;
    registry
        .visit(marker, || Ok(common(0)), &mut factory)
        .unwrap();
    finish(&mut registry);

    let seeds: Vec<_> = registry
        .objects()
        .iter()
        .map(|object| NodeSeed::from_trigger(object).unwrap())
        .collect();
    assert_eq!(seeds[0].kind, TriggerKind::Radius1b);
    let radius = 30.0f32 * f32::from_bits(0x3dcc_cccd);
    assert_eq!(
        seeds[0].radius_squared_bits,
        Some((radius * radius).to_bits())
    );
    assert_eq!(seeds[1].kind, TriggerKind::A3);
    assert_eq!(seeds[1].radius_squared_bits, Some(f32::MAX.to_bits()));
    assert!(!seeds[0].shape_attached);
}
