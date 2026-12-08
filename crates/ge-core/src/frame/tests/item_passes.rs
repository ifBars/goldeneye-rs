use crate::frame::item_passes::*;

fn item(id: u8, class: HandlerClass) -> Item<u8> {
    Item {
        id,
        class,
        mask: 0,
        detached: false,
    }
}

#[test]
fn cut_scenes_update_before_ordinary_items_and_cameras_update_last() {
    use HandlerClass::*;
    let list = [
        item(1, Camera),
        item(2, Other),
        item(3, CutScene),
        item(4, Other),
    ];
    let plan = plan(&list, 0);
    assert_eq!(
        plan.updates,
        vec![
            (Pass::CutScene, 3),
            (Pass::Other, 2),
            (Pass::Other, 4),
            (Pass::Camera, 1)
        ]
    );
    assert_eq!(plan.order, vec![1, 2, 3, 4]);
    assert!(plan.complete());
}

#[test]
fn action_scene_items_move_to_head_in_reverse_visit_order() {
    use HandlerClass::*;
    let list = [
        item(1, Other),
        item(2, ActionScene),
        item(3, Other),
        item(4, ActionScene),
    ];
    let plan = plan(&list, 0);
    assert_eq!(plan.order, vec![4, 2, 1, 3]);
    let others: Vec<u8> = plan.updates.iter().map(|&(_, id)| id).collect();
    assert_eq!(others, vec![4, 2, 1, 3]);
}

#[test]
fn masked_or_detached_items_are_skipped() {
    use HandlerClass::*;
    let mut masked = item(1, Other);
    masked.mask = 0b10;
    let mut detached = item(2, Camera);
    detached.detached = true;
    let list = [masked, detached, item(3, Other)];
    assert_eq!(plan(&list, 0b10).updates, vec![(Pass::Other, 3)]);
    assert_eq!(
        plan(&list, 0b01).updates,
        vec![(Pass::Other, 1), (Pass::Other, 3)]
    );
}

#[test]
fn unresolved_class_is_reported_not_guessed() {
    use HandlerClass::*;
    let list = [item(1, Unresolved), item(2, Other)];
    let plan = plan(&list, 0);
    assert_eq!(plan.updates, vec![(Pass::Other, 2)]);
    assert_eq!(plan.unresolved, vec![1]);
    assert!(!plan.complete());
}
