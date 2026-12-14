use ivtc_core::decision::{Weave, passthrough};
use ivtc_core::detector::detect;
use ivtc_core::eval::evaluate;
use ivtc_core::features::{FieldOrder, FrameFeatures, analyze_frame};
use ivtc_core::nv12::Nv12Layout;
use ivtc_core::synth::{Cadence, Motion, Segment, SynthError, SynthFrame, generate, truth};

const ORDERS: [FieldOrder; 2] = [FieldOrder::TopFirst, FieldOrder::BottomFirst];

fn layout() -> Nv12Layout {
    Nv12Layout::packed(96, 64).unwrap()
}

fn segment(cadence: Cadence, motion: Motion, frames: usize) -> Segment {
    Segment {
        cadence,
        motion,
        scene: 1,
        start: 0,
        frames,
    }
}

fn pan() -> Motion {
    Motion::Pan { speed: 4 }
}

fn features(order: FieldOrder, frames: &[SynthFrame]) -> Vec<FrameFeatures> {
    let layout = layout();
    (0..frames.len())
        .map(|i| {
            analyze_frame(
                &layout,
                order,
                4,
                i.checked_sub(1).map(|j| frames[j].data.as_slice()),
                &frames[i].data,
                frames.get(i + 1).map(|f| f.data.as_slice()),
            )
            .unwrap()
        })
        .collect()
}

#[test]
fn three_two_truth_follows_the_cycle() {
    let script = [segment(Cadence::ThreeTwo { phase: 0 }, pan(), 10)];
    let frames = generate(&layout(), FieldOrder::TopFirst, &script).unwrap();
    let truth: Vec<_> = frames.iter().map(|f| f.truth).collect();

    let phases: Vec<_> = truth.iter().map(|t| t.phase.unwrap()).collect();
    assert_eq!(phases, [0, 1, 2, 3, 4, 0, 1, 2, 3, 4]);
    let first: Vec<_> = truth.iter().map(|t| t.first.source).collect();
    assert_eq!(first, [0, 1, 1, 2, 3, 4, 5, 5, 6, 7]);
    let second: Vec<_> = truth.iter().map(|t| t.second.source).collect();
    assert_eq!(second, [0, 1, 2, 3, 3, 4, 5, 6, 7, 7]);
    for t in &truth {
        let previous = matches!(t.phase, Some(2 | 3));
        assert_eq!(t.weave == Weave::Previous, previous);
        assert_eq!(t.expected_drop, t.phase == Some(2));
        assert!(!t.orphan);
    }
}

#[test]
fn starting_mid_cycle_marks_only_the_unmatched_frame_as_orphan() {
    let orphans = |phase| -> Vec<bool> {
        let script = [segment(Cadence::ThreeTwo { phase }, pan(), 6)];
        generate(&layout(), FieldOrder::TopFirst, &script)
            .unwrap()
            .iter()
            .map(|f| f.truth.orphan)
            .collect()
    };
    assert_eq!(orphans(0), [false; 6]);
    assert_eq!(orphans(1), [false; 6]);
    assert_eq!(orphans(2), [true, false, false, false, false, false]);
    assert_eq!(orphans(3), [true, false, false, false, false, false]);
    assert_eq!(orphans(4), [false; 6]);
}

#[test]
fn two_two_has_one_source_per_frame() {
    let script = [segment(Cadence::TwoTwo, pan(), 6)];
    let frames = generate(&layout(), FieldOrder::TopFirst, &script).unwrap();
    for (i, f) in frames.iter().enumerate() {
        let t = f.truth;
        assert_eq!(t.first, t.second);
        assert_eq!(t.first.source as usize, i);
        assert_eq!(t.phase, None);
        assert_eq!(t.weave, Weave::Current);
        assert!(!t.orphan && !t.expected_drop);
    }
}

#[test]
fn a_scene_change_resets_the_drop_expectation_and_the_picture() {
    let mut second = segment(Cadence::ThreeTwo { phase: 2 }, pan(), 4);
    second.scene = 2;
    let script = [segment(Cadence::ThreeTwo { phase: 0 }, pan(), 5), second];
    let frames = generate(&layout(), FieldOrder::TopFirst, &script).unwrap();

    let boundary = frames[5].truth;
    assert_eq!(boundary.segment, 1);
    assert!(boundary.orphan);
    assert!(!boundary.expected_drop);
    assert!(!boundary.first.same_picture(&frames[4].truth.second));
}

#[test]
fn still_segments_render_identical_pictures_without_any_signal() {
    for order in ORDERS {
        let script = [segment(Cadence::ThreeTwo { phase: 0 }, Motion::Still, 10)];
        let frames = generate(&layout(), order, &script).unwrap();
        assert!(frames.iter().all(|f| f.data == frames[0].data));
        for f in features(order, &frames) {
            assert_eq!(f.comb_c.mean, 0.0);
            assert!(f.sad_fs.is_none_or(|s| s == 0.0));
            assert!(f.sad_ss.is_none_or(|s| s == 0.0));
            assert!(f.sad_frame.is_none_or(|s| s == 0.0));
        }
    }
}

#[test]
fn rejects_invalid_input() {
    let small = Nv12Layout::packed(16, 16).unwrap();
    let script = [segment(Cadence::TwoTwo, pan(), 1)];
    assert_eq!(
        generate(&small, FieldOrder::TopFirst, &script),
        Err(SynthError::PictureTooSmall)
    );
    let script = [segment(Cadence::ThreeTwo { phase: 5 }, pan(), 1)];
    assert_eq!(
        generate(&layout(), FieldOrder::TopFirst, &script),
        Err(SynthError::InvalidPhase)
    );
}

#[test]
fn truth_alone_matches_the_truth_of_generated_frames() {
    let mut other_scene = segment(Cadence::TwoTwo, Motion::Still, 7);
    other_scene.scene = 2;
    let script = [
        segment(Cadence::ThreeTwo { phase: 3 }, pan(), 12),
        other_scene,
        segment(Cadence::ThreeTwo { phase: 0 }, Motion::Still, 9),
    ];
    let generated: Vec<_> = generate(&layout(), FieldOrder::TopFirst, &script)
        .unwrap()
        .iter()
        .map(|f| f.truth)
        .collect();
    assert_eq!(truth(&script).unwrap(), generated);

    let invalid = [segment(Cadence::ThreeTwo { phase: 5 }, pan(), 1)];
    assert_eq!(truth(&invalid), Err(SynthError::InvalidPhase));
}

#[test]
fn features_show_the_three_two_signature_for_both_field_orders() {
    for order in ORDERS {
        let script = [segment(Cadence::ThreeTwo { phase: 0 }, pan(), 15)];
        let frames = generate(&layout(), order, &script).unwrap();
        let feats = features(order, &frames);
        for (i, (f, s)) in feats.iter().zip(&frames).enumerate().skip(1) {
            let phase = s.truth.phase.unwrap();
            if phase == 2 || phase == 3 {
                assert!(f.comb_c.mean > 0.05, "frame {i}");
                assert_eq!(f.comb_p.unwrap().mean, 0.0, "frame {i}");
            } else {
                assert_eq!(f.comb_c.mean, 0.0, "frame {i}");
            }
            assert_eq!(f.sad_fs == Some(0.0), phase == 2, "frame {i}");
            assert_eq!(f.sad_ss == Some(0.0), phase == 4, "frame {i}");
        }
    }
}

#[test]
fn two_two_frames_never_show_combing() {
    for order in ORDERS {
        let script = [segment(Cadence::TwoTwo, pan(), 8)];
        let frames = generate(&layout(), order, &script).unwrap();
        assert!(
            features(order, &frames)
                .iter()
                .all(|f| f.comb_c.mean == 0.0)
        );
    }
}

#[test]
fn generated_features_feed_the_decision_function() {
    let script = [segment(Cadence::ThreeTwo { phase: 0 }, pan(), 10)];
    let frames = generate(&layout(), FieldOrder::TopFirst, &script).unwrap();
    let decisions = passthrough(&features(FieldOrder::TopFirst, &frames));
    assert_eq!(decisions.len(), frames.len());
}

const MOUTH_RUNS: &[u32] = &[3, 3];

fn mouth_region() -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    (36..60, 24..40)
}

#[test]
fn mouth_truth_is_combed_only_when_the_two_fields_differ_in_mouth_state() {
    let script = [segment(
        Cadence::ThreeTwo { phase: 0 },
        Motion::Mouth { runs: MOUTH_RUNS },
        20,
    )];
    let combed: Vec<usize> = truth(&script)
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.first.same_picture(&t.second))
        .map(|(k, _)| k)
        .collect();
    assert_eq!(combed, [3, 7, 18]);
}

#[test]
fn mouth_combing_shows_in_alternate_rows_of_the_mouth_region() {
    let script = [segment(
        Cadence::ThreeTwo { phase: 0 },
        Motion::Mouth { runs: MOUTH_RUNS },
        8,
    )];
    let frames = generate(&layout(), FieldOrder::TopFirst, &script).unwrap();
    let stride = layout().stride as usize;
    let (xs, ys) = mouth_region();
    let x = xs.start + 6;
    let is_dark = |frame: usize, y: usize| frames[frame].data[y * stride + x] == 16;
    for y in ys.clone() {
        assert_eq!(is_dark(3, y), y % 2 == 1, "frame 3, row {y}");
        assert!(!is_dark(2, y), "frame 2, row {y}");
        assert!(is_dark(4, y), "frame 4, row {y}");
    }
}

#[test]
fn mouth_opening_changes_only_the_mouth_region() {
    let script = [segment(Cadence::TwoTwo, Motion::Mouth { runs: &[1, 1] }, 2)];
    let frames = generate(&layout(), FieldOrder::TopFirst, &script).unwrap();
    let stride = layout().stride as usize;
    let (xs, ys) = mouth_region();
    let mut changed = 0;
    for y in 0..layout().height as usize {
        for x in 0..layout().width as usize {
            let differs = frames[0].data[y * stride + x] != frames[1].data[y * stride + x];
            assert_eq!(differs, xs.contains(&x) && ys.contains(&y), "({x}, {y})");
            changed += usize::from(differs);
        }
    }
    assert_eq!(changed, xs.len() * ys.len());
}

#[test]
fn rejects_invalid_mouth_runs() {
    for runs in [&[][..], &[3][..], &[3, 0][..]] {
        let script = [segment(Cadence::TwoTwo, Motion::Mouth { runs }, 4)];
        assert_eq!(truth(&script), Err(SynthError::InvalidMouth));
    }
}

#[test]
fn detector_removes_the_pulldown_from_rendered_frames_after_locking() {
    let script = [segment(Cadence::ThreeTwo { phase: 0 }, pan(), 60)];
    for order in ORDERS {
        let frames = generate(&layout(), order, &script).unwrap();
        let truth: Vec<_> = frames.iter().map(|f| f.truth).collect();
        let report = evaluate(&truth, &detect(&features(order, &frames))).unwrap();
        assert_eq!(report.combed_kept, 0, "{report:?}");
        assert_eq!(report.lost_sources, 0, "{report:?}");
        assert!(report.duplicate_outputs <= 5, "{report:?}");
        assert!(
            report.phase_locks[0].frames.is_some_and(|n| n <= 26),
            "{report:?}"
        );
    }
}

#[test]
fn detector_loses_sources_while_a_stale_phase_remains() {
    let script = [
        segment(Cadence::ThreeTwo { phase: 0 }, pan(), 100),
        Segment {
            start: 1000,
            ..segment(Cadence::ThreeTwo { phase: 1 }, pan(), 100)
        },
    ];
    let order = FieldOrder::TopFirst;
    let frames = generate(&layout(), order, &script).unwrap();
    let truth: Vec<_> = frames.iter().map(|f| f.truth).collect();
    let report = evaluate(&truth, &detect(&features(order, &frames))).unwrap();
    assert_eq!(report.combed_kept, 0, "{report:?}");
    assert_eq!(report.lost_sources, 10, "{report:?}");
    assert_eq!(report.phase_locks[1].frames, Some(48), "{report:?}");
}
