//! max の縞量で決まらず、mean の縞量に差があるフレームの判定。
use ivtc_core::decision::{Decision, Weave};
use ivtc_core::detector::{Detector, FrameTrace};
use ivtc_core::features::{CombScore, DetectionFeatures};

const LOCKED: usize = 40;

fn features(index: usize, c: (f64, f64), p: (f64, f64)) -> DetectionFeatures {
    let score = |(max_block, mean)| CombScore { max_block, mean };
    DetectionFeatures {
        comb_c: score(c),
        comb_p: (index > 0).then_some(score(p)),
        sad_frame: (index > 0).then_some(2.0),
    }
}

/// 余り 0 から始まる、動きがはっきりした 3:2。
fn clear(index: usize, shift: usize) -> DetectionFeatures {
    let (high, low) = ((1.6, 0.05), (0.3, 0.01));
    let (c, p) = match (index + shift) % 5 {
        2 | 3 => (high, low),
        0 | 1 => (low, high),
        _ => (low, low),
    };
    features(index, c, p)
}

/// max の差は余白の内側で、mean は常に p の側が大きい。
fn biased(index: usize) -> DetectionFeatures {
    features(index, (0.75, 0.070), (0.70, 0.100))
}

/// どのフレームも c に縞がない 2:2。
fn progressive(index: usize) -> DetectionFeatures {
    features(index, (0.3, 0.01), (1.6, 0.05))
}

/// c に縞があるフレームでも p の max が高く、max では差が出ない 3:2。
fn saturated(index: usize) -> DetectionFeatures {
    let (c, p) = match index % 5 {
        2 | 3 => ((2.0, 0.70), (1.8, 0.12)),
        0 | 1 => ((0.9, 0.06), (2.0, 1.00)),
        _ => ((1.0, 0.05), (1.1, 0.06)),
    };
    features(index, c, p)
}

/// 6 枚に 1 枚だけ max で決まらず、mean は c の側が大きい 2:2。
fn mostly_progressive(index: usize, c_mean: f64) -> DetectionFeatures {
    if index.is_multiple_of(6) {
        features(index, (1.6, c_mean), (1.5, 1.0 - c_mean))
    } else {
        progressive(index)
    }
}

fn run(frames: usize, at: impl Fn(usize) -> DetectionFeatures) -> Vec<(Decision, FrameTrace)> {
    let mut detector = Detector::new();
    let mut decided: Vec<_> = (0..frames)
        .filter_map(|i| detector.push_traced(at(i)))
        .collect();
    decided.extend(detector.flush_traced());
    decided
}

#[test]
fn a_locked_cadence_survives_a_long_run_of_biased_means() {
    let decided = run(200, |i| if i < LOCKED { clear(i, 0) } else { biased(i) });
    for (i, (decision, trace)) in decided.iter().enumerate().skip(LOCKED) {
        let expected = if matches!(i % 5, 2 | 3) {
            Weave::Previous
        } else {
            Weave::Current
        };
        assert!(!trace.two_two, "frame {i}");
        assert!(trace.weave_by_lock, "frame {i}");
        assert_eq!(decision.weave, expected, "frame {i}");
        assert_eq!(decision.drop, i % 5 == 2, "frame {i}");
    }
}

#[test]
fn without_a_lock_the_mean_still_chooses_the_weave() {
    let decided = run(40, biased);
    assert!(decided.iter().skip(1).all(|(d, t)| {
        d.weave == Weave::Current && d.phase.is_none() && !t.weave_by_lock && !t.two_two
    }));
}

#[test]
fn two_two_needs_twelve_frames_decided_by_the_largest_block() {
    for (frames, expected) in [(11, false), (12, true)] {
        // 先頭フレームは p がなく数えない。
        let decided = run(frames + 1, progressive);
        assert_eq!(decided.last().unwrap().1.two_two, expected, "{frames}");
    }
}

#[test]
fn two_two_after_three_two_stops_decimating() {
    let decided = run(160, |i| if i < 60 { clear(i, 0) } else { progressive(i) });
    for (i, (decision, trace)) in decided.iter().enumerate().skip(100) {
        assert!(trace.two_two && !decision.drop, "frame {i}");
        assert_eq!(decision.weave, Weave::Current, "frame {i}");
    }
}

#[test]
fn clear_evidence_still_moves_the_phase() {
    let decided = run(200, |i| clear(i, if i < 100 { 0 } else { 2 }));
    for (i, (decision, _)) in decided.iter().enumerate().skip(150) {
        let expected = if matches!((i + 2) % 5, 2 | 3) {
            Weave::Previous
        } else {
            Weave::Current
        };
        assert_eq!(decision.weave, expected, "frame {i}");
        assert_eq!(decision.drop, (i + 2) % 5 == 2, "frame {i}");
    }
}

#[test]
fn saturated_combing_in_three_two_is_not_two_two() {
    let decided = run(200, |i| {
        if i < LOCKED {
            clear(i, 0)
        } else {
            saturated(i)
        }
    });
    for (i, (decision, trace)) in decided.iter().enumerate().skip(LOCKED) {
        assert!(!trace.two_two, "frame {i}");
        assert_eq!(decision.drop, i % 5 == 2, "frame {i}");
    }
}

#[test]
fn a_mean_beyond_the_margin_restarts_the_two_two_count() {
    for (c_mean, expected) in [(0.54, true), (0.56, false)] {
        let decided = run(120, |i| mostly_progressive(i, c_mean));
        let found = decided.iter().any(|(_, t)| t.two_two);
        assert_eq!(found, expected, "{c_mean}");
    }
}
