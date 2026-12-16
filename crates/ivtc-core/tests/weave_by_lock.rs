use ivtc_core::decision::Weave;
use ivtc_core::detector::Detector;
use ivtc_core::features::{CombScore, DetectionFeatures};

const LOCKED_FRAMES: usize = 40;
const FRAMES: usize = 100;
const CONTRADICTED: usize = 84;

fn comb(max_block: f64, mean: f64) -> CombScore {
    CombScore { max_block, mean }
}

fn features(index: usize) -> DetectionFeatures {
    let (c, p) = match index % 5 {
        3 | 4 => (comb(1.6, 0.05), comb(0.3, 0.01)),
        1 | 2 => (comb(0.3, 0.01), comb(1.6, 0.05)),
        _ => (comb(0.3, 0.01), comb(0.3, 0.01)),
    };
    let (c, p) = if index < LOCKED_FRAMES {
        (c, p)
    } else if index == CONTRADICTED {
        (comb(0.3, 0.01), comb(1.6, 0.05))
    } else {
        (comb(0.553, 0.017), comb(0.553, 0.016))
    };
    DetectionFeatures {
        comb_c: c,
        comb_p: (index > 0).then_some(p),
        sad_frame: (index > 0).then_some(2.0),
    }
}

fn run() -> Vec<(usize, ivtc_core::decision::Decision, bool)> {
    let mut detector = Detector::new();
    let mut traced: Vec<_> = (0..FRAMES)
        .filter_map(|i| detector.push_traced(features(i)))
        .collect();
    traced.extend(detector.flush_traced());
    traced
        .into_iter()
        .map(|(d, t)| (t.index, d, t.weave_by_lock))
        .collect()
}

#[test]
fn an_undecided_frame_takes_the_weave_of_its_locked_position() {
    for (i, decision, by_lock) in run().into_iter().skip(LOCKED_FRAMES + 5) {
        if i == CONTRADICTED {
            continue;
        }
        let expected = if matches!(i % 5, 3 | 4) {
            Weave::Previous
        } else {
            Weave::Current
        };
        assert!(by_lock, "frame {i}");
        assert_eq!(decision.weave, expected, "frame {i}");
        assert_eq!(decision.drop, i % 5 == 3, "frame {i}");
    }
}

#[test]
fn clear_evidence_wins_over_the_locked_position() {
    let (_, decision, by_lock) = run()[CONTRADICTED];
    assert!(!by_lock);
    assert_eq!(decision.weave, Weave::Current);
    assert_eq!(decision.phase, Some(3));
}

#[test]
fn without_a_lock_an_undecided_frame_takes_the_current_picture() {
    let mut detector = Detector::new();
    let flat = DetectionFeatures {
        comb_c: comb(0.553, 0.017),
        comb_p: Some(comb(0.553, 0.016)),
        sad_frame: Some(2.0),
    };
    let mut traced: Vec<_> = (0..40).filter_map(|_| detector.push_traced(flat)).collect();
    traced.extend(detector.flush_traced());
    assert!(traced.iter().all(|(d, t)| {
        d.weave == Weave::Current && d.phase.is_none() && !d.drop && t.weave_by_lock
    }));
}
