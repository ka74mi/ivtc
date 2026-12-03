pub const CADENCE_PERIOD: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weave {
    Current,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub weave: Weave,
    pub drop: bool,
    pub phase: Option<u8>,
}
