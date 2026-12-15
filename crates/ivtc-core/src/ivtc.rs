use std::collections::VecDeque;

use crate::compose::compose;
use crate::decision::Decision;
use crate::detector::{COMB_CORING, Detector};
use crate::features::{FeatureError, FieldOrder, analyze_frame};
use crate::nv12::Nv12Layout;
use crate::passthrough::SampleMeta;
use crate::retime::Retimer;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub data: Vec<u8>,
    pub meta: SampleMeta,
}

pub struct Ivtc {
    layout: Nv12Layout,
    order: FieldOrder,
    detector: Detector,
    waiting: VecDeque<(Vec<u8>, SampleMeta)>,
    previous: Option<Vec<u8>>,
    retimer: Retimer<Vec<u8>>,
}

fn pictures(
    frames: impl IntoIterator<Item = (Vec<u8>, SampleMeta)>,
) -> impl Iterator<Item = Picture> {
    frames
        .into_iter()
        .map(|(data, meta)| Picture { data, meta })
}

impl Ivtc {
    pub fn new(layout: Nv12Layout, order: FieldOrder) -> Self {
        Self {
            layout,
            order,
            detector: Detector::new(),
            waiting: VecDeque::new(),
            previous: None,
            retimer: Retimer::default(),
        }
    }

    pub fn push(&mut self, data: Vec<u8>, meta: SampleMeta) -> Result<Vec<Picture>, FeatureError> {
        let mut out = if meta.discontinuity {
            self.finish()
        } else {
            Vec::new()
        };
        let last = self.waiting.back().map(|(data, _)| data.as_slice());
        let features = analyze_frame(&self.layout, self.order, COMB_CORING, last, &data, None)?;
        self.waiting.push_back((data, meta));
        if let Some(decision) = self.detector.push(&features) {
            self.emit(decision, &mut out);
        }
        Ok(out)
    }

    pub fn held(&self) -> usize {
        self.waiting.len() + self.retimer.len()
    }

    pub fn finish(&mut self) -> Vec<Picture> {
        let mut out = Vec::new();
        for decision in std::mem::take(&mut self.detector).flush() {
            self.emit(decision, &mut out);
        }
        out.extend(pictures(self.retimer.finish()));
        self.previous = None;
        out
    }

    fn emit(&mut self, decision: Decision, out: &mut Vec<Picture>) {
        let Some((data, meta)) = self.waiting.pop_front() else {
            return;
        };
        if decision.drop {
            out.extend(pictures(self.retimer.drop_frame(meta)));
        } else {
            let picture = compose(
                &self.layout,
                self.order,
                decision.weave,
                self.previous.as_deref(),
                &data,
            );
            out.extend(pictures(self.retimer.keep(picture, meta)));
        }
        self.previous = Some(data);
    }
}
