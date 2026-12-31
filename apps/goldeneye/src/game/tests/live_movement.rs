use super::*;

/// As in the original's levels: two maps cover the same place, and the later
/// one, which the walls come from, has no edges.
#[test]
fn an_edge_is_found_when_only_the_first_of_two_overlapping_maps_has_it() {
    let line = |z| EdgeLine {
        flags_raw: 0,
        kind_raw: 0x05,
        points: vec![[-2., 1., z], [2., 1., z]],
    };
    let first = Ok(vec![line(1.), line(1.1)]);
    let unreadable = Err(anyhow::anyhow!("authored"));
    let edges = edges([first, Ok(Vec::new()), unreadable].into_iter());
    assert_eq!(edges.len(), 2);
    let floor = |_, way: [f32; 3], _| (way[1] < 0.).then_some(1.3);
    assert!(Vault::start(&edges, [0.; 3], 0., floor).is_some());
}
