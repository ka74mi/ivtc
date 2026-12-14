use std::fs;
use std::path::Path;

use ivtc_core::decision::passthrough;
use ivtc_core::detector::detect;
use ivtc_core::eval::{PhaseLock, Report, evaluate};
use ivtc_core::features::FrameFeatures;
use ivtc_core::features_csv::parse;
use ivtc_core::synth::{Cadence, FrameTruth, Motion, Segment, truth};

const THRESHOLD: f64 = 0.6;
const FIRST_FRAME: usize = 36;
const STILL_FRAMES: usize = 181;
const PAN_FRAMES: usize = 199;
const PAN_SEGMENT: usize = 1;
const WEAK_COMBING: [(usize, char); 3] = [(218, 'p'), (414, 'c'), (415, 'c')];

fn yukkuri_script() -> Vec<Segment> {
    vec![
        Segment {
            cadence: Cadence::ThreeTwo { phase: 4 },
            motion: Motion::Still,
            scene: 0,
            start: 1000,
            frames: STILL_FRAMES,
        },
        Segment {
            cadence: Cadence::ThreeTwo { phase: 0 },
            motion: Motion::Pan { speed: 4 },
            scene: 0,
            start: 0,
            frames: PAN_FRAMES,
        },
    ]
}

fn load_features() -> Vec<FrameFeatures> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/yukkuri.csv");
    let all = parse(&fs::read_to_string(path).unwrap()).unwrap();
    all[FIRST_FRAME..FIRST_FRAME + STILL_FRAMES + PAN_FRAMES].to_vec()
}

fn only_pan<T: Clone>(truth: &[FrameTruth], items: &[T]) -> Vec<T> {
    truth
        .iter()
        .zip(items)
        .filter(|(t, _)| t.segment == PAN_SEGMENT)
        .map(|(_, item)| item.clone())
        .collect()
}

fn unlocked(segment: usize) -> PhaseLock {
    PhaseLock {
        segment,
        frames: None,
    }
}

#[test]
fn script_and_csv_have_the_same_frame_count() {
    assert_eq!(
        truth(&yukkuri_script()).unwrap().len(),
        load_features().len()
    );
}

#[test]
fn combing_in_the_csv_matches_the_truth_except_for_weak_combing() {
    let truth = truth(&yukkuri_script()).unwrap();
    let features = load_features();
    let mut mismatches = Vec::new();
    for (i, f) in features.iter().enumerate() {
        let frame = FIRST_FRAME + i;
        let current_combed = !truth[i].first.same_picture(&truth[i].second);
        if (f.comb_c.max_block > THRESHOLD) != current_combed {
            mismatches.push((frame, 'c'));
        }
        if i > 0 {
            let previous_combed = !truth[i - 1].second.same_picture(&truth[i].first);
            if (f.comb_p.unwrap().max_block > THRESHOLD) != previous_combed {
                mismatches.push((frame, 'p'));
            }
        }
    }
    assert_eq!(mismatches, WEAK_COMBING);
}

#[test]
fn doing_nothing_scores_the_baseline() {
    let truth = truth(&yukkuri_script()).unwrap();
    let report = evaluate(&truth, &passthrough(&load_features())).unwrap();
    assert_eq!(
        report,
        Report {
            frames: 380,
            kept: 380,
            weave_mismatches: 152,
            combed_kept: 80,
            orphan_frames: 0,
            duplicate_outputs: 76,
            lost_sources: 0,
            phase_locks: vec![unlocked(0), unlocked(1)],
        }
    );
}

#[test]
fn doing_nothing_scores_the_baseline_of_the_scroll() {
    let truth = truth(&yukkuri_script()).unwrap();
    let decisions = passthrough(&load_features());
    let report = evaluate(&only_pan(&truth, &truth), &only_pan(&truth, &decisions)).unwrap();
    assert_eq!(
        report,
        Report {
            frames: 199,
            kept: 199,
            weave_mismatches: 80,
            combed_kept: 80,
            orphan_frames: 0,
            duplicate_outputs: 40,
            lost_sources: 0,
            phase_locks: vec![unlocked(PAN_SEGMENT)],
        }
    );
}

#[test]
fn detector_meets_the_acceptance_criteria() {
    let truth = truth(&yukkuri_script()).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/yukkuri.csv");
    let all = detect(&parse(&fs::read_to_string(path).unwrap()).unwrap());
    let decisions = &all[FIRST_FRAME..FIRST_FRAME + truth.len()];
    assert_eq!(evaluate(&truth, decisions).unwrap().lost_sources, 0);
    let report = evaluate(&only_pan(&truth, &truth), &only_pan(&truth, decisions)).unwrap();
    assert!(report.combed_kept <= 2, "{report:?}");
    assert!(report.duplicate_outputs <= 1, "{report:?}");
    assert!(report.weave_mismatches <= 2, "{report:?}");
    assert!(
        report
            .phase_locks
            .iter()
            .all(|l| l.frames.is_some_and(|n| n <= 5)),
        "{report:?}"
    );
}
