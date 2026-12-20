use ivtc_core::decision::Decision;
use ivtc_core::detector::{Detector, FrameTrace};
use ivtc_core::eval::{Report, evaluate};
use ivtc_core::features::{FieldOrder, Zones, analyze_detection};
use ivtc_core::ivtc::Ivtc;
use ivtc_core::nv12::Nv12Layout;
use ivtc_core::passthrough::SampleMeta;
use ivtc_core::synth::{Cadence, Motion, Segment, generate, overlay_30i, overlay_scroll, truth};
use std::ops::Range;

const ORDER: FieldOrder = FieldOrder::TopFirst;
const FRAMES: usize = 200;
const HOLD: usize = ivtc_core::detector::ZONE_HOLD_FRAMES;
const TELOP: (usize, usize, usize, usize) = (0, 168, 256, 24);
const LOGO: (usize, usize, usize, usize) = (0, 0, 64, 64);
const SCROLL_SPEED: usize = 8;

fn layout() -> Nv12Layout {
    Nv12Layout::packed(256, 192).unwrap()
}

fn zones() -> Zones {
    Zones::new(5, 4, 2)
}

fn segment(motion: Motion) -> [Segment; 1] {
    [Segment {
        cadence: Cadence::ThreeTwo { phase: 0 },
        motion,
        scene: 1,
        start: 0,
        frames: FRAMES,
    }]
}

fn pan() -> Motion {
    Motion::Pan { speed: 8 }
}

struct Outcome {
    traces: Vec<FrameTrace>,
    report: Report,
}

fn run(
    script: &[Segment],
    zones: Zones,
    decorate: impl Fn(usize, &mut Vec<u8>, &ivtc_core::synth::FrameTruth),
) -> Outcome {
    let layout = layout();
    let truths = truth(script).unwrap();
    let mut detector = Detector::new();
    let mut decided = Vec::new();
    let mut previous: Option<Vec<u8>> = None;
    for (index, frame) in generate(&layout, ORDER, script)
        .unwrap()
        .into_iter()
        .enumerate()
    {
        let mut data = frame.data;
        decorate(index, &mut data, &frame.truth);
        let features =
            analyze_detection(&layout, ORDER, 4, &zones, previous.as_deref(), &data).unwrap();
        decided.extend(detector.push_traced(features));
        previous = Some(data);
    }
    decided.extend(detector.flush_traced());
    let decisions: Vec<Decision> = decided.iter().map(|(d, _)| *d).collect();
    Outcome {
        traces: decided.into_iter().map(|(_, t)| t).collect(),
        report: evaluate(&truths, &decisions).unwrap(),
    }
}

fn with_30i(
    telop: Range<usize>,
    logo: Range<usize>,
) -> impl Fn(usize, &mut Vec<u8>, &ivtc_core::synth::FrameTruth) {
    move |index, data, _| {
        if telop.contains(&index) {
            overlay_30i(&layout(), ORDER, data, TELOP, index);
        }
        if logo.contains(&index) {
            overlay_30i(&layout(), ORDER, data, LOGO, index);
        }
    }
}

fn assert_clean(outcome: &Outcome) {
    let r = &outcome.report;
    assert_eq!(r.combed_kept, 0, "{r:?}");
    assert_eq!(r.weave_mismatches, 0, "{r:?}");
    assert_eq!(r.lost_sources, 0, "{r:?}");
    assert_eq!(r.duplicate_outputs, 0, "{r:?}");
    assert_eq!(outcome.traces.last().unwrap().lock_breaks, 0);
}

#[test]
fn without_zones_a_30i_telop_prevents_the_lock() {
    let outcome = run(&segment(pan()), Zones::none(), with_30i(0..FRAMES, 0..0));
    assert_eq!(outcome.report.phase_locks[0].frames, None);
    assert!(outcome.report.combed_kept > 20, "{:?}", outcome.report);
}

#[test]
fn without_zones_a_30i_logo_leaves_combed_frames() {
    let outcome = run(&segment(pan()), Zones::none(), with_30i(0..0, 60..120));
    assert!(outcome.report.combed_kept > 0, "{:?}", outcome.report);
}

#[test]
fn a_telop_from_the_first_frame_does_not_delay_the_lock() {
    let outcome = run(&segment(pan()), zones(), with_30i(0..FRAMES, 0..0));
    assert_clean(&outcome);
    assert_eq!(outcome.report.phase_locks[0].frames, Some(0));
}

#[test]
fn a_telop_appearing_after_the_lock_does_not_break_it() {
    let outcome = run(&segment(pan()), zones(), with_30i(60..160, 0..0));
    assert_clean(&outcome);
}

#[test]
fn a_logo_animation_does_not_break_the_lock() {
    let outcome = run(&segment(pan()), zones(), with_30i(0..0, 60..120));
    assert_clean(&outcome);
}

#[test]
fn a_telop_and_a_logo_together_do_not_break_the_lock() {
    let outcome = run(&segment(pan()), zones(), with_30i(60..160, 90..130));
    assert_clean(&outcome);
}

#[test]
fn the_exclusion_starts_with_the_telop_and_ends_after_the_hold() {
    let outcome = run(&segment(pan()), zones(), with_30i(60..160, 0..0));
    let flags: Vec<bool> = outcome.traces.iter().map(|t| t.telop_excluded).collect();
    assert!(!flags[..60].iter().any(|&f| f));
    assert!(flags[61..160].iter().all(|&f| f));
    assert!(flags[160 + HOLD + 1..].iter().all(|&f| !f));
    assert!(outcome.traces.iter().all(|t| !t.logo_excluded));
}

#[test]
fn motion_confined_to_the_bottom_still_locks_without_a_telop() {
    let script = segment(Motion::Still);
    let scroll = |index: usize, data: &mut Vec<u8>, t: &ivtc_core::synth::FrameTruth| {
        let shifts = (
            t.first.source as usize * SCROLL_SPEED,
            t.second.source as usize * SCROLL_SPEED,
        );
        let _ = index;
        overlay_scroll(&layout(), ORDER, data, TELOP, shifts);
    };
    let outcome = run(&script, zones(), scroll);
    assert_clean(&outcome);
    assert!(
        outcome.report.phase_locks[0]
            .frames
            .is_some_and(|n| n <= 10)
    );
    assert!(outcome.traces.iter().all(|t| !t.telop_excluded));
}

#[test]
fn the_ivtc_wrapper_reports_the_exclusion_in_its_log() {
    let layout = layout();
    let script = segment(pan());
    let mut ivtc = Ivtc::new(layout, ORDER)
        .with_zones(zones())
        .with_overlay(true);
    for (index, frame) in generate(&layout, ORDER, &script)
        .unwrap()
        .into_iter()
        .enumerate()
    {
        let mut data = frame.data;
        if (60..160).contains(&index) {
            overlay_30i(&layout, ORDER, &mut data, TELOP, index);
        }
        let meta = SampleMeta {
            time: Some(index as i64 * 333_667),
            length: Some(333_667),
            discontinuity: false,
        };
        ivtc.push(data, meta).unwrap();
    }
    ivtc.finish();
    let log = ivtc.take_log();
    let level = |index: usize| -> u8 {
        let rest = log[index].split(" tl=").nth(1).unwrap();
        rest[..1].parse().unwrap()
    };
    assert_eq!(level(10), 0);
    assert!((62..160).all(|index| level(index) >= 1));
    assert!((62..160).filter(|&index| level(index) == 2).count() > 20);
    assert_eq!(level(165), 1);
    assert_eq!(level(190), 0);
}

fn output_combs(zones: Zones, telop: Range<usize>, logo: Range<usize>) -> Vec<(usize, f64)> {
    let layout = layout();
    let mut ivtc = Ivtc::new(layout, ORDER)
        .with_zones(zones)
        .with_overlay(true);
    for (index, frame) in generate(&layout, ORDER, &segment(pan()))
        .unwrap()
        .into_iter()
        .enumerate()
    {
        let mut data = frame.data;
        if telop.contains(&index) {
            overlay_30i(&layout, ORDER, &mut data, TELOP, index);
        }
        if logo.contains(&index) {
            overlay_30i(&layout, ORDER, &mut data, LOGO, index);
        }
        let meta = SampleMeta {
            time: Some(index as i64 * 333_667),
            length: Some(333_667),
            discontinuity: false,
        };
        ivtc.push(data, meta).unwrap();
    }
    ivtc.finish();
    ivtc.take_log()
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let value = line.split(" out=").nth(1)?.split(' ').next()?;
            Some((index, value.parse().ok()?))
        })
        .collect()
}

#[test]
fn the_output_comb_leaves_out_the_excluded_telop() {
    let values = output_combs(zones(), 60..160, 0..0);
    let inside: Vec<f64> = values
        .iter()
        .filter(|(index, _)| (70..150).contains(index))
        .map(|&(_, value)| value)
        .collect();
    assert!(!inside.is_empty());
    assert!(inside.iter().all(|&value| value < 0.6), "{inside:?}");
}

#[test]
fn the_output_comb_shows_the_telop_when_nothing_is_excluded() {
    let values = output_combs(Zones::none(), 60..160, 0..0);
    assert!(
        values
            .iter()
            .any(|&(index, value)| (70..150).contains(&index) && value > 0.6)
    );
}

#[test]
fn the_output_comb_leaves_out_the_excluded_logo() {
    let values = output_combs(zones(), 0..0, 60..120);
    let inside: Vec<f64> = values
        .iter()
        .filter(|(index, _)| (70..110).contains(index))
        .map(|&(_, value)| value)
        .collect();
    assert!(!inside.is_empty());
    assert!(inside.iter().all(|&value| value < 0.6), "{inside:?}");
    let bare = output_combs(Zones::none(), 0..0, 60..120);
    assert!(
        bare.iter()
            .any(|&(index, value)| (70..110).contains(&index) && value > 0.6)
    );
}

#[test]
fn the_log_reports_the_logo_exclusion_separately() {
    let layout = layout();
    let mut ivtc = Ivtc::new(layout, ORDER)
        .with_zones(zones())
        .with_overlay(true);
    for (index, frame) in generate(&layout, ORDER, &segment(pan()))
        .unwrap()
        .into_iter()
        .enumerate()
    {
        let mut data = frame.data;
        if (60..120).contains(&index) {
            overlay_30i(&layout, ORDER, &mut data, LOGO, index);
        }
        let meta = SampleMeta {
            time: Some(index as i64 * 333_667),
            length: Some(333_667),
            discontinuity: false,
        };
        ivtc.push(data, meta).unwrap();
    }
    ivtc.finish();
    let log = ivtc.take_log();
    let level = |index: usize, key: &str| -> u8 {
        let rest = log[index].split(key).nth(1).unwrap();
        rest[..1].parse().unwrap()
    };
    assert_eq!(level(10, " lg="), 0);
    assert!((62..120).all(|index| level(index, " lg=") >= 1));
    assert!((62..120).filter(|&index| level(index, " lg=") == 2).count() > 10);
    assert!((0..log.len()).all(|index| level(index, " tl=") == 0));
}
