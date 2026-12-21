use std::fs;
use std::path::Path;

use ivtc_core::decision::passthrough;
use ivtc_core::detector::{Detector, LOOKAHEAD};
use ivtc_core::eval::{PhaseLock, Report, evaluate};
use ivtc_core::features::FrameFeatures;
use ivtc_core::features_csv::parse;
use ivtc_core::harness::detect;
use ivtc_core::synth::{Cadence, FrameTruth, Motion, Segment, truth};

const FRAMES: [usize; 10] = [301, 150, 150, 120, 151, 100, 100, 90, 100, 120];
const THREE_TWO: [bool; 10] = [
    true, true, true, false, true, true, true, false, true, false,
];
const STILL_SEGMENT: usize = 8;
const STILL_FRAMES: usize = 30;
const TRAILING_UNLOCKED_SEGMENTS: [usize; 2] = [6, 8];
const WINDOW_RADIUS: usize = 2;

fn v2_script() -> Vec<Segment> {
    FRAMES
        .iter()
        .zip(THREE_TWO)
        .enumerate()
        .map(|(index, (&frames, three_two))| Segment {
            cadence: if three_two {
                Cadence::ThreeTwo { phase: 0 }
            } else {
                Cadence::TwoTwo
            },
            motion: Motion::Pan { speed: 4 },
            scene: index as u32,
            start: 0,
            frames,
        })
        .collect()
}

fn load_features() -> Vec<FrameFeatures> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/mixed-cadence-v2.csv");
    parse(&fs::read_to_string(path).unwrap()).unwrap()
}

fn offsets_in_segment(truth: &[FrameTruth]) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(truth.len());
    for (i, t) in truth.iter().enumerate() {
        let continues = i > 0 && truth[i - 1].segment == t.segment;
        offsets.push(if continues { offsets[i - 1] + 1 } else { 0 });
    }
    offsets
}

#[test]
fn script_and_csv_have_the_same_frame_count() {
    assert_eq!(truth(&v2_script()).unwrap().len(), load_features().len());
}

#[test]
fn phase_two_frames_have_the_smallest_sad_fs_in_their_window() {
    let truth = truth(&v2_script()).unwrap();
    let features = load_features();
    let offsets = offsets_in_segment(&truth);

    let mut checked = 0;
    for (i, t) in truth.iter().enumerate() {
        let in_still = t.segment == STILL_SEGMENT && offsets[i] < STILL_FRAMES;
        let has_window = i >= WINDOW_RADIUS
            && i + WINDOW_RADIUS < truth.len()
            && truth[i - WINDOW_RADIUS].segment == t.segment
            && truth[i + WINDOW_RADIUS].segment == t.segment;
        if t.phase != Some(2) || in_still || !has_window {
            continue;
        }
        let sad_fs = |j: usize| features[j].sad_fs.unwrap_or(f64::INFINITY);
        let smallest = (i - WINDOW_RADIUS..=i + WINDOW_RADIUS)
            .min_by(|&a, &b| sad_fs(a).total_cmp(&sad_fs(b)))
            .unwrap();
        assert_eq!(smallest, i, "frame {i}");
        checked += 1;
    }
    assert!(checked > 200);
}

#[test]
fn doing_nothing_scores_the_baseline() {
    let truth = truth(&v2_script()).unwrap();
    let report = evaluate(&truth, &passthrough(&load_features())).unwrap();
    let unlocked = |segment| PhaseLock {
        segment,
        frames: None,
    };
    assert_eq!(
        report,
        Report {
            frames: 1382,
            kept: 1382,
            weave_mismatches: 420,
            combed_kept: 420,
            orphan_frames: 0,
            duplicate_outputs: 210,
            lost_sources: 0,
            phase_locks: [0, 1, 2, 4, 5, 6, 8].map(unlocked).to_vec(),
        }
    );
}

#[test]
fn detector_meets_the_acceptance_criteria() {
    let truth = truth(&v2_script()).unwrap();
    let report = evaluate(&truth, &detect(&load_features())).unwrap();
    assert_eq!(report.lost_sources, 0, "{report:?}");
    assert!(report.combed_kept <= 14, "{report:?}");
    assert!(report.weave_mismatches <= 14, "{report:?}");
    assert!(report.duplicate_outputs <= 7, "{report:?}");
    for lock in &report.phase_locks {
        if TRAILING_UNLOCKED_SEGMENTS.contains(&lock.segment) {
            assert_eq!(lock.frames, None, "{report:?}");
        } else {
            assert!(lock.frames.is_some_and(|n| n <= 5), "{report:?}");
        }
    }
}

#[test]
fn decisions_need_no_more_than_the_lookahead() {
    let features = load_features();
    let full = detect(&features);
    assert_eq!(full.len(), features.len());
    for (i, decision) in full.iter().enumerate() {
        let end = features.len().min(i + LOOKAHEAD + 1);
        assert_eq!(detect(&features[..end])[i], *decision, "frame {i}");
    }
}

#[test]
fn detector_trace_explains_each_decision() {
    let features = load_features();
    let mut detector = Detector::new();
    let mut traced: Vec<_> = features
        .iter()
        .filter_map(|f| detector.push_traced(f))
        .collect();
    traced.extend(detector.flush_traced());
    let decisions: Vec<_> = traced.iter().map(|(d, _)| *d).collect();
    assert_eq!(decisions, detect(&features));
    for (i, (decision, trace)) in traced.iter().enumerate() {
        assert_eq!(trace.index, i);
        assert_eq!(trace.decision, *decision);
        assert_eq!(trace.comb_c, features[i].comb_c.max_block);
        let position = trace
            .used
            .filter(|_| !trace.two_two)
            .map(|r| ((i + 4 - r) % 5) as u8);
        assert_eq!(decision.phase, position, "frame {i}");
    }
    assert!(traced.iter().any(|(_, t)| t.fits == Some(false)));
    assert!(traced.iter().any(|(_, t)| t.scene_change));
    assert!(traced.iter().any(|(_, t)| t.two_two));
}
