use ivtc_core::detector::{Detector, FrameTrace, ZONE_HOLD_FRAMES};
use ivtc_core::features::{LOGO, REST, TELOP, ZONES, Zone, ZonedComb, ZonedFeatures};

const QUIET_SAD: f64 = 2.0;

fn comb(rest: f64, telop: f64, logo: f64) -> ZonedComb {
    let mut zones = [Zone::default(); ZONES];
    for (zone, value) in [(REST, rest), (TELOP, telop), (LOGO, logo)] {
        zones[zone] = Zone {
            sum: value * 10.0,
            area: 100.0,
            max_block: value,
        };
    }
    ZonedComb(zones)
}

fn frame(c: ZonedComb, p: ZonedComb, sad: f64) -> ZonedFeatures {
    ZonedFeatures {
        comb_c: c,
        comb_p: Some(p),
        sad_frame: Some(sad),
    }
}

fn quiet() -> ZonedFeatures {
    frame(comb(0.0, 0.0, 0.0), comb(0.0, 0.0, 0.0), QUIET_SAD)
}

fn run(frames: Vec<ZonedFeatures>) -> Vec<FrameTrace> {
    let mut detector = Detector::new();
    let mut traces: Vec<FrameTrace> = frames
        .into_iter()
        .filter_map(|f| detector.push_traced(f))
        .map(|(_, t)| t)
        .collect();
    traces.extend(detector.flush_traced().into_iter().map(|(_, t)| t));
    traces
}

fn sequence(before: usize, evidence: ZonedFeatures, after: usize) -> Vec<ZonedFeatures> {
    let mut frames = vec![quiet(); before];
    frames.push(evidence);
    frames.extend(vec![quiet(); after]);
    frames
}

#[test]
fn both_candidates_high_in_a_zone_exclude_it_from_the_same_frame() {
    let both = frame(comb(0.0, 1.0, 0.0), comb(0.0, 1.2, 0.0), QUIET_SAD);
    let traces = run(sequence(5, both, 40));
    assert!(!traces[4].telop_excluded);
    assert!(traces[5].telop_excluded);
    assert!(traces[5].comb_c < 0.01);
    assert!(traces.iter().all(|t| !t.logo_excluded));
}

#[test]
fn only_the_frames_with_evidence_are_marked_as_evidence() {
    let both = frame(comb(0.0, 1.0, 0.0), comb(0.0, 1.0, 0.0), QUIET_SAD);
    let traces = run(sequence(5, both, 20));
    assert_eq!(traces.iter().filter(|t| t.telop_evidence).count(), 1);
    assert!(traces[5].telop_evidence);
    assert!(traces[6].telop_excluded && !traces[6].telop_evidence);
}

#[test]
fn the_exclusion_lasts_the_hold_after_the_last_evidence() {
    let both = frame(comb(0.0, 0.0, 1.0), comb(0.0, 0.0, 1.0), QUIET_SAD);
    let traces = run(sequence(5, both, 40));
    let last = 5 + ZONE_HOLD_FRAMES;
    assert!(traces[5..=last].iter().all(|t| t.logo_excluded));
    assert!(!traces[last + 1].logo_excluded);
    assert!(traces.iter().all(|t| !t.telop_excluded));
}

#[test]
fn evidence_inside_the_hold_extends_it() {
    let both = frame(comb(0.0, 1.0, 0.0), comb(0.0, 1.0, 0.0), QUIET_SAD);
    let mut frames = sequence(5, both, 9);
    frames.push(both);
    frames.extend(vec![quiet(); 40]);
    let traces = run(frames);
    let last = 15 + ZONE_HOLD_FRAMES;
    assert!(traces[5..=last].iter().all(|t| t.telop_excluded));
    assert!(!traces[last + 1].telop_excluded);
}

#[test]
fn one_sided_combing_in_a_zone_is_a_cadence_signal_not_evidence() {
    let one_sided = frame(comb(0.0, 1.0, 1.0), comb(0.0, 0.0, 0.0), QUIET_SAD);
    let traces = run(sequence(5, one_sided, 20));
    assert!(traces.iter().all(|t| !t.telop_excluded && !t.logo_excluded));
}

#[test]
fn a_scene_change_frame_is_not_evidence() {
    let mixed = frame(comb(0.0, 1.0, 1.0), comb(0.0, 1.0, 1.0), 80.0);
    let traces = run(sequence(10, mixed, 20));
    assert!(traces[10].scene_change);
    assert!(traces.iter().all(|t| !t.telop_excluded && !t.logo_excluded));
}

#[test]
fn the_rest_of_the_picture_is_still_judged_while_a_zone_is_excluded() {
    let moving = frame(comb(1.4, 1.0, 0.0), comb(0.0, 1.0, 0.0), QUIET_SAD);
    let traces = run(sequence(5, moving, 5));
    assert!(traces[5].telop_excluded);
    assert!(traces[5].comb_c > 1.3);
    assert_eq!(traces[5].comb_p, Some(0.0));
}

#[test]
fn the_logo_zone_reports_its_own_evidence() {
    let both = frame(comb(0.0, 0.0, 1.0), comb(0.0, 0.0, 1.0), QUIET_SAD);
    let traces = run(sequence(5, both, 20));
    assert!(traces[5].logo_evidence && traces[5].logo_excluded);
    assert!(traces[6].logo_excluded && !traces[6].logo_evidence);
    assert!(
        traces
            .iter()
            .all(|t| !t.telop_evidence && !t.telop_excluded)
    );
}
