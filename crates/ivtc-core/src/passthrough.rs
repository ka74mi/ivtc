use crate::decimate::{DecimationConfig, Decimator, Verdict};
use crate::delay_queue::DelayQueue;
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
}

struct Frame {
    data: Vec<u8>,
    layout: Nv12Layout,
    meta: SampleMeta,
}

const POOL_MAX: usize = 8;

pub struct Passthrough {
    input: Option<Nv12Layout>,
    output: Option<Nv12Layout>,
    queue: DelayQueue<Frame>,
    pool: Vec<Vec<u8>>,
    frames_in: u64,
    frames_out: u64,
    frames_dropped: u64,
    frames_decimated: u64,
    decimator: Option<Decimator>,
}

impl Passthrough {
    pub fn new(delay: usize) -> Self {
        Self::with_decimation(delay, None)
    }

    pub fn with_decimation(delay: usize, decimation: Option<DecimationConfig>) -> Self {
        Self {
            input: None,
            output: None,
            queue: DelayQueue::new(delay),
            pool: Vec::new(),
            frames_in: 0,
            frames_out: 0,
            frames_dropped: 0,
            frames_decimated: 0,
            decimator: decimation.map(Decimator::new),
        }
    }

    pub fn decimation(&self) -> Option<DecimationConfig> {
        self.decimator.as_ref().map(Decimator::config)
    }

    pub fn decimated(&self) -> u64 {
        self.frames_decimated
    }

    pub fn resyncs(&self) -> u64 {
        self.decimator.as_ref().map_or(0, Decimator::resyncs)
    }

    pub fn delay(&self) -> usize {
        self.queue.delay()
    }

    pub fn queued(&self) -> usize {
        self.queue.len()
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
        Ok(self.queue.accepts_input())
    }

    pub fn has_ready(&self) -> bool {
        self.queue.has_ready()
    }

    pub fn output_frame_size(&self) -> Result<usize, PassError> {
        Ok(self.both()?.1.frame_size())
    }

    pub fn push(&mut self, data: &[u8], meta: SampleMeta) -> Result<bool, PassError> {
        let (input, _) = self.both()?;
        let layout = *input;
        if !self.queue.accepts_input() {
            return Err(PassError::NotAccepting);
        }
        if data.is_empty() {
            return Ok(self.queue.has_ready());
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
        self.queue.push(Frame {
            data: buf,
            layout,
            meta,
        });
        self.frames_in += 1;
        self.settle();
        Ok(self.queue.has_ready())
    }

    pub fn pop_into(&mut self, dst: &mut [u8]) -> Result<Option<OutputMeta>, PassError> {
        let output = *self.both()?.1;
        if !self.queue.has_ready() {
            return Ok(None);
        }
        let need = output.frame_size();
        if dst.len() < need {
            return Err(PassError::OutputTooSmall {
                got: dst.len(),
                need,
            });
        }
        let Some((frame, sample)) = self.next_kept() else {
            return Ok(None);
        };
        let copied = copy_frame(&frame.data, &frame.layout, &mut dst[..need], &output);
        self.recycle(frame.data);
        copied.map_err(|_| PassError::CopyFailed)?;
        self.frames_out += 1;
        self.settle();
        Ok(Some(OutputMeta {
            sample,
            more: self.queue.has_ready(),
        }))
    }

    pub fn discard_ready(&mut self) {
        if let Some(frame) = self.queue.pop_ready() {
            if let Some(decimator) = self.decimator.as_mut() {
                decimator.judge(frame.meta);
            }
            self.frames_dropped += 1;
            self.recycle(frame.data);
            self.settle();
        }
    }

    pub fn begin_drain(&mut self) -> Result<(), PassError> {
        self.both()?;
        self.queue.begin_drain();
        self.settle();
        Ok(())
    }

    pub fn flush(&mut self) -> usize {
        self.discard_queued()
    }

    pub fn free_resources(&mut self) {
        self.discard_queued();
        self.pool.clear();
    }

    fn next_kept(&mut self) -> Option<(Frame, SampleMeta)> {
        loop {
            let frame = self.queue.pop_ready()?;
            let Some(decimator) = self.decimator.as_mut() else {
                let meta = frame.meta;
                return Some((frame, meta));
            };
            match decimator.judge(frame.meta) {
                Verdict::Keep(meta) => return Some((frame, meta)),
                Verdict::Drop => {
                    self.frames_decimated += 1;
                    self.recycle(frame.data);
                }
            }
        }
    }

    fn settle(&mut self) {
        loop {
            let drops = match (self.decimator.as_ref(), self.queue.front_ready()) {
                (Some(decimator), Some(front)) => decimator.drops_next(front.meta.discontinuity),
                _ => false,
            };
            if !drops {
                return;
            }
            let Some(frame) = self.queue.pop_ready() else {
                return;
            };
            if let Some(decimator) = self.decimator.as_mut() {
                decimator.judge(frame.meta);
            }
            self.frames_decimated += 1;
            self.recycle(frame.data);
        }
    }

    fn discard_queued(&mut self) -> usize {
        if let Some(decimator) = self.decimator.as_mut() {
            decimator.reset();
        }
        let frames = self.queue.clear();
        let n = frames.len();
        self.frames_dropped += n as u64;
        for f in frames {
            self.recycle(f.data);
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
    use crate::decimate::TimestampMode;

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
    fn decimating(
        delay: usize,
        phase: u8,
        timestamps: TimestampMode,
        l: Nv12Layout,
    ) -> Passthrough {
        let mut p =
            Passthrough::with_decimation(delay, Some(DecimationConfig { phase, timestamps }));
        p.set_input_layout(l);
        p.set_output_layout(l).unwrap();
        p
    }

    fn pull_all(p: &mut Passthrough, l: &Nv12Layout) -> Vec<(u8, SampleMeta)> {
        let mut out = Vec::new();
        let mut dst = vec![0u8; l.frame_size()];
        while let Some(o) = p.pop_into(&mut dst).unwrap() {
            out.push((dst[0], o.sample));
        }
        out
    }

    fn timed(i: i64) -> SampleMeta {
        SampleMeta {
            time: Some(i * 333_667),
            length: Some(333_667),
            discontinuity: false,
        }
    }

    #[test]
    fn decimation_drops_one_frame_in_five_at_the_fixed_phase() {
        let l = layout(4);
        let mut p = decimating(0, 2, TimestampMode::Keep, l);
        let mut out = Vec::new();
        for i in 0..10u8 {
            let ready = p.push(&frame(i, &l), timed(i64::from(i))).unwrap();
            assert_eq!(ready, ![2u8, 7].contains(&i));
            out.extend(pull_all(&mut p, &l).into_iter().map(|(f, _)| f));
        }
        assert_eq!(out, vec![0, 1, 3, 4, 5, 6, 8, 9]);
        assert_eq!(p.counters(), (10, 8, 0));
        assert_eq!(p.decimated(), 2);
    }

    #[test]
    fn a_frame_that_will_be_dropped_leaves_the_input_open_and_the_output_empty() {
        let l = layout(4);
        let mut p = decimating(0, 0, TimestampMode::Keep, l);
        assert!(!p.push(&frame(1, &l), timed(0)).unwrap());
        assert!(p.accepts_input().unwrap() && !p.has_ready());
        assert!(p.push(&frame(2, &l), timed(1)).unwrap());
        assert!(!p.accepts_input().unwrap());
    }

    #[test]
    fn decimation_keeps_order_through_the_delay_and_the_final_drain() {
        let l = layout(4);
        let mut p = decimating(3, 4, TimestampMode::Keep, l);
        let mut out = Vec::new();
        for i in 0..12u8 {
            p.push(&frame(i, &l), timed(i64::from(i))).unwrap();
            out.extend(pull_all(&mut p, &l).into_iter().map(|(f, _)| f));
        }
        p.begin_drain().unwrap();
        out.extend(pull_all(&mut p, &l).into_iter().map(|(f, _)| f));
        assert_eq!(out, vec![0, 1, 2, 3, 5, 6, 7, 8, 10, 11]);
        assert_eq!(p.decimated(), 2);
        assert!(p.accepts_input().unwrap() && !p.has_ready());
    }

    #[test]
    fn the_more_flag_never_promises_a_frame_that_will_be_dropped() {
        let l = layout(4);
        let mut p = decimating(2, 1, TimestampMode::Keep, l);
        for i in 0..2u8 {
            p.push(&frame(i, &l), timed(i64::from(i))).unwrap();
        }
        p.begin_drain().unwrap();
        let mut dst = vec![0u8; l.frame_size()];
        let first = p.pop_into(&mut dst).unwrap().unwrap();
        assert_eq!(dst[0], 0);
        assert!(!first.more);
        assert!(p.pop_into(&mut dst).unwrap().is_none());
    }

    #[test]
    fn regrid_rewrites_the_times_of_the_frames_that_come_out() {
        let l = layout(4);
        let mut p = decimating(0, 4, TimestampMode::Regrid, l);
        let mut out = Vec::new();
        for i in 0..10u8 {
            p.push(&frame(i, &l), timed(i64::from(i))).unwrap();
            out.extend(pull_all(&mut p, &l));
        }
        let times: Vec<i64> = out.iter().map(|(_, m)| m.time.unwrap()).collect();
        assert_eq!(times[0], 0);
        assert_eq!(times[4], 1_668_333);
        assert_eq!(
            out.iter().map(|(_, m)| m.length.unwrap()).sum::<i64>(),
            3_336_666
        );
        assert_eq!(p.resyncs(), 0);
    }

    #[test]
    fn flush_restarts_the_cycle() {
        let l = layout(4);
        let mut p = decimating(0, 0, TimestampMode::Keep, l);
        assert!(!p.push(&frame(0, &l), timed(0)).unwrap());
        assert!(p.push(&frame(1, &l), timed(1)).unwrap());
        p.flush();
        assert!(!p.push(&frame(2, &l), timed(5)).unwrap());
        assert!(p.push(&frame(3, &l), timed(6)).unwrap());
    }

    #[test]
    fn discard_ready_keeps_the_cycle_in_step() {
        let l = layout(4);
        let mut p = decimating(0, 1, TimestampMode::Keep, l);
        assert!(p.push(&frame(0, &l), timed(0)).unwrap());
        p.discard_ready();
        assert!(!p.push(&frame(1, &l), timed(1)).unwrap());
        assert!(p.push(&frame(2, &l), timed(2)).unwrap());
        let out = pull_all(&mut p, &l);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, 2);
    }

    #[test]
    fn a_discontinuity_on_a_dropped_frame_reaches_the_next_output() {
        let l = layout(4);
        let mut p = decimating(0, 0, TimestampMode::Keep, l);
        let flagged = SampleMeta {
            discontinuity: true,
            ..timed(0)
        };
        p.push(&frame(0, &l), flagged).unwrap();
        p.push(&frame(1, &l), timed(1)).unwrap();
        let out = pull_all(&mut p, &l);
        assert_eq!(out.len(), 1);
        assert!(out[0].1.discontinuity);
    }

    #[test]
    fn without_decimation_every_frame_passes_with_its_own_time() {
        let l = layout(4);
        let mut p = ready(0, l, l);
        for i in 0..7u8 {
            p.push(&frame(i, &l), timed(i64::from(i))).unwrap();
            let out = pull_all(&mut p, &l);
            assert_eq!(out, vec![(i, timed(i64::from(i)))]);
        }
        assert_eq!((p.decimated(), p.resyncs(), p.decimation()), (0, 0, None));
    }
}
