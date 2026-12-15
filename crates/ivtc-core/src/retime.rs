use std::collections::VecDeque;

use crate::passthrough::SampleMeta;

pub const OUTPUT_AVG_TIME_PER_FRAME: i64 = 417_083;

const HELD_MAX: usize = 4;

#[derive(Debug)]
pub struct Retimer<T> {
    held: VecDeque<(T, SampleMeta)>,
}

impl<T> Default for Retimer<T> {
    fn default() -> Self {
        Self {
            held: VecDeque::new(),
        }
    }
}

impl<T> Retimer<T> {
    pub fn keep(&mut self, item: T, meta: SampleMeta) -> Option<(T, SampleMeta)> {
        self.held.push_back((item, meta));
        if self.held.len() > HELD_MAX {
            self.held.pop_front()
        } else {
            None
        }
    }

    pub fn drop_frame(&mut self, dropped: SampleMeta) -> Vec<(T, SampleMeta)> {
        let mut group: Vec<(T, SampleMeta)> = self.held.drain(..).collect();
        let start = group.first().and_then(|(_, m)| m.time);
        let end = dropped.time.zip(dropped.length).map(|(t, l)| t + l);
        if let Some((start, end)) = start.zip(end) {
            let count = group.len() as i64;
            let at = |k: i64| start + (end - start) * k / count;
            for (k, (_, meta)) in (0..).zip(&mut group) {
                meta.time = Some(at(k));
                meta.length = Some(at(k + 1) - at(k));
            }
        }
        group
    }

    pub fn len(&self) -> usize {
        self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    pub fn finish(&mut self) -> Vec<(T, SampleMeta)> {
        self.held.drain(..).collect()
    }
}
