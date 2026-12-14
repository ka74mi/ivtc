use std::fs;
use std::path::Path;

use ivtc_core::decision::passthrough;
use ivtc_core::detector::detect;
use ivtc_core::eval::{PhaseLock, Report, evaluate};
use ivtc_core::features::FrameFeatures;
use ivtc_core::features_csv::parse;
use ivtc_core::synth::{Cadence, FrameTruth, Motion, Segment, truth};

const THRESHOLD: f64 = 0.6;
const TWO_FRAME_MOUTH_SEGMENT: usize = 4;

const SEGMENTS: [(usize, bool, &[u32]); 6] = [
    (150, true, &[3, 3]),
    (150, true, &[3, 6, 3, 3, 9, 3, 3, 6]),
    (150, true, &[6, 6, 3, 3, 3, 3, 12, 6]),
    (120, false, &[3, 3]),
    (150, true, &[2, 2]),
    (150, true, &[3, 3, 3, 3, 3, 3, 3, 21]),
];

fn v3_script() -> Vec<Segment> {
    SEGMENTS
        .iter()
        .enumerate()
        .map(|(index, &(frames, three_two, runs))| Segment {
            cadence: if three_two {
                Cadence::ThreeTwo { phase: 0 }
            } else {
                Cadence::TwoTwo
            },
            motion: Motion::Mouth { runs },
            scene: index as u32,
            start: 0,
            frames,
        })
        .collect()
}

fn load_features() -> Vec<FrameFeatures> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/test_mouth_v3.csv");
    parse(&fs::read_to_string(path).unwrap()).unwrap()
}

fn combed_per_segment(truth: &[FrameTruth]) -> Vec<usize> {
    let mut counts = vec![0; SEGMENTS.len()];
    for t in truth.iter().filter(|t| !t.first.same_picture(&t.second)) {
        counts[t.segment] += 1;
    }
    counts
}

#[test]
fn script_and_csv_have_the_same_frame_count() {
    assert_eq!(truth(&v3_script()).unwrap().len(), load_features().len());
}

#[test]
fn combed_frames_per_segment_match_the_documented_table() {
    assert_eq!(
        combed_per_segment(&truth(&v3_script()).unwrap()),
        [20, 13, 11, 0, 30, 12]
    );
}

#[test]
fn combing_in_the_csv_matches_the_truth_for_both_candidates() {
    let truth = truth(&v3_script()).unwrap();
    let features = load_features();
    for (i, f) in features.iter().enumerate() {
        let current_combed = !truth[i].first.same_picture(&truth[i].second);
        assert_eq!(
            f.comb_c.max_block > THRESHOLD,
            current_combed,
            "comb_c, frame {i}"
        );
        if i > 0 {
            let previous_combed = !truth[i - 1].second.same_picture(&truth[i].first);
            assert_eq!(
                f.comb_p.unwrap().max_block > THRESHOLD,
                previous_combed,
                "comb_p, frame {i}"
            );
        }
    }
}

#[test]
fn doing_nothing_scores_the_baseline() {
    let truth = truth(&v3_script()).unwrap();
    let report = evaluate(&truth, &passthrough(&load_features())).unwrap();
    let unlocked = |segment| PhaseLock {
        segment,
        frames: None,
    };
    assert_eq!(
        report,
        Report {
            frames: 870,
            kept: 870,
            weave_mismatches: 300,
            combed_kept: 86,
            orphan_frames: 0,
            duplicate_outputs: 150,
            lost_sources: 0,
            phase_locks: [0, 1, 2, 4, 5].map(unlocked).to_vec(),
        }
    );
}

fn without_two_frame_mouth<T: Clone>(truth: &[FrameTruth], items: &[T]) -> Vec<T> {
    truth
        .iter()
        .zip(items)
        .filter(|(t, _)| t.segment != TWO_FRAME_MOUTH_SEGMENT)
        .map(|(_, item)| item.clone())
        .collect()
}

#[test]
fn baseline_without_the_two_frame_mouth_segment() {
    let truth = truth(&v3_script()).unwrap();
    let decisions = passthrough(&load_features());
    let report = evaluate(
        &without_two_frame_mouth(&truth, &truth),
        &without_two_frame_mouth(&truth, &decisions),
    )
    .unwrap();
    let unlocked = |segment| PhaseLock {
        segment,
        frames: None,
    };
    assert_eq!(
        report,
        Report {
            frames: 720,
            kept: 720,
            weave_mismatches: 240,
            combed_kept: 56,
            orphan_frames: 0,
            duplicate_outputs: 120,
            lost_sources: 0,
            phase_locks: [0, 1, 2, 5].map(unlocked).to_vec(),
        }
    );
}

#[test]
fn detector_meets_the_acceptance_criteria() {
    let truth = truth(&v3_script()).unwrap();
    let decisions = detect(&load_features());
    assert_eq!(evaluate(&truth, &decisions).unwrap().lost_sources, 0);
    let report = evaluate(
        &without_two_frame_mouth(&truth, &truth),
        &without_two_frame_mouth(&truth, &decisions),
    )
    .unwrap();
    assert!(report.combed_kept <= 13, "{report:?}");
    assert!(report.duplicate_outputs <= 20, "{report:?}");
    assert!(
        report
            .phase_locks
            .iter()
            .all(|l| l.frames.is_some_and(|n| n <= 26)),
        "{report:?}"
    );
}
