use std::collections::VecDeque;

use crate::decision::{Decision, Weave};
use crate::detector::{COMB_THRESHOLD, Comb, FrameTrace, PERIOD, SCORE_CAP};
use crate::font::{GLYPH_WIDTH, glyph};
use crate::nv12::Nv12Layout;

pub const COLUMNS: usize = 64;

const CELL: usize = 10;
const BAR: usize = 8;
const PAD: usize = 8;
const LABEL: usize = 72;
const MARGIN: usize = 16;
const TEXT: usize = 16;
const TEXT_SCALE: usize = 2;
const COMB: usize = 22;
const SCORE: usize = 8;
const LOCK: usize = 14;
const SCORE_CELL: usize = SCORE - 2;
const ROW: usize = 16;
const MARKER: usize = 4;

const COMB_Y: usize = PAD + 2 * TEXT + 4;
const PREVIOUS_Y: usize = COMB_Y + COMB + 2;
const SCORE_Y: usize = PREVIOUS_Y + COMB + 2;
const LOCK_Y: usize = SCORE_Y + PERIOD * SCORE + 2;
const MARK_Y: usize = LOCK_Y + LOCK + 2;
const ZONE_Y: usize = MARK_Y + ROW + 2;
const WEAVE_Y: usize = ZONE_Y + ROW + 2;
const DROP_Y: usize = WEAVE_Y + ROW + 2;
const OUT_Y: usize = DROP_Y + ROW + 2;
const PANEL_W: usize = PAD * 2 + LABEL + COLUMNS * CELL;
const PANEL_H: usize = OUT_Y + COMB + PAD;

const COMB_FULL: f64 = 2.0;
const HISTORY_MAX: usize = COLUMNS + 8;

type Rgb = (u8, u8, u8);

const AMBER: Rgb = (240, 170, 40);
const AMBER_DIM: Rgb = (110, 80, 30);
const BLUE: Rgb = (80, 150, 255);
const BLUE_DIM: Rgb = (40, 70, 120);
const RED: Rgb = (235, 60, 60);
const MAGENTA: Rgb = (220, 70, 220);
const MAGENTA_DIM: Rgb = (100, 40, 100);
const CYAN: Rgb = (60, 210, 220);
const LIME: Rgb = (150, 220, 60);
const LIME_DIM: Rgb = (70, 100, 30);
const WHITE: Rgb = (240, 240, 240);
const OFF: Rgb = (50, 50, 50);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub trace: FrameTrace,
    pub time: Option<i64>,
    pub output_comb: Option<f64>,
}

pub fn remember(history: &mut VecDeque<Entry>, entry: Entry) {
    if history.len() == HISTORY_MAX {
        history.pop_front();
    }
    history.push_back(entry);
}

pub fn panel_rect(layout: &Nv12Layout) -> Option<(usize, usize, usize, usize)> {
    let (width, height) = (layout.width as usize, layout.height as usize);
    if width < PANEL_W + 2 * MARGIN || height < PANEL_H + 2 * MARGIN {
        return None;
    }
    Some((MARGIN, (height - PANEL_H - MARGIN) & !1, PANEL_W, PANEL_H))
}

fn yuv((r, g, b): Rgb) -> (u8, u8, u8) {
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let clamp = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    (
        clamp(16.0 + 0.1826 * r + 0.6142 * g + 0.0620 * b),
        clamp(128.0 - 0.1006 * r - 0.3386 * g + 0.4392 * b),
        clamp(128.0 + 0.4392 * r - 0.3989 * g - 0.0403 * b),
    )
}

fn gray(level: u8) -> Rgb {
    (level, level, level)
}

struct Canvas<'a> {
    data: &'a mut [u8],
    stride: usize,
    uv_offset: usize,
}

impl Canvas<'_> {
    fn luma(&mut self, x: usize, y: usize, w: usize, h: usize, value: u8) {
        for row in y..y + h {
            let start = row * self.stride + x;
            self.data[start..start + w].fill(value);
        }
    }

    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, rgb: Rgb) {
        let (luma, u, v) = yuv(rgb);
        self.luma(x, y, w, h, luma);
        for row in y / 2..(y + h) / 2 {
            let start = self.uv_offset + row * self.stride + x;
            for pair in self.data[start..start + w].as_chunks_mut::<2>().0 {
                *pair = [u, v];
            }
        }
    }

    fn dim(&mut self, x: usize, y: usize, w: usize, h: usize) {
        for row in y..y + h {
            let start = row * self.stride + x;
            for value in &mut self.data[start..start + w] {
                *value = *value / 4 + 12;
            }
        }
        for row in y / 2..(y + h) / 2 {
            let start = self.uv_offset + row * self.stride + x;
            self.data[start..start + w].fill(128);
        }
    }

    fn text(&mut self, x: usize, y: usize, text: &str, scale: usize) {
        for (i, c) in text.chars().enumerate() {
            let Some(rows) = glyph(c) else { continue };
            let left = x + i * (GLYPH_WIDTH + 1) * scale;
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..GLYPH_WIDTH {
                    if bits >> (GLYPH_WIDTH - 1 - col) & 1 == 1 {
                        self.luma(left + col * scale, y + row * scale, scale, scale, 235);
                    }
                }
            }
        }
    }

    fn bar(&mut self, x: usize, row_y: usize, value: f64, rgb: Rgb) {
        let height = ((value.clamp(0.0, COMB_FULL) / COMB_FULL * COMB as f64) as usize) & !1;
        if height > 0 {
            self.fill(x, row_y + COMB - height, BAR, height, rgb);
        }
    }
}

fn number(value: Option<f64>, precision: usize) -> String {
    value.map_or_else(|| "-".into(), |v| format!("{v:.precision$}"))
}

fn index_or_dash(value: Option<usize>) -> String {
    value.map_or_else(|| "-".into(), |v| v.to_string())
}

fn side(comb: Option<Comb>) -> &'static str {
    match comb {
        Some(Comb::Current) => "C",
        Some(Comb::Previous) => "P",
        None => "-",
    }
}

fn weave_letter(weave: Weave) -> &'static str {
    match weave {
        Weave::Current => "C",
        Weave::Previous => "P",
    }
}

fn seconds(time: Option<i64>) -> Option<f64> {
    time.map(|t| t as f64 / 1e7)
}

pub fn log_line(entry: &Entry) -> String {
    let Entry {
        trace,
        time,
        output_comb,
    } = *entry;
    let FrameTrace {
        index,
        comb_c,
        comb_p,
        mean_c,
        mean_p,
        sad,
        threshold,
        event,
        scene_change,
        scene_change_clustered,
        scores,
        state,
        expected: _,
        fits,
        kind,
        lock_break: _,
        lock_breaks,
        telop_excluded,
        telop_evidence,
        logo_excluded,
        logo_evidence,
        two_two,
        used,
        weave_by_lock,
        decision: Decision { weave, drop, phase },
    } = trace;
    let scores: Vec<String> = scores.iter().map(|s| format!("{s:.1}")).collect();
    format!(
        "ivtc #{} t={} c={} p={} mc={} mp={} sad={} thr={} ev={} sc={} scc={} state={} used={} pos={} fit={} kind={} cb={} tl={} lg={} tt={} w={} wl={} drop={} out={} s={}",
        index,
        number(seconds(time), 3),
        number(Some(comb_c), 3),
        number(comb_p, 3),
        number(Some(mean_c), 3),
        number(mean_p, 3),
        number(sad, 2),
        number(threshold, 2),
        side(event),
        u8::from(scene_change),
        u8::from(scene_change_clustered),
        index_or_dash(state),
        index_or_dash(used),
        index_or_dash(phase.map(usize::from)),
        fits.map_or("-", |f| if f { "1" } else { "0" }),
        side(kind),
        lock_breaks,
        u8::from(telop_excluded) + u8::from(telop_evidence),
        u8::from(logo_excluded) + u8::from(logo_evidence),
        u8::from(two_two),
        weave_letter(weave),
        u8::from(weave_by_lock),
        u8::from(drop),
        number(output_comb, 3),
        scores.join(","),
    )
}

fn header(entry: &Entry) -> [String; 2] {
    let Entry {
        trace,
        time,
        output_comb,
    } = *entry;
    let FrameTrace {
        index,
        comb_c,
        comb_p,
        mean_c: _,
        mean_p: _,
        sad: _,
        threshold,
        event,
        scene_change,
        scene_change_clustered,
        scores: _,
        state,
        expected: _,
        fits,
        kind: _,
        lock_break: _,
        lock_breaks,
        telop_excluded,
        telop_evidence: _,
        logo_excluded,
        logo_evidence: _,
        two_two,
        used: _,
        weave_by_lock: _,
        decision: Decision { weave, drop, phase },
    } = trace;
    let mut first = format!(
        "#{} T={} LOCK={} CB={} POS={} W={}",
        index,
        number(seconds(time), 1),
        index_or_dash(state),
        lock_breaks,
        index_or_dash(phase.map(usize::from)),
        weave_letter(weave),
    );
    for (on, word) in [
        (drop, " DROP"),
        (scene_change, " SC"),
        (scene_change_clustered, " CL"),
        (telop_excluded, " TLP"),
        (logo_excluded, " LOGO"),
        (two_two, " 2:2"),
    ] {
        if on {
            first.push_str(word);
        }
    }
    let second = format!(
        "C={} P={} OUT={} THR={} EV={} FIT={}",
        number(Some(comb_c), 2),
        number(comb_p, 2),
        number(output_comb, 2),
        number(threshold, 2),
        side(event),
        fits.map_or("-", |f| if f { "OK" } else { "NG" }),
    );
    [first, second]
}

fn tint(level: u8, rgb: Rgb) -> Rgb {
    let scale = |c: u8| (u16::from(c) * u16::from(level) / 255) as u8;
    (scale(rgb.0), scale(rgb.1), scale(rgb.2))
}

pub fn draw(data: &mut [u8], layout: &Nv12Layout, history: &VecDeque<Entry>, current: usize) {
    let Some((px, py, pw, ph)) = panel_rect(layout) else {
        return;
    };
    let Some(latest) = history.back().map(|e| e.trace.index) else {
        return;
    };
    if data.len() < layout.frame_size() {
        return;
    }
    let mut cv = Canvas {
        data,
        stride: layout.stride as usize,
        uv_offset: layout.uv_offset(),
    };
    cv.dim(px, py, pw, ph);

    let first = latest.saturating_sub(COLUMNS - 1);
    let (gx, y) = (px + PAD + LABEL, |row: usize| py + row);

    if let Some(entry) = history.iter().find(|e| e.trace.index == current) {
        for (i, line) in header(entry).iter().enumerate() {
            cv.text(px + PAD, y(PAD + i * TEXT), line, TEXT_SCALE);
        }
    }
    let label = |cv: &mut Canvas, row: usize, height: usize, scale: usize, text: &str| {
        let top = (height - GLYPH_HEIGHT_PX * scale) / 2;
        cv.text(px + PAD, y(row + top), text, scale);
    };
    label(&mut cv, COMB_Y, COMB, 2, "C COMB");
    label(&mut cv, PREVIOUS_Y, COMB, 2, "P COMB");
    for r in 0..PERIOD {
        label(&mut cv, SCORE_Y + r * SCORE, SCORE, 1, &format!("R{r}"));
    }
    label(&mut cv, LOCK_Y, LOCK, 2, "LOCK");
    label(&mut cv, MARK_Y, ROW, 2, "SC/2:2");
    label(&mut cv, ZONE_Y, ROW, 2, "TLP/LG");
    label(&mut cv, WEAVE_Y, ROW, 2, "WEAVE");
    label(&mut cv, DROP_Y, ROW, 2, "DROP");
    label(&mut cv, OUT_Y, COMB, 2, "OUT");

    let line = (COMB_THRESHOLD / COMB_FULL * COMB as f64) as usize & !1;
    for row in [COMB_Y, PREVIOUS_Y, OUT_Y] {
        cv.luma(gx, y(row + COMB - line), COLUMNS * CELL, 1, 90);
    }

    for entry in history.iter().filter(|e| e.trace.index >= first) {
        let Entry {
            trace,
            time: _,
            output_comb,
        } = *entry;
        let FrameTrace {
            index,
            comb_c,
            comb_p,
            mean_c: _,
            mean_p: _,
            sad: _,
            threshold: _,
            event,
            scene_change,
            scene_change_clustered,
            scores,
            state,
            expected,
            fits,
            kind: _,
            lock_break,
            lock_breaks: _,
            telop_excluded,
            telop_evidence,
            logo_excluded,
            logo_evidence,
            two_two,
            used: _,
            weave_by_lock,
            decision:
                Decision {
                    weave,
                    drop,
                    phase: _,
                },
        } = trace;
        let x = gx + (index - first) * CELL;

        let c_color = if event == Some(Comb::Current) {
            AMBER
        } else {
            AMBER_DIM
        };
        let p_color = if event == Some(Comb::Previous) {
            BLUE
        } else {
            BLUE_DIM
        };
        cv.bar(x, y(COMB_Y), comb_c, c_color);
        if let Some(p) = comb_p {
            cv.bar(x, y(PREVIOUS_Y), p, p_color);
        }
        match expected {
            Some(Comb::Current) => cv.fill(x, y(COMB_Y), BAR, MARKER, WHITE),
            Some(Comb::Previous) => cv.fill(x, y(PREVIOUS_Y), BAR, MARKER, WHITE),
            None => {}
        }
        if fits == Some(false) {
            let row = if event == Some(Comb::Current) {
                COMB_Y
            } else {
                PREVIOUS_Y
            };
            cv.fill(x, y(row + COMB - MARKER), BAR, MARKER, RED);
        }

        for (r, score) in scores.iter().enumerate() {
            let level = (24.0 + 231.0 * (score / SCORE_CAP).clamp(0.0, 1.0)) as u8;
            let rgb = if state == Some(r) {
                tint(level, (70, 230, 120))
            } else {
                gray(level)
            };
            cv.fill(x, y(SCORE_Y + r * SCORE), BAR, SCORE_CELL, rgb);
        }

        if let Some(lock) = state {
            cv.fill(x, y(LOCK_Y), BAR, LOCK, gray(90));
            cv.text(x + 2, y(LOCK_Y + 3), &lock.to_string(), 1);
        }
        if lock_break {
            cv.fill(x, y(LOCK_Y), 2, LOCK, RED);
        }
        if scene_change {
            let rgb = if scene_change_clustered {
                MAGENTA_DIM
            } else {
                MAGENTA
            };
            cv.fill(x, y(MARK_Y), BAR, ROW / 2, rgb);
        }
        if two_two {
            cv.fill(x, y(MARK_Y + ROW / 2), BAR, ROW / 2, CYAN);
        }
        let zone = |excluded: bool, evidence: bool| match (excluded, evidence) {
            (false, _) => OFF,
            (true, false) => LIME_DIM,
            (true, true) => LIME,
        };
        cv.fill(
            x,
            y(ZONE_Y),
            BAR,
            ROW / 2,
            zone(telop_excluded, telop_evidence),
        );
        cv.fill(
            x,
            y(ZONE_Y + ROW / 2),
            BAR,
            ROW / 2,
            zone(logo_excluded, logo_evidence),
        );
        let weave = match (weave, weave_by_lock) {
            (Weave::Current, false) => AMBER,
            (Weave::Current, true) => AMBER_DIM,
            (Weave::Previous, false) => BLUE,
            (Weave::Previous, true) => BLUE_DIM,
        };
        cv.fill(x, y(WEAVE_Y), BAR, ROW, weave);
        cv.fill(x, y(DROP_Y), BAR, ROW, if drop { RED } else { OFF });
        if let Some(out) = output_comb {
            let rgb = if out > COMB_THRESHOLD { RED } else { gray(160) };
            cv.bar(x, y(OUT_Y), out, rgb);
        }
    }

    if let Some(column) = current.checked_sub(first) {
        let (x, top, height) = (gx + column * CELL, y(COMB_Y - 2), OUT_Y + COMB + 2 - COMB_Y);
        cv.fill(x, top, CELL, 2, WHITE);
        cv.fill(x, top + height - 2, CELL, 2, WHITE);
        cv.fill(x, top, 2, height, WHITE);
        cv.fill(x + CELL - 2, top, 2, height, WHITE);
    }
}

const GLYPH_HEIGHT_PX: usize = crate::font::GLYPH_HEIGHT;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::FieldOrder;
    use crate::harness::run;
    use crate::synth::{Cadence, Motion, Segment, generate};

    fn entry(index: usize) -> Entry {
        Entry {
            trace: FrameTrace {
                index,
                comb_c: 1.4,
                comb_p: Some(0.2),
                mean_c: 0.5,
                mean_p: Some(0.1),
                sad: Some(3.0),
                threshold: Some(0.6),
                event: Some(Comb::Current),
                scene_change: index.is_multiple_of(17),
                scene_change_clustered: index.is_multiple_of(34),
                scores: [0.0, 3.0, 16.0, 9.5, 1.0],
                state: Some(2),
                fits: Some(!index.is_multiple_of(3)),
                kind: Some(Comb::Current),
                lock_break: index.is_multiple_of(13),
                lock_breaks: index / 13,
                telop_excluded: index.is_multiple_of(7),
                telop_evidence: index.is_multiple_of(14),
                logo_excluded: index.is_multiple_of(5),
                logo_evidence: index.is_multiple_of(10),
                two_two: index.is_multiple_of(11),
                used: Some(2),
                weave_by_lock: true,
                decision: Decision {
                    weave: Weave::Previous,
                    drop: index % 5 == 2,
                    phase: Some((index % 5) as u8),
                },
                ..FrameTrace::default()
            },
            time: Some(index as i64 * 333_667),
            output_comb: Some(0.7),
        }
    }

    fn history(count: usize) -> VecDeque<Entry> {
        let mut history = VecDeque::new();
        for index in 0..count {
            remember(&mut history, entry(index));
        }
        history
    }

    fn inside(rect: (usize, usize, usize, usize), x: usize, y: usize) -> bool {
        let (px, py, pw, ph) = rect;
        (px..px + pw).contains(&x) && (py..py + ph).contains(&y)
    }

    #[test]
    fn drawing_changes_only_the_panel() {
        let layout = Nv12Layout::packed(1280, 720).unwrap();
        let rect = panel_rect(&layout).unwrap();
        let blank: Vec<u8> = (0..layout.frame_size()).map(|i| (i % 200) as u8).collect();
        let mut drawn = blank.clone();
        draw(&mut drawn, &layout, &history(100), 99);

        let stride = layout.stride as usize;
        let height = layout.height as usize;
        let mut changed_inside = 0;
        for (i, (a, b)) in blank.iter().zip(&drawn).enumerate() {
            let (x, row) = (i % stride, i / stride);
            let in_panel = if row < height {
                inside(rect, x, row)
            } else {
                inside(rect, x, (row - height) * 2)
            };
            if a != b {
                assert!(in_panel, "byte {i} changed outside the panel");
                changed_inside += 1;
            }
        }
        assert!(changed_inside > 10_000);
    }

    #[test]
    fn the_zone_row_marks_excluded_frames_and_dims_the_hold() {
        let layout = Nv12Layout::packed(1280, 720).unwrap();
        let (px, py, _, _) = panel_rect(&layout).unwrap();
        let mut drawn = vec![0u8; layout.frame_size()];
        draw(&mut drawn, &layout, &history(100), 99);
        let first = 99 - (COLUMNS - 1);
        let luma = |index: usize, offset: usize| {
            let x = px + PAD + LABEL + (index - first) * CELL + 1;
            drawn[(py + ZONE_Y + offset) * layout.stride as usize + x]
        };
        let top = ROW / 4;
        let bottom = ROW * 3 / 4;
        let telop = [luma(42, top), luma(49, top), luma(43, top)];
        let logo = [luma(40, bottom), luma(45, bottom), luma(41, bottom)];
        for [evidence, hold, none] in [telop, logo] {
            assert!(evidence > hold && hold > none, "{evidence} {hold} {none}");
        }
    }

    #[test]
    fn a_picture_that_cannot_hold_the_panel_is_left_alone() {
        let layout = Nv12Layout::packed(640, 360).unwrap();
        assert_eq!(panel_rect(&layout), None);
        let blank = vec![7u8; layout.frame_size()];
        let mut drawn = blank.clone();
        draw(&mut drawn, &layout, &history(100), 99);
        assert_eq!(drawn, blank);
    }

    #[test]
    fn the_history_keeps_only_the_most_recent_frames() {
        let history = history(500);
        assert_eq!(history.len(), HISTORY_MAX);
        assert_eq!(history.back().unwrap().trace.index, 499);
    }

    #[test]
    fn a_log_line_carries_what_the_panel_shows() {
        let line = log_line(&entry(7));
        for part in [
            "ivtc #7 ",
            "t=0.234 ",
            "c=1.400 ",
            "p=0.200 ",
            "ev=C ",
            "state=2 ",
            "pos=2 ",
            "fit=1 ",
            "cb=0 ",
            "w=P ",
            "wl=1 ",
            "drop=1 ",
            "out=0.700 ",
            "s=0.0,3.0,16.0,9.5,1.0",
        ] {
            assert!(line.contains(part), "{part} in {line}");
        }
    }

    #[test]
    fn the_header_names_the_frame_and_flags() {
        let [first, second] = header(&entry(17));
        assert_eq!(first, "#17 T=0.6 LOCK=2 CB=1 POS=2 W=P DROP SC");
        assert_eq!(second, "C=1.40 P=0.20 OUT=0.70 THR=0.60 EV=C FIT=OK");
    }

    fn segment(phase: u8, start: u32, frames: usize) -> Segment {
        Segment {
            cadence: Cadence::ThreeTwo { phase },
            motion: Motion::Pan { speed: 4 },
            scene: 1,
            start,
            frames,
        }
    }

    fn real_entries(layout: &Nv12Layout, segments: &[Segment]) -> Vec<Entry> {
        let order = FieldOrder::TopFirst;
        let frames = generate(layout, order, segments).unwrap();
        run(layout, order, &frames, true).entries
    }

    fn assert_panel_mirrors_trace(layout: &Nv12Layout, entries: &[Entry]) {
        let mut history = VecDeque::new();
        for entry in entries {
            remember(&mut history, *entry);
        }
        let latest = entries.last().unwrap().trace.index;
        let first = latest.saturating_sub(COLUMNS - 1);
        let mut data = vec![16u8; layout.frame_size()];
        draw(&mut data, layout, &history, latest);

        let (px, py, _, _) = panel_rect(layout).unwrap();
        let stride = layout.stride as usize;
        let probe = |index: usize, row: usize, dx: usize, dy: usize| {
            let x = px + PAD + LABEL + (index - first) * CELL + dx;
            let y = py + row + dy;
            let chroma = layout.uv_offset() + y / 2 * stride + (x & !1);
            (data[y * stride + x], data[chroma], data[chroma + 1])
        };
        let red = |(_, _, v): (u8, u8, u8)| v > 180;
        let blue = |(_, u, _): (u8, u8, u8)| u > 128;
        let white = |(luma, u, v): (u8, u8, u8)| luma > 200 && u == 128 && v == 128;

        for Entry { trace: t, .. } in entries.iter().filter(|e| e.trace.index >= first) {
            let at = format!("#{}", t.index);
            assert_eq!(
                red(probe(t.index, LOCK_Y, 0, 2)),
                t.lock_break,
                "break {at}"
            );
            assert_eq!(
                red(probe(t.index, DROP_Y, 4, 8)),
                t.decision.drop,
                "drop {at}"
            );
            assert_eq!(
                blue(probe(t.index, WEAVE_Y, 4, 8)),
                t.decision.weave == Weave::Previous,
                "weave {at}"
            );
            for (row, side) in [(COMB_Y, Comb::Current), (PREVIOUS_Y, Comb::Previous)] {
                assert_eq!(
                    white(probe(t.index, row, 4, 1)),
                    t.expected == Some(side),
                    "expected {side:?} {at}"
                );
            }
        }
    }

    #[test]
    fn acquiring_the_lock_draws_no_break_line() {
        let layout = Nv12Layout::packed(800, 360).unwrap();
        let entries = real_entries(&layout, &[segment(0, 0, 60)]);
        assert!(entries.iter().any(|e| e.trace.state.is_some()));
        assert!(entries.iter().all(|e| !e.trace.lock_break));
        assert_panel_mirrors_trace(&layout, &entries);
    }

    #[test]
    fn a_phase_change_draws_the_break_line_and_the_panel_follows_the_trace() {
        let layout = Nv12Layout::packed(800, 360).unwrap();
        let entries = real_entries(&layout, &[segment(0, 0, 30), segment(2, 30, 30)]);
        assert!(entries.iter().any(|e| e.trace.lock_break));
        assert!(entries.iter().any(|e| e.trace.decision.drop));
        assert!(entries.iter().any(|e| e.trace.expected.is_some()));
        assert_panel_mirrors_trace(&layout, &entries);
    }
}
