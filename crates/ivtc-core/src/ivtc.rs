use std::collections::VecDeque;

use crate::compose::compose;
use crate::decision::Decision;
use crate::detector::{COMB_CORING, Detector, EXCLUDE_LOGO, FrameTrace};
use crate::features::{FeatureError, FieldOrder, Zones, analyze_detection, comb_current_zoned};
use crate::nv12::Nv12Layout;
use crate::overlay::{Entry, draw, log_line, remember};
use crate::passthrough::SampleMeta;
use crate::retime::Retimer;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub data: Vec<u8>,
    pub meta: SampleMeta,
}

struct Held {
    data: Vec<u8>,
    index: usize,
}

pub struct Ivtc {
    layout: Nv12Layout,
    order: FieldOrder,
    zones: Zones,
    detector: Detector,
    waiting: VecDeque<(Vec<u8>, SampleMeta)>,
    previous: Option<Vec<u8>>,
    retimer: Retimer<Held>,
    overlay: bool,
    record: bool,
    history: VecDeque<Entry>,
    entries: Vec<Entry>,
}

impl Ivtc {
    pub fn new(layout: Nv12Layout, order: FieldOrder) -> Self {
        Self {
            layout,
            order,
            zones: Zones::for_layout(&layout),
            detector: Detector::new(),
            waiting: VecDeque::new(),
            previous: None,
            retimer: Retimer::default(),
            overlay: false,
            record: false,
            history: VecDeque::new(),
            entries: Vec::new(),
        }
    }

    pub fn with_zones(mut self, zones: Zones) -> Self {
        self.zones = zones;
        self
    }

    pub fn with_overlay(mut self, overlay: bool) -> Self {
        self.overlay = overlay;
        self
    }

    pub fn with_record(mut self, record: bool) -> Self {
        self.record = record;
        self
    }

    pub fn push(&mut self, data: Vec<u8>, meta: SampleMeta) -> Result<Vec<Picture>, FeatureError> {
        let mut out = if meta.discontinuity {
            self.finish()
        } else {
            Vec::new()
        };
        let last = self.waiting.back().map(|(data, _)| data.as_slice());
        let features = analyze_detection(
            &self.layout,
            self.order,
            COMB_CORING,
            &self.zones,
            last,
            &data,
        )?;
        self.waiting.push_back((data, meta));
        if let Some(decided) = self.detector.push_traced(features) {
            self.emit(decided, &mut out);
        }
        Ok(out)
    }

    pub fn held(&self) -> usize {
        self.waiting.len() + self.retimer.len()
    }

    pub(crate) fn take_entries(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.entries)
    }

    pub fn take_log(&mut self) -> Vec<String> {
        self.take_entries().iter().map(log_line).collect()
    }

    pub fn finish(&mut self) -> Vec<Picture> {
        let mut out = Vec::new();
        for decided in std::mem::take(&mut self.detector).flush_traced() {
            self.emit(decided, &mut out);
        }
        let released = self.retimer.finish();
        self.release(released, &mut out);
        self.previous = None;
        self.history.clear();
        out
    }

    fn emit(&mut self, (decision, trace): (Decision, FrameTrace), out: &mut Vec<Picture>) {
        let Some((data, meta)) = self.waiting.pop_front() else {
            return;
        };
        let mut output_comb = None;
        let released = if decision.drop {
            self.retimer.drop_frame(meta)
        } else {
            let picture = compose(
                &self.layout,
                self.order,
                decision.weave,
                self.previous.as_deref(),
                &data,
            );
            if self.records() {
                output_comb = comb_current_zoned(
                    &self.layout,
                    COMB_CORING,
                    &picture,
                    &self.zones,
                    trace.telop_excluded,
                    EXCLUDE_LOGO,
                )
                .ok()
                .map(|c| c.max_block);
            }
            let held = Held {
                data: picture,
                index: trace.index,
            };
            self.retimer.keep(held, meta).into_iter().collect()
        };
        if self.records() {
            let entry = Entry {
                trace,
                time: meta.time,
                output_comb,
            };
            self.entries.push(entry);
            remember(&mut self.history, entry);
        }
        self.release(released, out);
        self.previous = Some(data);
    }

    fn records(&self) -> bool {
        self.record || self.overlay
    }

    fn release(&self, released: Vec<(Held, SampleMeta)>, out: &mut Vec<Picture>) {
        for (mut held, meta) in released {
            if self.overlay {
                draw(&mut held.data, &self.layout, &self.history, held.index);
            }
            out.push(Picture {
                data: held.data,
                meta,
            });
        }
    }
}
