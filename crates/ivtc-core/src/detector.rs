use std::collections::VecDeque;

use crate::decision::{Decision, Weave};
use crate::features::{CombScore, FrameFeatures};

pub const LOOKAHEAD: usize = 31;
pub const COMB_CORING: u8 = 4;

const PERIOD: usize = 5;
const DROP_POSITION: u8 = 2;

const COMB_THRESHOLD: f64 = 0.6;
const FLOOR_RATIO: f64 = 2.0;
const FLOOR_FRAMES: usize = 20;
const FLOOR_MIN_FRAMES: usize = 5;

const MAX_MARGIN: f64 = 0.15;
const MEAN_MARGIN: f64 = 0.10;

const SC_MIN_SAD: f64 = 20.0;
const SC_RATIO: f64 = 3.0;
const SC_BASE_FRAMES: usize = 8;
const SC_DECAY: f64 = 0.5;

const HIT_SCORE: f64 = 1.0;
const MISS_SCORE: f64 = 2.0;
const SCORE_CAP: f64 = 16.0;
const LOCK_MARGIN: f64 = 4.0;

const TWO_TWO_COUNT: usize = 8;
const MIN_DROP_GAP: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comb {
    Current,
    Previous,
}

struct Pending {
    index: usize,
    weave: Weave,
    state: Option<usize>,
    lock: Option<Option<usize>>,
    two_two: bool,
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

fn weave(f: &FrameFeatures) -> Weave {
    let Some(p) = f.comb_p else {
        return Weave::Current;
    };
    let max = difference(f.comb_c.max_block, p.max_block);
    let previous =
        max > MAX_MARGIN || (max >= -MAX_MARGIN && difference(f.comb_c.mean, p.mean) > MEAN_MARGIN);
    if previous {
        Weave::Previous
    } else {
        Weave::Current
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

    pub fn push(&mut self, features: &FrameFeatures) -> Option<Decision> {
        let index = self.next_index;
        self.next_index += 1;

        let scene_change = self.scene_change(features.sad_frame);
        if scene_change {
            self.finalize_pending();
            for score in &mut self.scores {
                *score *= SC_DECAY;
            }
        }

        let event = self.comb_event(features).filter(|_| !scene_change);
        self.update_lock(index, event);

        self.pending.push_back(Pending {
            index,
            weave: weave(features),
            state: self.lock,
            lock: None,
            two_two: false,
        });
        self.update_two_two(index, features, scene_change);

        if self.pending.len() > LOOKAHEAD {
            self.pop()
        } else {
            None
        }
    }

    pub fn flush(mut self) -> Vec<Decision> {
        std::iter::from_fn(|| self.pop()).collect()
    }

    fn scene_change(&mut self, sad: Option<f64>) -> bool {
        let base = median(self.sads.iter().flatten().copied()).unwrap_or(0.0);
        push_bounded(&mut self.sads, sad, SC_BASE_FRAMES);
        sad.is_some_and(|s| s >= SC_MIN_SAD && s >= SC_RATIO * (base + 1.0))
    }

    fn comb_event(&mut self, f: &FrameFeatures) -> Option<Comb> {
        let c = f.comb_c.max_block;
        let p = f.comb_p?.max_block;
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
        match (c > threshold, p > threshold) {
            (true, false) => Some(Comb::Current),
            (false, true) => Some(Comb::Previous),
            _ => None,
        }
    }

    fn update_lock(&mut self, index: usize, event: Option<Comb>) {
        if let Some(event) = event {
            let offsets = match event {
                Comb::Current => [3, 4],
                Comb::Previous => [1, 2],
            };
            let candidates = offsets.map(|o| (index + PERIOD - o) % PERIOD);
            for (r, score) in self.scores.iter_mut().enumerate() {
                *score = if candidates.contains(&r) {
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
    }

    fn update_two_two(&mut self, index: usize, f: &FrameFeatures, scene_change: bool) {
        let kind = f
            .comb_p
            .filter(|p| !scene_change && f.comb_c.max_block.max(p.max_block) >= COMB_THRESHOLD)
            .and_then(|p| relative(f.comb_c, p));

        if scene_change || kind == Some(Comb::Current) {
            self.run_start = if scene_change { index } else { index + 1 };
            self.run_count = 0;
            self.two_two = false;
            return;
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
                if frame.index < self.run_start {
                    break;
                }
                frame.two_two = true;
            }
        }
    }

    fn finalize_pending(&mut self) {
        let lock = self.lock;
        for frame in &mut self.pending {
            frame.lock.get_or_insert(lock);
        }
    }

    fn finalize_before_run(&mut self) {
        let start = self.run_start;
        let Some(boundary) = self.pending.iter().position(|f| f.index + 1 == start) else {
            return;
        };
        let lock = self.pending[boundary].state;
        for frame in self.pending.iter_mut().take(boundary + 1) {
            frame.lock.get_or_insert(lock);
        }
    }

    fn pop(&mut self) -> Option<Decision> {
        let frame = self.pending.pop_front()?;
        let lock = frame.lock.unwrap_or(self.lock);
        let phase = lock
            .filter(|_| !frame.two_two)
            .map(|r| ((frame.index + PERIOD - 1 - r) % PERIOD) as u8);
        let drop = phase == Some(DROP_POSITION)
            && self
                .last_drop
                .is_none_or(|last| frame.index - last >= MIN_DROP_GAP);
        if drop {
            self.last_drop = Some(frame.index);
        }
        Some(Decision {
            weave: frame.weave,
            drop,
            phase,
        })
    }
}

pub fn detect(features: &[FrameFeatures]) -> Vec<Decision> {
    let mut detector = Detector::new();
    let mut decisions: Vec<Decision> = features.iter().filter_map(|f| detector.push(f)).collect();
    decisions.extend(detector.flush());
    decisions
}
