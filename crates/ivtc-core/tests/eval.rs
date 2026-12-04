use ivtc_core::decision::{CADENCE_PERIOD, Decision, Weave};
use ivtc_core::eval::{EvalError, PhaseLock, Report, evaluate};
use ivtc_core::features::FieldOrder;
use ivtc_core::nv12::Nv12Layout;
use ivtc_core::synth::{Cadence, FrameTruth, Motion, Segment, generate};

fn truth_of(script: &[Segment]) -> Vec<FrameTruth> {
    let layout = Nv12Layout::packed(32, 32).unwrap();
    generate(&layout, FieldOrder::TopFirst, script)
        .unwrap()
        .iter()
        .map(|f| f.truth)
        .collect()
}

fn three_two(motion: Motion, frames: usize) -> Vec<FrameTruth> {
    truth_of(&[Segment {
        cadence: Cadence::ThreeTwo { phase: 0 },
        motion,
        scene: 1,
        start: 0,
        frames,
    }])
}

fn pan() -> Motion {
    Motion::Pan { speed: 4 }
}

fn oracle(truth: &[FrameTruth]) -> Vec<Decision> {
    truth
        .iter()
        .map(|t| Decision {
            weave: t.weave,
            drop: t.expected_drop,
            phase: t.phase,
        })
        .collect()
}

fn do_nothing(truth: &[FrameTruth]) -> Vec<Decision> {
    truth
        .iter()
        .map(|_| Decision {
            weave: Weave::Current,
            drop: false,
            phase: None,
        })
        .collect()
}

#[test]
fn the_oracle_scores_perfectly() {
    let truth = three_two(pan(), 20);
    let report = evaluate(&truth, &oracle(&truth)).unwrap();
    assert_eq!(
        report,
        Report {
            frames: 20,
            kept: 16,
            weave_mismatches: 0,
            combed_kept: 0,
            orphan_frames: 0,
            duplicate_outputs: 0,
            lost_sources: 0,
            phase_locks: vec![PhaseLock {
                segment: 0,
                frames: Some(0)
            }],
        }
    );
}

#[test]
fn doing_nothing_leaves_combing_and_duplicates() {
    let truth = three_two(pan(), 20);
    let report = evaluate(&truth, &do_nothing(&truth)).unwrap();
    assert_eq!(report.kept, 20);
    assert_eq!(report.weave_mismatches, 8);
    assert_eq!(report.combed_kept, 8);
    assert_eq!(report.duplicate_outputs, 4);
    assert_eq!(report.lost_sources, 0);
    assert_eq!(
        report.phase_locks,
        [PhaseLock {
            segment: 0,
            frames: None
        }]
    );
}

#[test]
fn a_wrong_weave_on_still_content_is_a_mismatch_but_not_visible() {
    let truth = three_two(Motion::Still, 20);
    let report = evaluate(&truth, &do_nothing(&truth)).unwrap();
    assert_eq!(report.weave_mismatches, 8);
    assert_eq!(report.combed_kept, 0);
}

#[test]
fn dropping_a_frame_that_carries_a_source_loses_it() {
    let truth = three_two(pan(), 20);
    let decisions: Vec<_> = oracle(&truth)
        .into_iter()
        .zip(&truth)
        .map(|(d, t)| Decision {
            drop: d.drop || t.phase == Some(4),
            ..d
        })
        .collect();
    let report = evaluate(&truth, &decisions).unwrap();
    assert_eq!(report.lost_sources, 4);
    assert_eq!(report.duplicate_outputs, 0);
    assert_eq!(report.kept, 12);
}

#[test]
fn phase_lock_counts_frames_until_the_estimate_stays_correct() {
    let truth = three_two(pan(), 20);
    let wrong = |p: Option<u8>| p.map(|p| (p + 1) % CADENCE_PERIOD);

    let mut late = oracle(&truth);
    for d in &mut late[..3] {
        d.phase = wrong(d.phase);
    }
    let locks = evaluate(&truth, &late).unwrap().phase_locks;
    assert_eq!(locks[0].frames, Some(3));

    let mut slipped = oracle(&truth);
    let last = slipped.len() - 1;
    slipped[last].phase = wrong(slipped[last].phase);
    let locks = evaluate(&truth, &slipped).unwrap().phase_locks;
    assert_eq!(locks[0].frames, None);
}

#[test]
fn orphans_are_counted_but_not_scored() {
    let truth = truth_of(&[
        Segment {
            cadence: Cadence::ThreeTwo { phase: 0 },
            motion: pan(),
            scene: 1,
            start: 0,
            frames: 10,
        },
        Segment {
            cadence: Cadence::ThreeTwo { phase: 3 },
            motion: pan(),
            scene: 2,
            start: 0,
            frames: 10,
        },
    ]);
    let report = evaluate(&truth, &oracle(&truth)).unwrap();
    assert_eq!(report.orphan_frames, 1);
    assert_eq!(report.weave_mismatches, 0);
    assert_eq!(report.combed_kept, 0);
    assert_eq!(report.lost_sources, 0);
    assert_eq!(
        report.phase_locks,
        [
            PhaseLock {
                segment: 0,
                frames: Some(0)
            },
            PhaseLock {
                segment: 1,
                frames: Some(0)
            },
        ]
    );
}

#[test]
fn two_two_segments_have_no_phase_to_lock() {
    let truth = truth_of(&[Segment {
        cadence: Cadence::TwoTwo,
        motion: pan(),
        scene: 1,
        start: 0,
        frames: 8,
    }]);
    let report = evaluate(&truth, &oracle(&truth)).unwrap();
    assert!(report.phase_locks.is_empty());
    assert_eq!(report.kept, 8);
}

#[test]
fn rejects_mismatched_lengths() {
    let truth = three_two(pan(), 10);
    assert_eq!(
        evaluate(&truth, &do_nothing(&truth[..9])),
        Err(EvalError::LengthMismatch)
    );
}
