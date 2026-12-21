use crate::features::FrameFeatures;

pub const CADENCE_PERIOD: u8 = 5;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Weave {
    #[default]
    Current,
    Previous,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Decision {
    pub weave: Weave,
    pub drop: bool,
    pub phase: Option<u8>,
}

pub fn passthrough(features: &[FrameFeatures]) -> Vec<Decision> {
    features
        .iter()
        .map(|_| Decision {
            weave: Weave::Current,
            drop: false,
            phase: None,
        })
        .collect()
}
