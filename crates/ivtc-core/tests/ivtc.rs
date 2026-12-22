use ivtc_core::features::FieldOrder;
use ivtc_core::harness;
use ivtc_core::ivtc::{Ivtc, Picture};
use ivtc_core::nv12::Nv12Layout;
use ivtc_core::overlay::panel_rect;
use ivtc_core::passthrough::SampleMeta;
use ivtc_core::synth::{Cadence, Motion, Segment, SynthFrame, generate};

const ORDERS: [FieldOrder; 2] = [FieldOrder::TopFirst, FieldOrder::BottomFirst];
const FRAMES: usize = 100;
const SOURCES: usize = FRAMES / 5 * 4;
const LOCKED_SOURCE: usize = 24;
const TRAILING: usize = 2;

fn layout() -> Nv12Layout {
    Nv12Layout::packed(96, 64).unwrap()
}

fn render(order: FieldOrder, cadence: Cadence, frames: usize) -> Vec<SynthFrame> {
    let segment = Segment {
        cadence,
        motion: Motion::Pan { speed: 4 },
        scene: 1,
        start: 0,
        frames,
    };
    generate(&layout(), order, &[segment]).unwrap()
}

fn time(index: usize) -> i64 {
    index as i64 * 10_010_000_000 / 30_000
}

fn meta(index: usize) -> SampleMeta {
    SampleMeta {
        time: Some(time(index)),
        length: Some(time(index + 1) - time(index)),
        discontinuity: false,
    }
}

fn run(order: FieldOrder) -> Vec<Picture> {
    let mut ivtc = Ivtc::new(layout(), order);
    let mut out = Vec::new();
    for (i, frame) in render(order, Cadence::ThreeTwo { phase: 0 }, FRAMES)
        .into_iter()
        .enumerate()
    {
        out.extend(ivtc.push(frame.data, meta(i)).unwrap());
    }
    out.extend(ivtc.finish());
    out
}

#[test]
fn output_pictures_are_the_progressive_sources_in_order() {
    for order in ORDERS {
        let sources: Vec<Vec<u8>> = render(order, Cadence::TwoTwo, SOURCES)
            .into_iter()
            .map(|f| f.data)
            .collect();
        let shown: Vec<Vec<u8>> = run(order).into_iter().map(|p| p.data).collect();
        let mut unique = shown.clone();
        unique.dedup();
        assert_eq!(unique, sources);
        let locked = shown.len() - (SOURCES - LOCKED_SOURCE);
        assert_eq!(shown[locked..], sources[LOCKED_SOURCE..]);
    }
}

#[test]
fn output_times_are_contiguous_and_settle_at_24000_1001() {
    let out = run(FieldOrder::TopFirst);
    assert_eq!(out[0].meta.time, Some(0));
    for pair in out.windows(2) {
        let end = pair[0].meta.time.unwrap() + pair[0].meta.length.unwrap();
        assert_eq!(pair[1].meta.time, Some(end));
    }
    let last = out.last().unwrap().meta;
    assert_eq!(last.time.unwrap() + last.length.unwrap(), time(FRAMES));
    for picture in &out[out.len() - 40..out.len() - TRAILING] {
        let length = picture.meta.length.unwrap();
        assert!((417_082..=417_085).contains(&length), "{length}");
    }
}

#[test]
fn a_discontinuity_flushes_the_held_frames_and_starts_over() {
    let order = FieldOrder::TopFirst;
    let frames = render(order, Cadence::ThreeTwo { phase: 0 }, 50);
    let mut ivtc = Ivtc::new(layout(), order);
    for (i, frame) in frames.iter().enumerate() {
        ivtc.push(frame.data.clone(), meta(i)).unwrap();
    }
    let jumped = SampleMeta {
        discontinuity: true,
        ..meta(1000)
    };
    let flushed = ivtc.push(frames[0].data.clone(), jumped).unwrap();
    assert!(flushed.iter().all(|p| p.meta.time.unwrap() < time(50)));
    let rest = ivtc.finish();
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].meta, jumped);
}

fn run_large(overlay: bool) -> (Vec<Picture>, Vec<String>) {
    let layout = Nv12Layout::packed(800, 360).unwrap();
    let order = FieldOrder::TopFirst;
    let segment = Segment {
        cadence: Cadence::ThreeTwo { phase: 0 },
        motion: Motion::Pan { speed: 4 },
        scene: 1,
        start: 0,
        frames: 60,
    };
    let mut ivtc = Ivtc::new(layout, order).with_overlay(overlay);
    let mut out = Vec::new();
    for (i, frame) in generate(&layout, order, &[segment])
        .unwrap()
        .into_iter()
        .enumerate()
    {
        out.extend(ivtc.push(frame.data, meta(i)).unwrap());
    }
    out.extend(ivtc.finish());
    (out, ivtc.take_log())
}

#[test]
fn the_overlay_changes_neither_the_times_nor_the_picture_outside_the_panel() {
    let layout = Nv12Layout::packed(800, 360).unwrap();
    let (x, y, w, h) = panel_rect(&layout).unwrap();
    let (plain, plain_log) = run_large(false);
    let (shown, log) = run_large(true);
    assert!(plain_log.is_empty());
    assert_eq!(log.len(), 60);
    assert!(log[0].starts_with("ivtc #0 "));
    assert_eq!(plain.len(), shown.len());
    for (a, b) in plain.iter().zip(&shown) {
        assert_eq!(a.meta, b.meta);
        let stride = layout.stride as usize;
        let luma = |p: &Picture, col: usize, row: usize| p.data[row * stride + col];
        let outside = (0..layout.height as usize)
            .flat_map(|row| (0..layout.width as usize).map(move |col| (col, row)))
            .filter(|&(col, row)| !(x..x + w).contains(&col) || !(y..y + h).contains(&row));
        assert!(
            outside
                .into_iter()
                .all(|(c, r)| luma(a, c, r) == luma(b, c, r))
        );
    }
    assert!(plain.iter().zip(&shown).all(|(a, b)| a.data != b.data));
}

#[test]
fn recording_without_overlay_logs_the_same_lines_and_leaves_pictures_clean() {
    let layout = Nv12Layout::packed(1440, 1080).unwrap();
    assert!(panel_rect(&layout).is_some());
    let script = [Segment {
        cadence: Cadence::ThreeTwo { phase: 0 },
        motion: Motion::Pan { speed: 4 },
        scene: 0,
        start: 0,
        frames: 12,
    }];
    let frames = generate(&layout, FieldOrder::TopFirst, &script).unwrap();
    let execute = |record: bool, overlay: bool| {
        let mut ivtc = Ivtc::new(layout, FieldOrder::TopFirst)
            .with_record(record)
            .with_overlay(overlay);
        let mut pictures = Vec::new();
        for (index, frame) in frames.iter().enumerate() {
            let pushed = ivtc.push(frame.data.clone(), harness::meta(index));
            pictures.extend(pushed.unwrap());
        }
        pictures.extend(ivtc.finish());
        (pictures, ivtc.take_log())
    };

    let (plain, silent) = execute(false, false);
    let (recorded, log) = execute(true, false);
    let (drawn, drawn_log) = execute(false, true);

    assert!(silent.is_empty());
    assert_eq!(log.len(), frames.len());
    assert_eq!(log, drawn_log);
    assert!(recorded == plain);
    assert!(drawn != plain);
}
