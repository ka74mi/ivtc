use crate::decision::{CADENCE_PERIOD, Weave};
use crate::features::FieldOrder;
use crate::nv12::Nv12Layout;

const MIN_DIMENSION: u32 = 32;
const SOURCES_PER_CYCLE: u32 = 4;
const CYCLE_FIELDS: [u32; 10] = [0, 0, 1, 1, 1, 2, 2, 3, 3, 3];
const RECT_WIDTH: usize = 12;
const BRIGHT: u8 = 235;
const DARK: u8 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId {
    pub scene: u32,
    pub source: u32,
    pub time: u32,
}

impl FieldId {
    pub fn same_picture(&self, other: &Self) -> bool {
        self.scene == other.scene && self.time == other.time
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    ThreeTwo { phase: u8 },
    TwoTwo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Still,
    Pan { speed: u32 },
    Mouth { runs: &'static [u32] },
}

fn mouth_open(runs: &[u32], offset: u32) -> bool {
    let position = offset % runs.iter().sum::<u32>();
    let mut edge = 0;
    for (index, length) in runs.iter().enumerate() {
        edge += length;
        if position < edge {
            return index % 2 == 1;
        }
    }
    false
}

impl Motion {
    fn time(self, source: u32, offset: u32) -> u32 {
        match self {
            Self::Still => 0,
            Self::Pan { speed } if speed > 0 => source,
            Self::Pan { .. } => 0,
            Self::Mouth { runs } => u32::from(mouth_open(runs, offset)),
        }
    }

    fn speed(self) -> u32 {
        match self {
            Self::Pan { speed } => speed,
            Self::Still | Self::Mouth { .. } => 0,
        }
    }

    fn has_mouth(self) -> bool {
        matches!(self, Self::Mouth { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub cadence: Cadence,
    pub motion: Motion,
    pub scene: u32,
    pub start: u32,
    pub frames: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameTruth {
    pub segment: usize,
    pub first: FieldId,
    pub second: FieldId,
    pub phase: Option<u8>,
    pub weave: Weave,
    pub orphan: bool,
    pub expected_drop: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthFrame {
    pub data: Vec<u8>,
    pub truth: FrameTruth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynthError {
    PictureTooSmall,
    InvalidPhase,
    InvalidMouth,
}

fn first_parity(order: FieldOrder) -> usize {
    match order {
        FieldOrder::TopFirst => 0,
        FieldOrder::BottomFirst => 1,
    }
}

fn locate(cadence: Cadence, k: usize) -> (u32, u32, Option<u8>, Weave) {
    match cadence {
        Cadence::ThreeTwo { phase } => {
            let n = usize::from(phase) + k;
            let period = usize::from(CADENCE_PERIOD);
            let cycle = (n / period) as u32 * SOURCES_PER_CYCLE;
            let j = n % period;
            let weave = if j == 2 || j == 3 {
                Weave::Previous
            } else {
                Weave::Current
            };
            (
                cycle + CYCLE_FIELDS[2 * j],
                cycle + CYCLE_FIELDS[2 * j + 1],
                Some(j as u8),
                weave,
            )
        }
        Cadence::TwoTwo => (k as u32, k as u32, None, Weave::Current),
    }
}

fn field_id(segment: &Segment, offset: u32) -> FieldId {
    let source = segment.start + offset;
    FieldId {
        scene: segment.scene,
        source,
        time: segment.motion.time(source, offset),
    }
}

fn background(scene: u32, x: usize, y: usize, layout: &Nv12Layout) -> u8 {
    let base = 50 + (scene as usize * 23) % 50;
    let (width, height) = (layout.width as usize, layout.height as usize);
    (base + x * 60 / width + y * 40 / height) as u8
}

fn rect_x(id: FieldId, speed: u32, layout: &Nv12Layout, shift: usize) -> usize {
    let range = layout.width as usize - RECT_WIDTH;
    (id.scene as usize * 29 + speed as usize * id.time as usize + shift) % range
}

fn in_mouth(x: usize, y: usize, layout: &Nv12Layout) -> bool {
    let (width, height) = (layout.width as usize, layout.height as usize);
    (width * 3 / 8..width * 5 / 8).contains(&x) && (height * 3 / 8..height * 5 / 8).contains(&y)
}

fn write_row(out: &mut [u8], y: usize, id: FieldId, motion: Motion, layout: &Nv12Layout) {
    let speed = motion.speed();
    let height = layout.height as usize;
    let bright_x = rect_x(id, speed, layout, 0);
    let dark_x = rect_x(id, speed, layout, layout.width as usize / 2);
    let in_bright = (height / 8..height * 3 / 8).contains(&y);
    let in_dark = (height * 5 / 8..height * 7 / 8).contains(&y);
    for (x, px) in out.iter_mut().enumerate() {
        *px = if motion.has_mouth() && id.time == 1 && in_mouth(x, y, layout) {
            DARK
        } else if in_bright && (bright_x..bright_x + RECT_WIDTH).contains(&x) {
            BRIGHT
        } else if in_dark && (dark_x..dark_x + RECT_WIDTH).contains(&x) {
            DARK
        } else {
            background(id.scene, x, y, layout)
        };
    }
}

fn render(
    layout: &Nv12Layout,
    order: FieldOrder,
    motion: Motion,
    first: FieldId,
    second: FieldId,
) -> Vec<u8> {
    let mut data = vec![128u8; layout.frame_size()];
    let stride = layout.stride as usize;
    let width = layout.width as usize;
    let first_parity = first_parity(order);
    for y in 0..layout.height as usize {
        let id = if y % 2 == first_parity { first } else { second };
        write_row(
            &mut data[y * stride..y * stride + width],
            y,
            id,
            motion,
            layout,
        );
    }
    data
}

fn validate(script: &[Segment]) -> Result<(), SynthError> {
    let invalid_phase = script
        .iter()
        .any(|s| matches!(s.cadence, Cadence::ThreeTwo { phase } if phase >= CADENCE_PERIOD));
    if invalid_phase {
        return Err(SynthError::InvalidPhase);
    }
    let invalid_mouth = script.iter().any(|s| {
        matches!(s.motion, Motion::Mouth { runs }
            if runs.is_empty() || runs.len() % 2 != 0 || runs.contains(&0))
    });
    if invalid_mouth {
        return Err(SynthError::InvalidMouth);
    }
    Ok(())
}

pub fn truth(script: &[Segment]) -> Result<Vec<FrameTruth>, SynthError> {
    validate(script)?;

    let mut frames: Vec<FrameTruth> = Vec::new();
    let mut last_first: Option<FieldId> = None;
    for (index, segment) in script.iter().enumerate() {
        let mut prev_second: Option<FieldId> = None;
        for k in 0..segment.frames {
            let (first_offset, second_offset, phase, weave) = locate(segment.cadence, k);
            let first = field_id(segment, first_offset);
            let second = field_id(segment, second_offset);
            frames.push(FrameTruth {
                segment: index,
                first,
                second,
                phase,
                weave,
                orphan: weave == Weave::Previous && prev_second != Some(first),
                expected_drop: last_first == Some(first),
            });
            prev_second = Some(second);
            last_first = Some(first);
        }
    }
    Ok(frames)
}

pub fn generate(
    layout: &Nv12Layout,
    order: FieldOrder,
    script: &[Segment],
) -> Result<Vec<SynthFrame>, SynthError> {
    if layout.width < MIN_DIMENSION || layout.height < MIN_DIMENSION {
        return Err(SynthError::PictureTooSmall);
    }
    let frames = truth(script)?
        .into_iter()
        .map(|truth| SynthFrame {
            data: render(
                layout,
                order,
                script[truth.segment].motion,
                truth.first,
                truth.second,
            ),
            truth,
        })
        .collect();
    Ok(frames)
}

const STRIPE_PERIOD: usize = 24;
const STRIPE_BRIGHT: usize = 12;

fn field_shift(field: usize) -> usize {
    field * 7 + field * field * 13 % 9
}

pub fn overlay_scroll(
    layout: &Nv12Layout,
    order: FieldOrder,
    data: &mut [u8],
    rect: (usize, usize, usize, usize),
    shifts: (usize, usize),
) {
    let stride = layout.stride as usize;
    let first = first_parity(order);
    let (x0, y0, width, height) = rect;
    for y in y0..(y0 + height).min(layout.height as usize) {
        let shift = if y % 2 == first { shifts.0 } else { shifts.1 };
        for x in x0..(x0 + width).min(layout.width as usize) {
            data[y * stride + x] = if (x + shift) % STRIPE_PERIOD < STRIPE_BRIGHT {
                BRIGHT
            } else {
                DARK
            };
        }
    }
}

pub fn overlay_30i(
    layout: &Nv12Layout,
    order: FieldOrder,
    data: &mut [u8],
    rect: (usize, usize, usize, usize),
    frame: usize,
) {
    let shifts = (field_shift(2 * frame), field_shift(2 * frame + 1));
    overlay_scroll(layout, order, data, rect, shifts);
}
