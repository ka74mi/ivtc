use std::collections::VecDeque;

use crate::decision::{CADENCE_PERIOD, Decision, Weave};
use crate::features::{CombScore, DetectionFeatures, FrameFeatures, LOGO, TELOP, ZonedFeatures};

pub const LOOKAHEAD: usize = 31;
pub const COMB_CORING: u8 = 4;

pub const PERIOD: usize = CADENCE_PERIOD as usize;
pub const DROP_POSITION: u8 = 2;

pub const COMB_THRESHOLD: f64 = 0.6;
const FLOOR_RATIO: f64 = 2.0;
const FLOOR_FRAMES: usize = 20;
const FLOOR_MIN_FRAMES: usize = 5;

const MAX_MARGIN: f64 = 0.15;
const MEAN_MARGIN: f64 = 0.10;

const SC_MIN_SAD: f64 = 20.0;
const SC_RATIO: f64 = 3.0;
const SC_BASE_FRAMES: usize = 8;
const SC_DECAY: f64 = 0.5;
const SC_CLUSTER_FRAMES: usize = 45;

const HIT_SCORE: f64 = 1.0;
const MISS_SCORE: f64 = 2.0;
pub const SCORE_CAP: f64 = 16.0;
const LOCK_MARGIN: f64 = 4.0;

pub const ZONE_HOLD_FRAMES: usize = 15;

const TWO_TWO_COUNT: usize = 8;
const MIN_DROP_GAP: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comb {
    Current,
    Previous,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameTrace {
    pub index: usize,
    pub comb_c: f64,
    pub comb_p: Option<f64>,
    pub mean_c: f64,
    pub mean_p: Option<f64>,
    pub sad: Option<f64>,
    pub threshold: Option<f64>,
    pub event: Option<Comb>,
    pub scene_change: bool,
    pub scene_change_clustered: bool,
    pub scores: [f64; PERIOD],
    pub state: Option<usize>,
    pub expected: Option<Comb>,
    pub fits: Option<bool>,
    pub kind: Option<Comb>,
    pub lock_break: bool,
    pub lock_breaks: usize,
    pub telop_excluded: bool,
    pub telop_evidence: bool,
    pub logo_excluded: bool,
    pub logo_evidence: bool,
    pub two_two: bool,
    pub used: Option<usize>,
    pub weave_by_lock: bool,
    pub decision: Decision,
}

struct Pending {
    weave: Option<Weave>,
    trace: FrameTrace,
    lock: Option<Option<usize>>,
}

pub fn expected_comb(lock: usize, index: usize) -> Option<Comb> {
    match (index + PERIOD - 1 - lock) % PERIOD {
        2 | 3 => Some(Comb::Current),
        0 | 1 => Some(Comb::Previous),
        _ => None,
    }
}

#[derive(Default)]
pub struct Detector {
    next_index: usize,
    sads: VecDeque<Option<f64>>,
    floor_c: VecDeque<f64>,
    floor_p: VecDeque<f64>,
    scores: [f64; PERIOD],
    lock: Option<usize>,
    run_start: usize,
    run_count: usize,
    two_two: bool,
    pending: VecDeque<Pending>,
    last_drop: Option<usize>,
    lock_breaks: usize,
    last_scene_change: Option<usize>,
    zone_until: [Option<usize>; 2],
}

fn difference(c: f64, p: f64) -> f64 {
    if c + p == 0.0 { 0.0 } else { (c - p) / (c + p) }
}

fn relative(c: CombScore, p: CombScore) -> Option<Comb> {
    [
        (difference(c.max_block, p.max_block), MAX_MARGIN),
        (difference(c.mean, p.mean), MEAN_MARGIN),
    ]
    .into_iter()
    .find_map(|(d, margin)| {
        if d > margin {
            Some(Comb::Current)
        } else if d < -margin {
            Some(Comb::Previous)
        } else {
            None
        }
    })
}

fn evidence(f: &DetectionFeatures) -> Option<Weave> {
    let p = f.comb_p?;
    let max = difference(f.comb_c.max_block, p.max_block);
    if max > MAX_MARGIN {
        return Some(Weave::Previous);
    }
    if max < -MAX_MARGIN {
        return Some(Weave::Current);
    }
    let mean = difference(f.comb_c.mean, p.mean);
    if mean > MEAN_MARGIN {
        Some(Weave::Previous)
    } else if mean < -MEAN_MARGIN {
        Some(Weave::Current)
    } else {
        None
    }
}

fn predicted_weave(position: Option<u8>) -> Weave {
    match position {
        Some(2 | 3) => Weave::Previous,
        _ => Weave::Current,
    }
}

fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut sorted: Vec<f64> = values.collect();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    match sorted.len() {
        0 => None,
        n if n % 2 == 1 => Some(sorted[mid]),
        _ => Some((sorted[mid - 1] + sorted[mid]) / 2.0),
    }
}

fn push_bounded<T>(queue: &mut VecDeque<T>, value: T, capacity: usize) {
    if queue.len() == capacity {
        queue.pop_front();
    }
    queue.push_back(value);
}

impl Detector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_traced(
        &mut self,
        features: impl Into<ZonedFeatures>,
    ) -> Option<(Decision, FrameTrace)> {
        let zoned: ZonedFeatures = features.into();
        let index = self.next_index;
        self.next_index += 1;

        let scene_change = self.scene_change(zoned.sad_frame);
        let (excluded, hit) = self.update_zones(index, &zoned, scene_change);
        let features = zoned.combine(excluded[0], excluded[1]);
        let features = &features;
        let mut clustered = false;
        if scene_change {
            self.finalize_pending();
            clustered = self
                .last_scene_change
                .is_some_and(|last| index - last <= SC_CLUSTER_FRAMES);
            self.last_scene_change = Some(index);
            if !clustered {
                for score in &mut self.scores {
                    *score *= SC_DECAY;
                }
            }
        }

        let (threshold, event) = self.comb_event(features);
        let event = event.filter(|_| !scene_change);
        let lock_break = self.update_lock(index, event);

        let trace = FrameTrace {
            index,
            comb_c: features.comb_c.max_block,
            comb_p: features.comb_p.map(|p| p.max_block),
            mean_c: features.comb_c.mean,
            mean_p: features.comb_p.map(|p| p.mean),
            sad: features.sad_frame,
            threshold,
            event,
            scene_change,
            scene_change_clustered: clustered,
            scores: self.scores,
            state: self.lock,
            expected: self.lock.and_then(|lock| expected_comb(lock, index)),
            fits: event
                .zip(self.lock)
                .map(|(e, lock)| expected_comb(lock, index) == Some(e)),
            kind: None,
            lock_break,
            lock_breaks: self.lock_breaks,
            telop_excluded: excluded[0],
            telop_evidence: hit[0],
            logo_excluded: excluded[1],
            logo_evidence: hit[1],
            ..FrameTrace::default()
        };
        self.pending.push_back(Pending {
            weave: evidence(features),
            trace,
            lock: None,
        });
        let kind = self.update_two_two(index, features, scene_change);
        if let Some(frame) = self.pending.back_mut() {
            frame.trace.kind = kind;
        }

        if self.pending.len() > LOOKAHEAD {
            self.pop()
        } else {
            None
        }
    }

    pub fn flush_traced(mut self) -> Vec<(Decision, FrameTrace)> {
        std::iter::from_fn(|| self.pop()).collect()
    }

    fn scene_change(&mut self, sad: Option<f64>) -> bool {
        let base = median(self.sads.iter().flatten().copied()).unwrap_or(0.0);
        push_bounded(&mut self.sads, sad, SC_BASE_FRAMES);
        sad.is_some_and(|s| s >= SC_MIN_SAD && s >= SC_RATIO * (base + 1.0))
    }

    fn update_zones(
        &mut self,
        index: usize,
        f: &ZonedFeatures,
        scene_change: bool,
    ) -> ([bool; 2], [bool; 2]) {
        let active = |until: &[Option<usize>; 2]| until.map(|u| u.is_some_and(|u| u >= index));
        let before = active(&self.zone_until);
        let mut hit = [false; 2];
        if let Some(p) = f.comb_p.filter(|_| !scene_change) {
            for (hit, zone) in hit.iter_mut().zip([TELOP, LOGO]) {
                *hit = f.comb_c.max_block(zone) >= COMB_THRESHOLD
                    && p.max_block(zone) >= COMB_THRESHOLD;
            }
        }
        for (until, &hit) in self.zone_until.iter_mut().zip(&hit) {
            if hit {
                *until = Some(index + ZONE_HOLD_FRAMES);
            }
        }
        let now = active(&self.zone_until);
        if now.iter().zip(before).any(|(&now, before)| now && !before) {
            self.floor_c.clear();
            self.floor_p.clear();
        }
        (now, hit)
    }

    fn comb_event(&mut self, f: &DetectionFeatures) -> (Option<f64>, Option<Comb>) {
        let c = f.comb_c.max_block;
        let Some(p) = f.comb_p.map(|p| p.max_block) else {
            return (None, None);
        };
        let floor = (self.floor_c.len() >= FLOOR_MIN_FRAMES)
            .then(|| {
                let c = median(self.floor_c.iter().copied())?;
                let p = median(self.floor_p.iter().copied())?;
                Some(c.min(p))
            })
            .flatten();
        let threshold = floor.map_or(COMB_THRESHOLD, |v| COMB_THRESHOLD.max(FLOOR_RATIO * v));
        push_bounded(&mut self.floor_c, c, FLOOR_FRAMES);
        push_bounded(&mut self.floor_p, p, FLOOR_FRAMES);
        let event = match (c > threshold, p > threshold) {
            (true, false) => Some(Comb::Current),
            (false, true) => Some(Comb::Previous),
            _ => None,
        };
        (Some(threshold), event)
    }

    fn update_lock(&mut self, index: usize, event: Option<Comb>) -> bool {
        let previous = self.lock;
        if let Some(event) = event {
            for (r, score) in self.scores.iter_mut().enumerate() {
                *score = if expected_comb(r, index) == Some(event) {
                    SCORE_CAP.min(*score + HIT_SCORE)
                } else {
                    (*score - MISS_SCORE).max(0.0)
                };
            }
        }

        let mut order: [usize; PERIOD] = std::array::from_fn(|r| r);
        order.sort_by(|&a, &b| self.scores[b].total_cmp(&self.scores[a]));
        let (best, second) = (order[0], order[1]);
        self.lock = match self.lock {
            None => (self.scores[best] - self.scores[second] >= LOCK_MARGIN).then_some(best),
            Some(lock) if self.scores[lock] <= 0.0 => None,
            Some(lock) if best != lock && self.scores[best] - self.scores[lock] >= LOCK_MARGIN => {
                Some(best)
            }
            lock => lock,
        };
        let lock_break = previous.is_some() && previous != self.lock;
        if lock_break {
            self.lock_breaks += 1;
        }
        lock_break
    }

    fn update_two_two(
        &mut self,
        index: usize,
        f: &DetectionFeatures,
        scene_change: bool,
    ) -> Option<Comb> {
        let kind = f
            .comb_p
            .filter(|p| !scene_change && f.comb_c.max_block.max(p.max_block) >= COMB_THRESHOLD)
            .and_then(|p| relative(f.comb_c, p));

        if scene_change || kind == Some(Comb::Current) {
            self.run_start = if scene_change { index } else { index + 1 };
            self.run_count = 0;
            self.two_two = false;
            return kind;
        }
        if kind == Some(Comb::Previous) {
            self.run_count += 1;
            if !self.two_two && self.run_count >= TWO_TWO_COUNT {
                self.two_two = true;
                self.finalize_before_run();
            }
        }
        if self.two_two {
            for frame in self.pending.iter_mut().rev() {
                if frame.trace.index < self.run_start {
                    break;
                }
                frame.trace.two_two = true;
            }
        }
        kind
    }

    fn finalize_pending(&mut self) {
        let lock = self.lock;
        for frame in &mut self.pending {
            frame.lock.get_or_insert(lock);
        }
    }

    fn finalize_before_run(&mut self) {
        let start = self.run_start;
        let Some(boundary) = self.pending.iter().position(|f| f.trace.index + 1 == start) else {
            return;
        };
        let lock = self.pending[boundary].trace.state;
        for frame in self.pending.iter_mut().take(boundary + 1) {
            frame.lock.get_or_insert(lock);
        }
    }

    fn pop(&mut self) -> Option<(Decision, FrameTrace)> {
        let frame = self.pending.pop_front()?;
        let mut trace = frame.trace;
        let lock = frame.lock.unwrap_or(self.lock);
        let phase = lock
            .filter(|_| !trace.two_two)
            .map(|r| ((trace.index + PERIOD - 1 - r) % PERIOD) as u8);
        let drop = phase == Some(DROP_POSITION)
            && self
                .last_drop
                .is_none_or(|last| trace.index - last >= MIN_DROP_GAP);
        if drop {
            self.last_drop = Some(trace.index);
        }
        let decision = Decision {
            weave: frame.weave.unwrap_or_else(|| predicted_weave(phase)),
            drop,
            phase,
        };
        trace.used = lock;
        trace.weave_by_lock = frame.weave.is_none();
        trace.decision = decision;
        Some((decision, trace))
    }
}

pub fn trace<F: Into<ZonedFeatures>>(features: impl IntoIterator<Item = F>) -> Vec<FrameTrace> {
    let mut detector = Detector::new();
    let mut traces: Vec<FrameTrace> = features
        .into_iter()
        .filter_map(|f| detector.push_traced(f))
        .map(|(_, trace)| trace)
        .collect();
    traces.extend(detector.flush_traced().into_iter().map(|(_, trace)| trace));
    traces
}

pub fn detect(features: &[FrameFeatures]) -> Vec<Decision> {
    trace(features)
        .into_iter()
        .map(|trace| trace.decision)
        .collect()
}
