use crate::frame::pacing::*;

const TPS: u64 = 6_000;

fn pacer(now: u64) -> Pacer {
    Pacer::new(TPS, SOURCE_LIMITS, 60.0, now).unwrap()
}

#[test]
fn constructor_rejects_unsupported_inputs() {
    assert_eq!(
        Pacer::new(0, SOURCE_LIMITS, 60.0, 0),
        Err(PacerError::ZeroTickRate)
    );
    let bad = Limits {
        min_rate: 61,
        max_rate: 60,
    };
    assert_eq!(
        Pacer::new(TPS, bad, 60.0, 0),
        Err(PacerError::InvalidLimits)
    );
    assert_eq!(
        Pacer::new(TPS, SOURCE_LIMITS, 0.0, 0),
        Err(PacerError::InvalidRate)
    );
    assert_eq!(pacer(0).period(), 100);
}

#[test]
fn frame_is_due_only_strictly_after_the_deadline() {
    let mut pacer = pacer(1_000);
    assert_eq!(
        pacer.begin(1_000),
        Begin {
            resync_rate: None,
            due: false
        }
    );
    assert!(pacer.begin(1_001).due);
}

#[test]
fn on_time_frames_raise_rate_to_the_maximum_and_advance_deadline_by_old_period() {
    let mut pacer = Pacer::new(TPS, SOURCE_LIMITS, 58.0, 0).unwrap();
    let period = pacer.period();
    assert!(pacer.begin(1).due);
    let adapt = pacer.adapt(2);
    assert!(!adapt.overran);
    assert_eq!(adapt.rate, 59.0);
    assert_eq!(pacer.deadline(), period);
    assert_eq!(adapt.period, period_for(TPS, 59.0).unwrap());
    pacer.adapt(pacer.deadline());
    assert_eq!(pacer.rate(), 60.0);
    pacer.adapt(pacer.deadline());
    assert_eq!(pacer.rate(), 60.0, "clamped to the maximum");
}

#[test]
fn overrun_lowers_rate_by_one_down_to_the_minimum() {
    let mut pacer = Pacer::new(TPS, SOURCE_LIMITS, 31.0, 0).unwrap();
    let period = pacer.period();
    assert!(pacer.begin(1).due);
    // Exactly deadline + period is not an overrun.
    assert!(!pacer.clone().adapt(period).overran);
    let adapt = pacer.adapt(period + 1);
    assert!(adapt.overran);
    assert_eq!(adapt.rate, 30.0);
    let next = pacer.deadline() + pacer.period() + 1;
    assert_eq!(pacer.adapt(next).rate, 30.0, "never below the minimum");
}

#[test]
fn falling_more_than_three_periods_behind_resyncs_at_the_minimum_rate() {
    let mut pacer = pacer(0);
    let period = pacer.period();
    let begin = pacer.begin(3 * period);
    assert_eq!(begin.resync_rate, None);
    assert!(begin.due);
    let mut pacer = self::pacer(0);
    let begin = pacer.begin(3 * period + 1);
    assert_eq!(begin.resync_rate, Some(30.0));
    // The resynchronized deadline is in the future, so no frame runs now.
    assert!(!begin.due);
    assert_eq!(pacer.deadline(), 3 * period + 1 + period);
    assert_eq!(pacer.rate(), 30.0);
}

#[test]
fn period_truncates_the_single_precision_quotient() {
    assert_eq!(period_for(1_000, 3.0), Some(333));
    assert_eq!(period_for(1_000, 0.0), None);
}
