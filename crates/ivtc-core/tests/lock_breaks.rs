use ivtc_core::detector::{Detector, FrameTrace, expected_comb};
use ivtc_core::features::{CombScore, DetectionFeatures};

const LOCK: usize = 2;
const SCENE_CHANGE_SAD: f64 = 80.0;
const QUIET_SAD: f64 = 2.0;

#[derive(Clone, Copy, PartialEq)]
enum Motion {
    Moving(usize),
    Still,
    Previous,
}

struct Scene {
    frames: usize,
    motion: Motion,
}

fn scene(frames: usize, motion: Motion) -> Scene {
    Scene { frames, motion }
}

fn comb(value: f64) -> CombScore {
    CombScore {
        mean: value * 0.1,
        max_block: value,
    }
}

fn features(scenes: &[Scene], strays: &[usize]) -> Vec<DetectionFeatures> {
    let mut out = Vec::new();
    for (number, scene) in scenes.iter().enumerate() {
        for offset in 0..scene.frames {
            let index = out.len();
            let (current, previous) = match scene.motion {
                Motion::Moving(lock) => expected_comb(lock, index),
                Motion::Still => (false, false),
                Motion::Previous => (false, true),
            };
            let stray = strays.contains(&index);
            let sad = match (index, offset) {
                (0, _) => None,
                (_, 0) if number > 0 => Some(SCENE_CHANGE_SAD),
                _ => Some(QUIET_SAD),
            };
            out.push(DetectionFeatures {
                comb_c: comb(f64::from(u8::from(current || stray))),
                comb_p: (index > 0).then(|| comb(f64::from(u8::from(previous && !stray)))),
                sad_frame: sad,
            });
        }
    }
    out
}

fn run(features: Vec<DetectionFeatures>) -> Vec<FrameTrace> {
    let mut detector = Detector::new();
    let mut traces: Vec<FrameTrace> = features
        .into_iter()
        .filter_map(|f| detector.push_traced(f))
        .map(|(_, trace)| trace)
        .collect();
    traces.extend(detector.flush_traced().into_iter().map(|(_, trace)| trace));
    traces
}

fn stray_slot(from: usize) -> usize {
    (from..).find(|&i| (i + 5 - 1 - LOCK) % 5 == 4).unwrap()
}

fn breaks(traces: &[FrameTrace]) -> usize {
    traces.last().map_or(0, |t| t.lock_breaks)
}

#[test]
fn a_steady_cadence_never_breaks_the_lock() {
    let traces = run(features(&[scene(200, Motion::Moving(LOCK))], &[]));
    assert!(traces.iter().all(|t| !t.lock_break));
    assert_eq!(breaks(&traces), 0);
}

#[test]
fn a_direct_switch_to_another_phase_counts_as_one_break() {
    let scenes = [scene(100, Motion::Moving(2)), scene(100, Motion::Moving(4))];
    let traces = run(features(&scenes, &[]));
    assert_eq!(breaks(&traces), 1);
    assert_eq!(traces.iter().filter(|t| t.lock_break).count(), 1);
    let flagged = traces.iter().find(|t| t.lock_break).unwrap();
    assert_eq!(flagged.lock_breaks, 1);
    assert_ne!(flagged.state, Some(2));
}

#[test]
fn losing_the_lock_counts_as_one_break() {
    let scenes = [
        scene(100, Motion::Moving(LOCK)),
        scene(60, Motion::Previous),
    ];
    let traces = run(features(&scenes, &[]));
    assert_eq!(breaks(&traces), 1);
    assert_eq!(traces.last().unwrap().state, None);
}

#[test]
fn the_count_is_cumulative_at_each_frame() {
    let scenes = [
        scene(100, Motion::Moving(2)),
        scene(100, Motion::Moving(4)),
        scene(100, Motion::Moving(1)),
    ];
    let traces = run(features(&scenes, &[]));
    let counts: Vec<usize> = traces.iter().map(|t| t.lock_breaks).collect();
    assert!(counts.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(breaks(&traces), 2);
}

#[test]
fn a_still_flashback_with_scene_changes_every_second_keeps_the_lock() {
    let mut scenes = vec![scene(90, Motion::Moving(LOCK))];
    scenes.extend((0..5).map(|_| scene(30, Motion::Still)));
    scenes.push(scene(60, Motion::Moving(LOCK)));
    let tail = 90 + 5 * 30;
    let stray = stray_slot(tail + 1);
    let traces = run(features(&scenes, &[stray]));
    assert_eq!(breaks(&traces), 0);
    assert!(traces.iter().all(|t| t.state == Some(LOCK) || t.index < 40));
}

fn halves_at(gap: usize) -> bool {
    let scenes = [
        scene(90, Motion::Moving(LOCK)),
        scene(gap, Motion::Still),
        scene(30, Motion::Still),
    ];
    let traces = run(features(&scenes, &[]));
    let second = 90 + gap;
    let before = traces[second - 1].scores[LOCK];
    let after = traces[second].scores[LOCK];
    assert!(before > 0.0);
    (after / before - 0.5).abs() < 1e-9
}

#[test]
fn scene_changes_within_the_window_decay_the_scores_once() {
    assert!(!halves_at(1));
    assert!(!halves_at(30));
    assert!(!halves_at(45));
}

#[test]
fn a_scene_change_after_the_window_decays_the_scores_again() {
    assert!(halves_at(46));
    assert!(halves_at(60));
}

#[test]
fn a_chain_of_close_scene_changes_stays_one_cluster() {
    let mut scenes = vec![scene(90, Motion::Moving(LOCK))];
    scenes.extend((0..10).map(|_| scene(40, Motion::Still)));
    let traces = run(features(&scenes, &[]));
    assert_eq!(traces[90 + 9 * 40].scores[LOCK], traces[90].scores[LOCK]);
}

#[test]
fn the_trace_marks_scene_changes_that_did_not_decay_the_scores() {
    let scenes = [
        scene(90, Motion::Moving(LOCK)),
        scene(30, Motion::Still),
        scene(30, Motion::Still),
        scene(60, Motion::Still),
        scene(60, Motion::Still),
    ];
    let traces = run(features(&scenes, &[]));
    let marks: Vec<(usize, bool)> = traces
        .iter()
        .filter(|t| t.scene_change)
        .map(|t| (t.index, t.scene_change_clustered))
        .collect();
    assert_eq!(marks, [(90, false), (120, true), (150, true), (210, false)]);
    assert!(
        traces
            .iter()
            .all(|t| t.scene_change || !t.scene_change_clustered)
    );
}
