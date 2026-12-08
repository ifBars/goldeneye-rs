use super::*;
use std::collections::BTreeMap;

/// Synthetic node table: node id -> (result byte, record per selector).
#[derive(Default)]
struct Nodes {
    table: BTreeMap<u32, (u8, BTreeMap<u32, RootSample>)>,
    calls: Vec<(u32, Vec<u32>, u32)>,
    leave_unwritten: bool,
}

impl NodeSampler<u32> for Nodes {
    fn sample(
        &mut self,
        node: &u32,
        request: &Request,
        out: &mut [Option<RootSample>],
    ) -> Result<u8> {
        self.calls
            .push((*node, request.selectors.clone(), request.flags));
        let (result, records) = &self.table[node];
        if *result != NO_SAMPLE && !self.leave_unwritten {
            for (slot, selector) in out.iter_mut().zip(&request.selectors) {
                *slot = Some(records[selector]);
            }
        }
        Ok(*result)
    }
}

fn sample(t: [f32; 4], q: [f32; 4]) -> RootSample {
    RootSample {
        translation: t,
        rotation: q,
    }
}

const IDENTITY_Q: [f32; 4] = [0., 0., 0., 1.];

fn header(head: Option<u32>, weight: f32) -> SlotHeader<u32> {
    SlotHeader {
        head,
        weight_bits: weight.to_bits(),
        mask_word0: 1,
    }
}

fn animator(active: u8, slots: [SlotHeader<u32>; 4]) -> Animator<u32> {
    Animator {
        active_count: active,
        slots,
        byte_135: 7,
        word_108_bits: 0.5f32.to_bits(),
        byte_8c: 0,
        scale: [2., 3., 4., 5.],
    }
}

fn walking_node(
    nodes: &mut Nodes,
    id: u32,
    current: RootSample,
    next: RootSample,
    previous: RootSample,
) {
    nodes.table.insert(
        id,
        (0, BTreeMap::from([(1, previous), (2, current), (3, next)])),
    );
}

#[test]
fn channel_three_subtracts_current_from_next() {
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        10,
        sample([1., 0., 2., 0.], IDENTITY_Q),
        sample([1.5, 0.25, 3., 0.], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
    );
    let (result, out) = sample_root_motion(&single(10), &mut nodes, 3, 3).unwrap();
    assert_eq!(result, 0);
    assert_eq!(out.translation, [0.5, 0.25, 1., 0.]);
    assert_eq!(out.rotation, IDENTITY_Q);
    assert_eq!(nodes.calls, vec![(10, vec![2, 3], 3)]);
}

fn single(head: u32) -> Animator<u32> {
    animator(
        1,
        [
            header(Some(head), 1.),
            header(None, 0.),
            header(None, 0.),
            header(None, 0.),
        ],
    )
}

#[test]
fn channel_four_uses_previous_pair_and_second_reference() {
    let half = std::f32::consts::FRAC_PI_4;
    let quarter_y = [0., half.sin(), 0., half.cos()];
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        4,
        sample([0., 0., 1., 0.], quarter_y),
        sample([9.; 4], IDENTITY_Q),
        sample([0.; 4], quarter_y),
    );
    let (_, out) = sample_root_motion(&single(4), &mut nodes, 4, FLAG_LOCAL_TRANSLATION).unwrap();
    assert_eq!(nodes.calls[0].1, vec![1, 2]);
    // World +Z through the inverse of a quarter turn about Y becomes -X.
    assert!((out.translation[0] + 1.).abs() < 1e-6, "{out:?}");
    assert!(out.translation[2].abs() < 1e-6);
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        4,
        sample([0.; 4], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
    );
    sample_root_motion(&single(4), &mut nodes, 5, 0).unwrap();
    assert_eq!(nodes.calls[0].2, FLAG_SHIFTED_SELECTOR);
}

#[test]
fn euler_difference_wraps_across_half_turn() {
    let yaw = |angle: f32| [0., (angle * 0.5).sin(), 0., (angle * 0.5).cos()];
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        1,
        sample([0.; 4], yaw(3.0)),
        sample([0.; 4], yaw(-3.0)),
        sample([0.; 4], IDENTITY_Q),
    );
    let (_, out) = sample_root_motion(&single(1), &mut nodes, 3, FLAG_EULER_DIFFERENCE).unwrap();
    let (_, euler) = locomotion_delta(&out);
    let expected = 2. * std::f32::consts::PI - 6.0;
    assert!((euler[1] - expected).abs() < 2e-5, "{euler:?}");
    assert!(euler[0].abs() < 1e-6 && euler[2].abs() < 1e-6);
}

#[test]
fn conjugate_product_without_euler_flag() {
    let yaw = |angle: f32| [0., (angle * 0.5).sin(), 0., (angle * 0.5).cos()];
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        1,
        sample([0.; 4], yaw(0.2)),
        sample([0.; 4], yaw(0.5)),
        sample([0.; 4], IDENTITY_Q),
    );
    let (_, out) = sample_root_motion(&single(1), &mut nodes, 3, 0).unwrap();
    let expected = yaw(0.3);
    for (got, want) in out.rotation.iter().zip(expected) {
        assert!((got - want).abs() < 1e-6, "{out:?}");
    }
}

#[test]
fn component_scale_needs_flag_and_byte() {
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        1,
        sample([0.; 4], IDENTITY_Q),
        sample([1.; 4], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
    );
    let mut a = single(1);
    let (_, out) = sample_root_motion(&a, &mut nodes, 3, FLAG_COMPONENT_SCALE).unwrap();
    assert_eq!(out.translation, [1.; 4]);
    a.byte_8c = 2;
    let (_, out) = sample_root_motion(&a, &mut nodes, 3, FLAG_COMPONENT_SCALE).unwrap();
    assert_eq!(out.translation, [2., 3., 4., 5.]);
}

#[test]
fn slot_gates_first_writer_and_weighted_blend() {
    let mut nodes = Nodes::default();
    nodes.table.insert(1, (NO_SAMPLE, BTreeMap::new()));
    walking_node(
        &mut nodes,
        2,
        sample([2.; 4], IDENTITY_Q),
        sample([4.; 4], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
    );
    walking_node(
        &mut nodes,
        3,
        sample([4.; 4], IDENTITY_Q),
        sample([8.; 4], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
    );
    walking_node(
        &mut nodes,
        9,
        sample([99.; 4], IDENTITY_Q),
        sample([99.; 4], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
    );
    let masked = SlotHeader {
        mask_word0: 0xfffe,
        ..header(Some(9), 1.)
    };
    let a = animator(
        4,
        [
            header(Some(1), 1.),
            header(Some(9), 0.0005),
            masked,
            header(Some(2), 1.),
        ],
    );
    let (result, out) = sample_slots(&a, &mut nodes, 3, &[2, 3]).unwrap();
    // Node 1 returned 8, so node 2 is still the direct first writer.
    assert_eq!(result, 0);
    assert_eq!(out[0].translation, [2.; 4]);
    assert_eq!(
        nodes.calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        vec![1, 2]
    );

    let a = animator(
        2,
        [
            header(Some(2), 1.),
            header(Some(3), 0.25),
            header(None, 0.),
            header(None, 0.),
        ],
    );
    let (_, out) = sample_slots(&a, &mut nodes, 3, &[2, 3]).unwrap();
    assert_eq!(out[0].translation, [2.5; 4]);
    assert_eq!(out[1].translation, [5.; 4]);

    let none = animator(
        1,
        [
            header(None, 1.),
            header(None, 0.),
            header(None, 0.),
            header(None, 0.),
        ],
    );
    let (result, out) = sample_slots(&none, &mut nodes, 3, &[2, 3]).unwrap();
    assert_eq!(result, NO_SAMPLE);
    assert_eq!(out, vec![RootSample::IDENTITY; 2]);
}

#[test]
fn unsupported_inputs_stay_errors() {
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        2,
        sample([2.; 4], IDENTITY_Q),
        sample([4.; 4], IDENTITY_Q),
        sample([0.; 4], IDENTITY_Q),
    );
    nodes.leave_unwritten = true;
    let a = animator(
        2,
        [
            header(Some(2), 1.),
            header(Some(2), 0.5),
            header(None, 0.),
            header(None, 0.),
        ],
    );
    assert!(sample_slots(&a, &mut nodes, 3, &[2, 3]).is_err());
    let mut wide = single(2);
    wide.active_count = 5;
    assert!(sample_slots(&wide, &mut nodes, 3, &[2, 3]).is_err());
}

#[test]
fn unknown_channel_returns_identity_and_no_sample() {
    let mut nodes = Nodes::default();
    let (result, out) = sample_root_motion(&single(1), &mut nodes, 7, 3).unwrap();
    assert_eq!(result, NO_SAMPLE);
    assert_eq!(out, RootSample::IDENTITY);
    assert!(nodes.calls.is_empty());
}

#[test]
fn single_channels_request_one_selector() {
    let mut nodes = Nodes::default();
    walking_node(
        &mut nodes,
        1,
        sample([2.; 4], IDENTITY_Q),
        sample([3.; 4], IDENTITY_Q),
        sample([1.; 4], IDENTITY_Q),
    );
    for (channel, selector, value) in [(0, 2, 2.), (1, 1, 1.), (2, 3, 3.)] {
        let (_, out) = sample_root_motion(&single(1), &mut nodes, channel, 0).unwrap();
        assert_eq!(out.translation, [value; 4]);
        let call = nodes.calls.last().unwrap();
        assert_eq!(call.1, vec![selector]);
        assert_eq!(call.2, FLAG_SINGLE_SAMPLE);
    }
}
