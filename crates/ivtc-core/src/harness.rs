use crate::decision::Decision;
use crate::detector::{Detector, FrameTrace};
use crate::features::{FieldOrder, FrameFeatures, ZonedFeatures};
use crate::ivtc::{Ivtc, Picture};
use crate::nv12::Nv12Layout;
use crate::overlay::Entry;
use crate::passthrough::SampleMeta;
use crate::synth::SynthFrame;

pub struct Run {
    pub pictures: Vec<Picture>,
    pub entries: Vec<Entry>,
}

pub fn time(index: usize) -> i64 {
    index as i64 * 10_010_000_000 / 30_000
}

pub fn meta(index: usize) -> SampleMeta {
    SampleMeta {
        time: Some(time(index)),
        length: Some(time(index + 1) - time(index)),
        discontinuity: false,
    }
}

pub fn run(layout: &Nv12Layout, order: FieldOrder, frames: &[SynthFrame], overlay: bool) -> Run {
    let mut ivtc = Ivtc::new(*layout, order).with_overlay(overlay);
    let mut pictures = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        let pushed = ivtc.push(frame.data.clone(), meta(index));
        pictures.extend(pushed.expect("frame size matches the layout"));
    }
    pictures.extend(ivtc.finish());
    Run {
        pictures,
        entries: ivtc.take_entries(),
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
