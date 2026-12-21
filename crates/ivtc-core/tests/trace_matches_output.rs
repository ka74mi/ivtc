use ivtc_core::compose::compose;
use ivtc_core::decision::CADENCE_PERIOD;
use ivtc_core::decision::Weave;
use ivtc_core::detector::{COMB_CORING, FrameTrace};
use ivtc_core::features::{FieldOrder, Zones, comb_current_zoned};
use ivtc_core::harness::run;
use ivtc_core::nv12::Nv12Layout;
use ivtc_core::overlay::log_line;
use ivtc_core::synth::{Cadence, Motion, Segment, generate};

const DROP_POSITION: u8 = 2;
const ORDERS: [FieldOrder; 2] = [FieldOrder::TopFirst, FieldOrder::BottomFirst];

fn segment(cadence: Cadence, scene: u32, start: u32, frames: usize) -> Segment {
    Segment {
        cadence,
        motion: Motion::Pan { speed: 4 },
        scene,
        start,
        frames,
    }
}

fn scripts() -> Vec<Vec<Segment>> {
    let three_two = |phase| Cadence::ThreeTwo { phase };
    vec![
        vec![segment(three_two(0), 1, 0, 60)],
        vec![
            segment(three_two(0), 1, 0, 30),
            segment(three_two(2), 1, 30, 30),
        ],
        vec![
            segment(three_two(0), 1, 0, 40),
            segment(three_two(3), 2, 0, 40),
        ],
        vec![segment(Cadence::TwoTwo, 1, 0, 60)],
    ]
}

fn field<'a>(line: &'a str, key: &str) -> &'a str {
    let pattern = format!(" {key}=");
    line.split(&pattern)
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .unwrap_or_else(|| panic!("{key} in {line}"))
}

#[derive(Default)]
struct Seen {
    drops: usize,
    previous_weaves: usize,
    breaks: usize,
}

fn check(layout: &Nv12Layout, order: FieldOrder, script: &[Segment]) -> Seen {
    let frames = generate(layout, order, script).unwrap();
    let traced = run(layout, order, &frames, true);
    let plain = run(layout, order, &frames, false);
    let traces: Vec<FrameTrace> = traced.entries.iter().map(|e| e.trace).collect();

    assert_eq!(traces.len(), frames.len());
    assert!(traces.iter().enumerate().all(|(i, t)| t.index == i));
    let kept: Vec<usize> = traces
        .iter()
        .filter(|t| !t.decision.drop)
        .map(|t| t.index)
        .collect();
    assert_eq!(plain.pictures.len(), kept.len());
    assert_eq!(traced.pictures.len(), kept.len());

    let zones = Zones::for_layout(layout);
    for (picture, &i) in plain.pictures.iter().zip(&kept) {
        let t = &traces[i];
        let previous = i.checked_sub(1).map(|j| frames[j].data.as_slice());
        let expected = compose(layout, order, t.decision.weave, previous, &frames[i].data);
        assert_eq!(picture.data, expected, "picture of #{i}");
        let out = comb_current_zoned(
            layout,
            COMB_CORING,
            &picture.data,
            &zones,
            t.telop_excluded,
            t.logo_excluded,
        )
        .unwrap()
        .max_block;
        assert_eq!(traced.entries[i].output_comb, Some(out), "out of #{i}");
    }

    let mut seen = Seen::default();
    let mut previous_state = None;
    for (entry, t) in traced.entries.iter().zip(&traces) {
        let at = format!("#{}", t.index);
        if t.decision.drop {
            assert_eq!(entry.output_comb, None, "{at}");
            seen.drops += 1;
        }
        seen.previous_weaves += usize::from(t.decision.weave == Weave::Previous);

        let period = usize::from(CADENCE_PERIOD);
        let position = |r: usize| ((t.index + period - 1 - r) % period) as u8;
        let phase = t.used.filter(|_| !t.two_two).map(position);
        assert_eq!(t.decision.phase, phase, "phase {at}");
        assert!(!t.decision.drop || phase == Some(DROP_POSITION), "{at}");

        let broke = previous_state.is_some() && previous_state != t.state;
        seen.breaks += usize::from(broke);
        previous_state = t.state;
        assert_eq!(t.lock_break, broke, "lock_break {at}");
        assert_eq!(t.lock_breaks, seen.breaks, "lock_breaks {at}");

        let line = log_line(entry);
        let letter = if t.decision.weave == Weave::Previous {
            "P"
        } else {
            "C"
        };
        assert_eq!(field(&line, "drop"), u8::from(t.decision.drop).to_string());
        assert_eq!(field(&line, "w"), letter, "{line}");
        assert_eq!(field(&line, "cb"), t.lock_breaks.to_string(), "{line}");
        assert_eq!(
            field(&line, "state"),
            t.state.map_or("-".into(), |r| r.to_string()),
            "{line}"
        );
    }
    seen
}

#[test]
fn the_trace_matches_the_pictures_the_ivtc_outputs() {
    let layout = Nv12Layout::packed(256, 192).unwrap();
    let mut total = Seen::default();
    for order in ORDERS {
        for script in scripts() {
            let seen = check(&layout, order, &script);
            total.drops += seen.drops;
            total.previous_weaves += seen.previous_weaves;
            total.breaks += seen.breaks;
        }
    }
    assert!(total.drops > 0);
    assert!(total.previous_weaves > 0);
    assert!(total.breaks > 0);
}
