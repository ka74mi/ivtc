use crate::decision::Weave;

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
}

impl Motion {
    pub fn is_moving(self) -> bool {
        matches!(self, Self::Pan { speed } if speed > 0)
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
}
