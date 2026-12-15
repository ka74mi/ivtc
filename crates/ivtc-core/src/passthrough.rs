use std::collections::VecDeque;

use crate::delay_queue::DelayQueue;
use crate::features::FieldOrder;
use crate::ivtc::{Ivtc, Picture};
use crate::nv12::{Nv12Layout, copy_frame};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SampleMeta {
    pub time: Option<i64>,
    pub length: Option<i64>,
    pub discontinuity: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputMeta {
    pub sample: SampleMeta,

    pub more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassError {
    TypeNotSet,
    PictureMismatch,
    NotAccepting,
    ShortInput { got: usize, need: usize },
    OutputTooSmall { got: usize, need: usize },
    CopyFailed,
    AnalyzeFailed,
}

struct Frame {
    data: Vec<u8>,
    layout: Nv12Layout,
    meta: SampleMeta,
}

const POOL_MAX: usize = 8;

struct Converter {
    order: FieldOrder,
    overlay: bool,
    active: Option<(Nv12Layout, Ivtc)>,
    ready: VecDeque<(Nv12Layout, Picture)>,
    log: Vec<String>,
}

impl Converter {
    fn push(
        &mut self,
        layout: Nv12Layout,
        data: Vec<u8>,
        meta: SampleMeta,
    ) -> Result<(), PassError> {
        if self.active.as_ref().is_some_and(|(l, _)| *l != layout) {
            self.finish();
        }
        let (order, overlay) = (self.order, self.overlay);
        let (_, ivtc) = self
            .active
            .get_or_insert_with(|| (layout, Ivtc::new(layout, order).with_overlay(overlay)));
        let pictures = ivtc
            .push(data, meta)
            .map_err(|_| PassError::AnalyzeFailed)?;
        self.log.extend(ivtc.take_log());
        self.ready.extend(pictures.into_iter().map(|p| (layout, p)));
        Ok(())
    }

    fn finish(&mut self) {
        if let Some((layout, mut ivtc)) = self.active.take() {
            self.ready
                .extend(ivtc.finish().into_iter().map(|p| (layout, p)));
            self.log.extend(ivtc.take_log());
        }
    }

    fn len(&self) -> usize {
        self.active.as_ref().map_or(0, |(_, ivtc)| ivtc.held()) + self.ready.len()
    }

    fn clear(&mut self) {
        self.active = None;
        self.ready.clear();
    }
}

enum Engine {
    Delay(DelayQueue<Frame>),
    Ivtc(Box<Converter>),
}

pub struct Passthrough {
    input: Option<Nv12Layout>,
    output: Option<Nv12Layout>,
    engine: Engine,
    pool: Vec<Vec<u8>>,
    frames_in: u64,
    frames_out: u64,
    frames_dropped: u64,
}

impl Passthrough {
    pub fn new(delay: usize) -> Self {
        Self::with_engine(Engine::Delay(DelayQueue::new(delay)))
    }

    pub fn ivtc(order: FieldOrder, overlay: bool) -> Self {
        Self::with_engine(Engine::Ivtc(Box::new(Converter {
            order,
            overlay,
            active: None,
            ready: VecDeque::new(),
            log: Vec::new(),
        })))
    }

    pub fn take_log(&mut self) -> Vec<String> {
        match &mut self.engine {
            Engine::Delay(_) => Vec::new(),
            Engine::Ivtc(converter) => std::mem::take(&mut converter.log),
        }
    }

    fn with_engine(engine: Engine) -> Self {
        Self {
            input: None,
            output: None,
            engine,
            pool: Vec::new(),
            frames_in: 0,
            frames_out: 0,
            frames_dropped: 0,
        }
    }

    pub fn is_ivtc(&self) -> bool {
        matches!(self.engine, Engine::Ivtc(_))
    }

    pub fn decimated(&self) -> u64 {
        self.frames_in - self.frames_out - self.frames_dropped - self.queued() as u64
    }

    pub fn queued(&self) -> usize {
        match &self.engine {
            Engine::Delay(queue) => queue.len(),
            Engine::Ivtc(converter) => converter.len(),
        }
    }

    pub fn counters(&self) -> (u64, u64, u64) {
        (self.frames_in, self.frames_out, self.frames_dropped)
    }

    pub fn input_layout(&self) -> Option<&Nv12Layout> {
        self.input.as_ref()
    }

    pub fn output_layout(&self) -> Option<&Nv12Layout> {
        self.output.as_ref()
    }

    pub fn set_input_layout(&mut self, layout: Nv12Layout) -> bool {
        let picture_changed = self
            .input
            .as_ref()
            .is_some_and(|old| !old.same_picture(&layout));
        let mut output_cleared = false;
        if picture_changed {
            self.discard_queued();
            self.output = None;
            output_cleared = true;
        } else if let Some(out) = &self.output
            && !out.same_picture(&layout)
        {
            self.output = None;
            output_cleared = true;
        }
        self.input = Some(layout);
        output_cleared
    }

    pub fn clear_input(&mut self) {
        self.discard_queued();
        self.input = None;
        self.output = None;
    }

    pub fn check_output_layout(&self, layout: &Nv12Layout) -> Result<(), PassError> {
        let input = self.input.as_ref().ok_or(PassError::TypeNotSet)?;
        if input.same_picture(layout) {
            Ok(())
        } else {
            Err(PassError::PictureMismatch)
        }
    }

    pub fn set_output_layout(&mut self, layout: Nv12Layout) -> Result<(), PassError> {
        self.check_output_layout(&layout)?;
        self.output = Some(layout);
        Ok(())
    }

    pub fn clear_output(&mut self) {
        self.output = None;
    }

    fn both(&self) -> Result<(&Nv12Layout, &Nv12Layout), PassError> {
        match (&self.input, &self.output) {
            (Some(i), Some(o)) => Ok((i, o)),
            _ => Err(PassError::TypeNotSet),
        }
    }

    pub fn accepts_input(&self) -> Result<bool, PassError> {
        self.both()?;
        Ok(match &self.engine {
            Engine::Delay(queue) => queue.accepts_input(),
            Engine::Ivtc(converter) => converter.ready.is_empty(),
        })
    }

    pub fn has_ready(&self) -> bool {
        match &self.engine {
            Engine::Delay(queue) => queue.has_ready(),
            Engine::Ivtc(converter) => !converter.ready.is_empty(),
        }
    }

    pub fn output_frame_size(&self) -> Result<usize, PassError> {
        Ok(self.both()?.1.frame_size())
    }

    pub fn push(&mut self, data: &[u8], meta: SampleMeta) -> Result<bool, PassError> {
        let (input, _) = self.both()?;
        let layout = *input;
        if !self.accepts_input()? {
            return Err(PassError::NotAccepting);
        }
        if data.is_empty() {
            return Ok(self.has_ready());
        }
        let need = layout.frame_size();
        if data.len() < need {
            return Err(PassError::ShortInput {
                got: data.len(),
                need,
            });
        }

        let mut buf = self.pool.pop().unwrap_or_default();
        buf.clear();
        buf.extend_from_slice(&data[..need]);
        match &mut self.engine {
            Engine::Delay(queue) => queue.push(Frame {
                data: buf,
                layout,
                meta,
            }),
            Engine::Ivtc(converter) => converter.push(layout, buf, meta)?,
        }
        self.frames_in += 1;
        Ok(self.has_ready())
    }

    pub fn pop_into(&mut self, dst: &mut [u8]) -> Result<Option<OutputMeta>, PassError> {
        let output = *self.both()?.1;
        if !self.has_ready() {
            return Ok(None);
        }
        let need = output.frame_size();
        if dst.len() < need {
            return Err(PassError::OutputTooSmall {
                got: dst.len(),
                need,
            });
        }
        let Some(frame) = self.next_ready() else {
            return Ok(None);
        };
        let copied = copy_frame(&frame.data, &frame.layout, &mut dst[..need], &output);
        self.recycle(frame.data);
        copied.map_err(|_| PassError::CopyFailed)?;
        self.frames_out += 1;
        Ok(Some(OutputMeta {
            sample: frame.meta,
            more: self.has_ready(),
        }))
    }

    pub fn discard_ready(&mut self) {
        if let Some(frame) = self.next_ready() {
            self.frames_dropped += 1;
            self.recycle(frame.data);
        }
    }

    pub fn begin_drain(&mut self) -> Result<(), PassError> {
        self.both()?;
        match &mut self.engine {
            Engine::Delay(queue) => queue.begin_drain(),
            Engine::Ivtc(converter) => converter.finish(),
        }
        Ok(())
    }

    pub fn flush(&mut self) -> usize {
        self.discard_queued()
    }

    pub fn free_resources(&mut self) {
        self.discard_queued();
        self.pool.clear();
    }

    fn next_ready(&mut self) -> Option<Frame> {
        match &mut self.engine {
            Engine::Delay(queue) => queue.pop_ready(),
            Engine::Ivtc(converter) => converter.ready.pop_front().map(|(layout, p)| Frame {
                data: p.data,
                layout,
                meta: p.meta,
            }),
        }
    }

    fn discard_queued(&mut self) -> usize {
        let n = self.queued();
        self.frames_dropped += n as u64;
        match &mut self.engine {
            Engine::Delay(queue) => {
                for frame in queue.clear() {
                    self.recycle(frame.data);
                }
            }
            Engine::Ivtc(converter) => converter.clear(),
        }
        n
    }

    fn recycle(&mut self, buf: Vec<u8>) {
        if self.pool.len() < POOL_MAX {
            self.pool.push(buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(stride: u32) -> Nv12Layout {
        Nv12Layout::new(4, 2, stride, 2).unwrap()
    }

    fn frame(fill: u8, l: &Nv12Layout) -> Vec<u8> {
        vec![fill; l.frame_size()]
    }

    fn meta(t: i64) -> SampleMeta {
        SampleMeta {
            time: Some(t),
            length: Some(10),
            discontinuity: false,
        }
    }

    fn ready(delay: usize, input: Nv12Layout, output: Nv12Layout) -> Passthrough {
        let mut p = Passthrough::new(delay);
        p.set_input_layout(input);
        p.set_output_layout(output).unwrap();
        p
    }

    #[test]
    fn resetting_output_layout_keeps_queued_frames() {
        let (i, o) = (layout(4), layout(6));
        let mut p = ready(0, i, o);
        assert!(p.push(&frame(7, &i), meta(1)).unwrap());

        p.set_output_layout(o).unwrap();
        p.set_output_layout(o).unwrap();

        let mut dst = vec![0u8; o.frame_size()];
        let out = p.pop_into(&mut dst).unwrap().expect("frame must survive");
        assert_eq!(out.sample.time, Some(1));
        assert_eq!(&dst[..4], &[7, 7, 7, 7]);
        assert_eq!(p.counters(), (1, 1, 0));
    }

    #[test]
    fn output_stride_may_change_between_push_and_pop() {
        let i = layout(4);
        let mut p = ready(0, i, layout(4));
        p.push(&frame(9, &i), meta(1)).unwrap();
        let o2 = layout(8);
        p.set_output_layout(o2).unwrap();
        let mut dst = vec![0u8; o2.frame_size()];
        assert!(p.pop_into(&mut dst).unwrap().is_some());
        assert_eq!(&dst[..8], &[9, 9, 9, 9, 0, 0, 0, 0]);
    }

    #[test]
    fn input_stride_change_keeps_queue_and_uses_each_frames_layout() {
        let (a, b) = (layout(4), layout(6));
        let o = layout(4);
        let mut p = ready(1, a, o);
        p.push(&frame(1, &a), meta(1)).unwrap();

        assert!(!p.set_input_layout(b));
        p.push(&frame(2, &b), meta(2)).unwrap();

        let mut dst = vec![0u8; o.frame_size()];
        assert_eq!(p.pop_into(&mut dst).unwrap().unwrap().sample.time, Some(1));
        assert_eq!(&dst[..4], &[1, 1, 1, 1]);
        p.begin_drain().unwrap();
        assert_eq!(p.pop_into(&mut dst).unwrap().unwrap().sample.time, Some(2));
        assert_eq!(&dst[..4], &[2, 2, 2, 2]);
    }

    #[test]
    fn picture_change_clears_output_and_queue() {
        let a = layout(4);
        let mut p = ready(1, a, a);
        p.push(&frame(1, &a), meta(1)).unwrap();
        let bigger = Nv12Layout::packed(6, 2).unwrap();
        assert!(p.set_input_layout(bigger));
        assert_eq!(p.queued(), 0);
        assert!(p.output_layout().is_none());
        assert_eq!(p.counters().2, 1);
    }

    #[test]
    fn output_must_match_input_picture() {
        let a = layout(4);
        let mut p = Passthrough::new(0);
        assert_eq!(p.set_output_layout(a), Err(PassError::TypeNotSet));
        p.set_input_layout(a);
        let other = Nv12Layout::packed(6, 2).unwrap();
        assert_eq!(p.set_output_layout(other), Err(PassError::PictureMismatch));
    }

    #[test]
    fn delay_and_drain_emit_everything_in_order() {
        let a = layout(4);
        let mut p = ready(2, a, a);
        let mut dst = vec![0u8; a.frame_size()];
        for t in 1..=2 {
            assert!(!p.push(&frame(t as u8, &a), meta(t)).unwrap());
        }
        p.begin_drain().unwrap();
        let t: Vec<_> = std::iter::from_fn(|| {
            p.pop_into(&mut dst)
                .unwrap()
                .map(|o| o.sample.time.unwrap())
        })
        .collect();
        assert_eq!(t, vec![1, 2]);
        assert!(p.accepts_input().unwrap());
    }

    #[test]
    fn flush_discards_and_counts() {
        let a = layout(4);
        let mut p = ready(2, a, a);
        p.push(&frame(1, &a), meta(1)).unwrap();
        assert_eq!(p.flush(), 1);
        assert_eq!(p.counters(), (1, 0, 1));
    }

    #[test]
    fn rejects_short_input_and_full_queue() {
        let a = layout(4);
        let mut p = ready(0, a, a);
        assert!(matches!(
            p.push(&[0; 3], meta(1)),
            Err(PassError::ShortInput { .. })
        ));
        p.push(&frame(1, &a), meta(1)).unwrap();
        assert_eq!(p.push(&frame(2, &a), meta(2)), Err(PassError::NotAccepting));
    }

    #[test]
    fn small_output_buffer_is_reported_without_losing_the_frame() {
        let a = layout(4);
        let mut p = ready(0, a, a);
        p.push(&frame(1, &a), meta(1)).unwrap();
        let mut small = [0u8; 3];
        assert!(matches!(
            p.pop_into(&mut small),
            Err(PassError::OutputTooSmall { .. })
        ));
        let mut dst = vec![0u8; a.frame_size()];
        assert!(p.pop_into(&mut dst).unwrap().is_some());
    }

    const PICTURES: usize = 50;

    fn flat(i: usize, l: &Nv12Layout) -> Vec<u8> {
        vec![i as u8; l.frame_size()]
    }

    fn timed(i: usize) -> SampleMeta {
        SampleMeta {
            time: Some(i as i64 * 333_667),
            length: Some(333_667),
            discontinuity: false,
        }
    }

    fn converting() -> (Passthrough, Nv12Layout) {
        let l = Nv12Layout::packed(16, 8).unwrap();
        let mut p = Passthrough::ivtc(FieldOrder::TopFirst, false);
        p.set_input_layout(l);
        p.set_output_layout(l).unwrap();
        (p, l)
    }

    fn pull_all(p: &mut Passthrough, l: &Nv12Layout) -> Vec<(u8, SampleMeta)> {
        let mut out = Vec::new();
        let mut dst = vec![0u8; l.frame_size()];
        while let Some(o) = p.pop_into(&mut dst).unwrap() {
            out.push((dst[0], o.sample));
        }
        out
    }

    #[test]
    fn ivtc_emits_every_still_frame_in_order_through_the_drain() {
        let (mut p, l) = converting();
        let mut out = Vec::new();
        for i in 0..PICTURES {
            p.push(&flat(i, &l), timed(i)).unwrap();
            out.extend(pull_all(&mut p, &l));
        }
        assert!(!out.is_empty() && out.len() < PICTURES);
        assert_eq!(p.queued() + out.len(), PICTURES);
        p.begin_drain().unwrap();
        out.extend(pull_all(&mut p, &l));
        let expected: Vec<_> = (0..PICTURES).map(|i| (i as u8, timed(i))).collect();
        assert_eq!(out, expected);
        assert_eq!((p.queued(), p.decimated()), (0, 0));
        assert!(p.accepts_input().unwrap());
    }

    #[test]
    fn ivtc_refuses_input_until_the_drained_frames_are_taken() {
        let (mut p, l) = converting();
        for i in 0..3 {
            p.push(&flat(i, &l), timed(i)).unwrap();
        }
        p.begin_drain().unwrap();
        assert_eq!(p.push(&flat(3, &l), timed(3)), Err(PassError::NotAccepting));
        assert_eq!(pull_all(&mut p, &l).len(), 3);
        assert!(p.accepts_input().unwrap());
    }

    #[test]
    fn ivtc_flush_discards_the_held_frames() {
        let (mut p, l) = converting();
        for i in 0..3 {
            p.push(&flat(i, &l), timed(i)).unwrap();
        }
        assert_eq!(p.flush(), 3);
        assert_eq!(p.counters(), (3, 0, 3));
        assert!(!p.has_ready());
    }

    #[test]
    fn ivtc_with_overlay_reports_a_log_line_per_decided_frame() {
        let l = Nv12Layout::packed(16, 8).unwrap();
        let mut p = Passthrough::ivtc(FieldOrder::TopFirst, true);
        p.set_input_layout(l);
        p.set_output_layout(l).unwrap();
        for i in 0..40 {
            p.push(&flat(i, &l), timed(i)).unwrap();
            pull_all(&mut p, &l);
        }
        p.begin_drain().unwrap();
        let log = p.take_log();
        assert_eq!(log.len(), 40);
        assert!(log[39].starts_with("ivtc #39 "));
        assert!(p.take_log().is_empty());
    }
}
