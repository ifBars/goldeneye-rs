use super::*;

const BUDGET: Budget = Budget {
    nodes: 8,
    associations: 8,
};
const VISUAL: Node = Node {
    file: 0x010a_0053,
    site: Site::PlayerVisual,
};

#[test]
fn release_without_a_node_is_the_diagnostic_return_and_mutates_nothing_else() {
    let mut m = Manager::from_boot(BUDGET);
    m.bind_level(7, &[VISUAL]).unwrap();
    for key in [0x0400_2cdf, 0x0400_2cdf] {
        assert_eq!(
            m.release_object(7, PLAYER_FILE, key).unwrap(),
            Step::Done(Release::FileNotLoaded)
        );
    }
    assert_eq!(m.not_loaded_releases(), 2);
    assert_eq!(m.nodes(), &[VISUAL]);
    assert!(m.associations().is_empty());
}

#[test]
fn release_of_a_registered_file_stays_pending() {
    let mut m = Manager::from_boot(BUDGET);
    let node = Node {
        file: PLAYER_FILE,
        site: Site::PostTriggerObject { ordinal: 1 },
    };
    m.bind_level(3, &[node]).unwrap();
    assert_eq!(
        m.release_object(3, PLAYER_FILE, 0x0400_0001).unwrap(),
        Step::Pending(REGISTERED_RELEASE_DEPENDENCY)
    );
    assert_eq!(m.not_loaded_releases(), 0);
}

#[test]
fn operations_require_the_current_level_bind() {
    let mut m = Manager::from_boot(BUDGET);
    assert!(m.release_object(1, PLAYER_FILE, 0).is_err());
    assert!(m.associate(1, PLAYER_FILE, Some(0x0800_0000)).is_err());
    m.bind_level(1, &[]).unwrap();
    assert!(m.release_object(2, PLAYER_FILE, 0).is_err());
    assert!(m.bind_level(0, &[]).is_err());
}

#[test]
fn get_file_reuses_a_node_and_a_repeated_bind_must_match() {
    let mut m = Manager::from_boot(BUDGET);
    let first = Node {
        file: 0x0109_0013,
        site: Site::PostTriggerObject { ordinal: 0 },
    };
    let again = Node {
        file: 0x0109_0013,
        site: Site::PostTriggerObject { ordinal: 1 },
    };
    m.bind_level(4, &[first, again, VISUAL]).unwrap();
    assert_eq!(m.nodes(), &[first, VISUAL]);
    m.bind_level(4, &[first, again, VISUAL]).unwrap();
    assert_eq!(m.level_binds(), 1);
    assert!(m.bind_level(4, &[first]).is_err());
    let bad = Node {
        file: 0x8100_0000,
        site: Site::PlayerVisual,
    };
    assert!(m.bind_level(5, &[bad]).is_err());
}

#[test]
fn level_bind_clears_nodes_but_keeps_associations_in_append_order() {
    let mut m = Manager::from_boot(BUDGET);
    m.bind_level(1, &[VISUAL]).unwrap();
    assert_eq!(
        m.associate(1, PLAYER_FILE, Some(0x0800_0002)).unwrap(),
        Some(0)
    );
    assert_eq!(m.associate(1, PLAYER_FILE, None).unwrap(), None);
    // Duplicate selections still append distinct records.
    assert_eq!(
        m.associate(1, PLAYER_FILE, Some(0x0800_0002)).unwrap(),
        Some(1)
    );
    m.bind_level(2, &[]).unwrap();
    assert!(m.nodes().is_empty());
    assert_eq!(m.level_binds(), 2);
    assert_eq!(
        m.associations(),
        &[Association {
            file: PLAYER_FILE,
            section_key: 0x0800_0002
        }; 2]
    );
    assert_eq!(m.absent_associations(), 1);
}

#[test]
fn storage_budgets_fail_instead_of_dropping_records() {
    let mut m = Manager::from_boot(Budget {
        nodes: 1,
        associations: 1,
    });
    let other = Node {
        file: 0x0109_0013,
        site: Site::PlayerVisual,
    };
    assert!(m.bind_level(1, &[VISUAL, other]).is_err());
    m.bind_level(1, &[VISUAL]).unwrap();
    m.associate(1, PLAYER_FILE, Some(1)).unwrap();
    assert!(m.associate(1, PLAYER_FILE, Some(2)).is_err());
    assert_eq!(m.associations().len(), 1);
}
