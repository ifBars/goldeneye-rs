use crate::hud::hints::*;

const TEXT: u32 = 0x4300_0101;

fn row(key: u32, flags: u32, next: u32) -> HintRow {
    HintRow {
        key,
        title_text_raw: 0x4300_0001,
        body_text_raw: [TEXT; HINT_BODY_TOKENS],
        picture_raw: 0x22,
        icon_raw: 0,
        next_hint_raw: next,
        flags_raw: flags,
    }
}

fn table(rows: &[HintRow]) -> HintTable {
    let mut table = HintTable::new();
    table.load(HintSource::Rows(rows));
    table
}

const OWNER: HintOwner = HintOwner::Present { mode_raw: 0 };

fn inputs(continue_requested: bool) -> UpdateInputs {
    UpdateInputs {
        owner: OWNER,
        variant: 0,
        continue_requested,
        highlight_available: false,
    }
}

#[test]
fn load_sorts_rejects_duplicates_and_never_reloads() {
    let mut table = HintTable::new();
    let rows = [
        row(0x4700_0003, 0, 0),
        row(0x4700_0001, 0, 0),
        row(0x4700_0003, 1, 0),
    ];
    assert_eq!(
        table.load(HintSource::Rows(&rows)),
        HintLoadOutcome::Loaded {
            inserted: 2,
            duplicates: 1
        }
    );
    assert_eq!(table.rows()[0].key, 0x4700_0001);
    assert_eq!(table.rows()[1].flags_raw, 0, "first arrival is kept");
    assert_eq!(
        table.diagnostics(),
        [HintDiagnostic::DuplicateKey(0x4700_0003)]
    );
    assert_eq!(
        table.load(HintSource::ResourceMissing),
        HintLoadOutcome::AlreadyLoaded
    );

    let mut empty = HintTable::new();
    assert_eq!(
        empty.load(HintSource::SheetMissing),
        HintLoadOutcome::SheetMissing
    );
    assert_eq!(
        empty.load(HintSource::ResourceMissing),
        HintLoadOutcome::ResourceMissing
    );
    assert_eq!(empty.find(0), None);
}

#[test]
fn show_requires_row_text_and_an_admitting_owner() {
    let blocking = row(0x4700_0001, 0, 0);
    let mut no_text = row(0x4700_0002, 1, 0);
    no_text.body_text_raw[3] = 0x4300_0000;
    let table = table(&[blocking, no_text]);
    let mut panel = HintPanel::new();
    panel.alpha = 0.4;
    assert_eq!(
        panel.show(&table, 0x4700_0009, 0, OWNER, 8).unwrap(),
        ShowOutcome::NotShown
    );
    assert_eq!(
        panel
            .show(&table, 0x4700_0001, 0, HintOwner::Absent, 8)
            .unwrap(),
        ShowOutcome::NotShown
    );
    let refused = HintOwner::Present { mode_raw: 5 };
    assert_eq!(
        panel.show(&table, 0x4700_0001, 0, refused, 8).unwrap(),
        ShowOutcome::NotShown
    );
    assert!(!panel.active);
    assert_eq!(
        panel.show(&table, 0x4700_0001, 0, OWNER, 8).unwrap(),
        ShowOutcome::Shown {
            row: 0,
            pause_requested: true
        }
    );
    assert!(panel.active && panel.blocking_active(&table));
    assert_eq!(panel.alpha, 0.4, "alpha continues from its current value");
    // A zero low halfword is not admitted; the row has no follow-up.
    assert_eq!(
        panel.show(&table, 0x4700_0002, 3, OWNER, 8).unwrap(),
        ShowOutcome::NotShown
    );
    assert!(panel.show(&table, 0x4700_0001, 20, OWNER, 8).is_err());
}

#[test]
fn rows_without_text_walk_their_follow_up_chain_with_a_budget() {
    let mut first = row(0x4700_0001, 1, 0x4700_0002);
    first.body_text_raw = [0; HINT_BODY_TOKENS];
    let mut second = row(0x4700_0002, 1, 0x4700_0003);
    second.body_text_raw = [u32::MAX; HINT_BODY_TOKENS];
    let third = row(0x4700_0003, 1, 0);
    let table = table(&[first, second, third]);
    let mut panel = HintPanel::new();
    assert_eq!(
        panel.show(&table, 0x4700_0001, 0, OWNER, 8).unwrap(),
        ShowOutcome::Shown {
            row: 2,
            pause_requested: false
        }
    );

    let mut looped = row(0x4700_0001, 1, 0x4700_0001);
    looped.body_text_raw = [0; HINT_BODY_TOKENS];
    let table = self::table(&[looped]);
    assert_eq!(
        HintPanel::new()
            .show(&table, 0x4700_0001, 0, OWNER, 16)
            .unwrap(),
        ShowOutcome::ChainBudgetExceeded
    );
}

#[test]
fn hide_matches_the_current_raw_key_only() {
    let table = table(&[row(0x4700_0001, 1, 0)]);
    let mut panel = HintPanel::new();
    assert!(!panel.hide(&table, 0x4700_0001));
    panel.show(&table, 0x4700_0001, 0, OWNER, 8).unwrap();
    assert!(
        !panel.blocking_active(&table),
        "compact rows are not blocking"
    );
    assert!(!panel.hide(&table, 0x4700_0002));
    assert!(panel.hide(&table, 0x4700_0001));
    assert!(!panel.active);
}

#[test]
fn animate_ramps_alpha_time_and_delayed_prompt() {
    let table = table(&[row(0x4700_0001, 0, 0)]);
    let mut panel = HintPanel::new();
    panel.show(&table, 0x4700_0001, 0, OWNER, 8).unwrap();
    panel.animate(0.25);
    assert_eq!((panel.alpha, panel.shown, panel.prompt), (0.5, 0.25, 0.));
    panel.animate(0.5);
    assert_eq!((panel.alpha, panel.shown, panel.prompt), (1., 0.75, 0.));
    panel.animate(0.25);
    assert_eq!((panel.shown, panel.prompt), (1., 0.5));
    panel.active = false;
    panel.animate(0.25);
    assert_eq!(panel.alpha, 0.5);
    panel.animate(1.);
    assert_eq!(panel.alpha, 0.);
}

#[test]
fn blocking_update_suppresses_elements_then_continue_restores_and_chains() {
    let mut first = row(0x4700_0001, 0, 0x4700_0002);
    first.icon_raw = 0x7c10_0003;
    first.flags_raw = 2;
    let table = table(&[first, row(0x4700_0002, 1, 0)]);
    let mut panel = HintPanel::new();
    panel.show(&table, 0x4700_0001, 0, OWNER, 8).unwrap();
    let mut elements = SuppressedElements {
        b98_visible: true,
        e264_visible: false,
    };

    // Before the fade starts nothing is captured, but the notice gate is set.
    let effects = panel
        .update(&table, inputs(true), &mut elements, 8)
        .unwrap();
    assert_eq!(effects, UpdateEffects::default());
    assert!(panel.notices_suppressed && elements.b98_visible);

    panel.animate(0.5);
    let effects = panel
        .update(
            &table,
            UpdateInputs {
                highlight_available: true,
                ..inputs(true)
            },
            &mut elements,
            8,
        )
        .unwrap();
    assert_eq!(effects.picture, Some(0x22));
    assert_eq!(effects.highlight, Some((0b100, true)));
    assert_eq!(
        effects.chained, None,
        "continue waits for more than one second"
    );
    assert_eq!(
        panel.work_flags,
        WORK_PICTURE_SET | WORK_SUPPRESSED | WORK_HIDDEN_B98
    );
    assert!(!elements.b98_visible);

    panel.animate(0.6);
    let effects = panel
        .update(&table, inputs(false), &mut elements, 8)
        .unwrap();
    assert_eq!(effects.picture, None, "picture is applied once per show");
    assert!(panel.active);

    let effects = panel
        .update(&table, inputs(true), &mut elements, 8)
        .unwrap();
    assert!(elements.b98_visible && !elements.e264_visible);
    assert_eq!(
        effects.chained,
        Some(ShowOutcome::Shown {
            row: 1,
            pause_requested: false
        })
    );
    assert!(effects.input_consumed && !effects.pause_released);
    assert!(panel.active && panel.row == Some(1));
}

#[test]
fn continue_without_follow_up_releases_and_owner_mode_five_cancels() {
    let table = table(&[row(0x4700_0001, 0, 0)]);
    let mut panel = HintPanel::new();
    let mut elements = SuppressedElements {
        b98_visible: false,
        e264_visible: false,
    };
    panel.show(&table, 0x4700_0001, 0, OWNER, 8).unwrap();
    panel.animate(1.5);
    let effects = panel
        .update(&table, inputs(true), &mut elements, 8)
        .unwrap();
    assert!(effects.pause_released && effects.input_consumed && !panel.active);
    assert_eq!(effects.chained, Some(ShowOutcome::NotShown));

    let effects = panel
        .update(&table, inputs(false), &mut elements, 8)
        .unwrap();
    assert!(!panel.notices_suppressed && !effects.pause_released);

    panel.show(&table, 0x4700_0001, 0, OWNER, 8).unwrap();
    let cancel = UpdateInputs {
        owner: HintOwner::Present { mode_raw: 5 },
        ..inputs(false)
    };
    let effects = panel.update(&table, cancel, &mut elements, 8).unwrap();
    assert!(effects.pause_released && !panel.active && panel.notices_suppressed);
}

#[test]
fn layout_selects_compact_or_full_requests_with_native_alpha_bytes() {
    let mut full = row(0x4700_0001, 0, 0);
    full.body_text_raw[4] = 0x4300_0444;
    let compact = row(0x4700_0002, 1, 0);
    let table = table(&[full, compact]);
    let mut panel = HintPanel::new();

    let hidden = layout(&panel, &table, 0, false).unwrap();
    assert!(hidden.texts.is_empty());
    assert_eq!(hidden.elements.len(), 3);
    assert!(
        hidden
            .elements
            .iter()
            .all(|e| e.visibility == Visibility::Hide)
    );

    panel.show(&table, 0x4700_0002, 0, OWNER, 8).unwrap();
    panel.animate(0.25);
    let frame = layout(&panel, &table, 0, false).unwrap();
    assert_eq!(frame.texts.len(), 1);
    assert_eq!(frame.texts[0].font, 0x0700_0030);
    assert_eq!(frame.texts[0].color, [0xff, 0xff, 0xff, 64]);
    assert_eq!(frame.texts[0].layout_raw, [2, 5]);
    let shown = frame.elements.last().unwrap();
    assert_eq!(shown.element, PanelElement::CompactBackdrop);
    assert_eq!(shown.alpha, Some(127));

    let mut panel = HintPanel::new();
    panel.show(&table, 0x4700_0001, 4, OWNER, 8).unwrap();
    panel.animate(0.5);
    panel.animate(0.3);
    let frame = layout(&panel, &table, 4, true).unwrap();
    let tokens: Vec<u32> = frame.texts.iter().map(|t| t.token).collect();
    assert_eq!(tokens, [0x4300_0001, 0x4300_0444, PROMPT_TEXT_TOKEN]);
    assert_eq!(frame.texts[0].font, 0x0700_002f);
    assert_eq!(frame.texts[1].color[3], 128);
    // Shown 0.8s: the prompt ramp started after 0.75s, giving 2 * 0.3.
    assert_eq!(frame.texts[2].color[3], 153);
    let picture = frame
        .elements
        .iter()
        .find(|e| e.element == PanelElement::Picture)
        .unwrap();
    assert_eq!(picture.position, Some([0.5, f32::from_bits(0x3e99_999a)]));
    assert_eq!(picture.flags_or, 0x101);
    let tail: Vec<_> = frame.elements[frame.elements.len() - 3..]
        .iter()
        .map(|e| e.visibility)
        .collect();
    assert_eq!(
        tail,
        [Visibility::Hide; 3],
        "final gate hides the backdrops"
    );
}
