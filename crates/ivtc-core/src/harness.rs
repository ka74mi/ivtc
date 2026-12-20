use crate::features::FieldOrder;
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
