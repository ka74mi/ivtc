use std::io::{self, Read, Write};

use ivtc_core::features::Zones;
use ivtc_core::ivtc::{Ivtc, Picture};
use ivtc_core::passthrough::SampleMeta;

use crate::args::RunConfig;
use crate::input::read_frame;

pub const TIMES_HEADER: &str = "frame,time,length";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub input: u64,
    pub output: u64,
}

fn frame_time(index: u64) -> i64 {
    (i128::from(index) * 10_010_000_000 / 30_000) as i64
}

fn input_meta(index: u64) -> SampleMeta {
    SampleMeta {
        time: Some(frame_time(index)),
        length: Some(frame_time(index + 1) - frame_time(index)),
        discontinuity: false,
    }
}

struct Sink<'a> {
    video: &'a mut dyn Write,
    trace: Option<&'a mut dyn Write>,
    times: Option<&'a mut dyn Write>,
    output: u64,
}

impl Sink<'_> {
    fn write(&mut self, ivtc: &mut Ivtc, pictures: Vec<Picture>) -> io::Result<()> {
        if let Some(trace) = self.trace.as_mut() {
            for line in ivtc.take_log() {
                writeln!(trace, "{line}")?;
            }
        }
        for picture in pictures {
            self.video.write_all(&picture.data)?;
            if let Some(times) = self.times.as_mut() {
                let value = |v: Option<i64>| v.map(|v| v.to_string()).unwrap_or_default();
                writeln!(
                    times,
                    "{},{},{}",
                    self.output,
                    value(picture.meta.time),
                    value(picture.meta.length)
                )?;
            }
            self.output += 1;
        }
        Ok(())
    }
}

pub fn run<'a, R: Read>(
    mut reader: R,
    video: &'a mut dyn Write,
    trace: Option<&'a mut dyn Write>,
    mut times: Option<&'a mut dyn Write>,
    config: &RunConfig,
) -> Result<Summary, String> {
    let size = config.layout.frame_size();
    let read_error = |e: io::Error| format!("入力の読み込みに失敗しました: {e}");
    let write_error = |e: io::Error| format!("出力に失敗しました: {e}");

    let mut frame = vec![0u8; size];
    if !read_frame(&mut reader, &mut frame).map_err(read_error)? {
        return Err("入力にフレームがありません".to_string());
    }

    let mut ivtc = Ivtc::new(config.layout, config.order).with_record(trace.is_some());
    if !config.zones {
        ivtc = ivtc.with_zones(Zones::none());
    }
    if let Some(times) = times.as_mut() {
        writeln!(times, "{TIMES_HEADER}").map_err(write_error)?;
    }
    let mut sink = Sink {
        video,
        trace,
        times,
        output: 0,
    };

    let mut input = 0u64;
    loop {
        let pictures = ivtc
            .push(frame, input_meta(input))
            .map_err(|e| format!("IVTC の処理に失敗しました: {e:?}"))?;
        sink.write(&mut ivtc, pictures).map_err(write_error)?;
        input += 1;

        frame = vec![0u8; size];
        if !read_frame(&mut reader, &mut frame).map_err(read_error)? {
            break;
        }
    }
    let pictures = ivtc.finish();
    sink.write(&mut ivtc, pictures).map_err(write_error)?;

    Ok(Summary {
        input,
        output: sink.output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ivtc_core::features::FieldOrder;
    use ivtc_core::harness;
    use ivtc_core::nv12::Nv12Layout;
    use ivtc_core::overlay::log_line;
    use ivtc_core::synth::{Cadence, Motion, Segment, SynthFrame, generate, overlay_30i};

    const FRAMES: usize = 60;

    fn config(order: FieldOrder) -> RunConfig {
        RunConfig {
            layout: Nv12Layout::packed(96, 64).unwrap(),
            order,
            zones: true,
            trace: None,
            times: None,
        }
    }

    fn telecined(order: FieldOrder) -> Vec<SynthFrame> {
        let segment = Segment {
            cadence: Cadence::ThreeTwo { phase: 0 },
            motion: Motion::Pan { speed: 4 },
            scene: 1,
            start: 0,
            frames: FRAMES,
        };
        generate(&config(order).layout, order, &[segment]).unwrap()
    }

    fn bytes(frames: &[SynthFrame]) -> Vec<u8> {
        frames.iter().flat_map(|f| f.data.clone()).collect()
    }

    fn execute(input: &[u8], order: FieldOrder) -> (Summary, Vec<u8>, String, String) {
        let (mut video, mut trace, mut times) = (Vec::new(), Vec::new(), Vec::new());
        let summary = run(
            input,
            &mut video,
            Some(&mut trace),
            Some(&mut times),
            &config(order),
        )
        .unwrap();
        (
            summary,
            video,
            String::from_utf8(trace).unwrap(),
            String::from_utf8(times).unwrap(),
        )
    }

    #[test]
    fn matches_the_library_frame_for_frame_in_both_field_orders() {
        for order in [FieldOrder::TopFirst, FieldOrder::BottomFirst] {
            let frames = telecined(order);
            let expected = harness::run(&config(order).layout, order, &frames, true);
            let clean = harness::run(&config(order).layout, order, &frames, false);
            let (summary, video, trace, times) = execute(&bytes(&frames), order);

            let pictures: Vec<u8> = clean.pictures.iter().flat_map(|p| p.data.clone()).collect();
            assert!(video == pictures);
            let lines: Vec<String> = expected.entries.iter().map(log_line).collect();
            assert_eq!(trace.lines().collect::<Vec<_>>(), lines);

            let mut rows = times.lines();
            assert_eq!(rows.next(), Some(TIMES_HEADER));
            for (index, (row, picture)) in rows.by_ref().zip(&clean.pictures).enumerate() {
                let meta = picture.meta;
                let expected = format!("{index},{},{}", meta.time.unwrap(), meta.length.unwrap());
                assert_eq!(row, expected);
            }
            assert_eq!(times.lines().count(), clean.pictures.len() + 1);

            assert_eq!(summary.input, FRAMES as u64);
            assert_eq!(summary.output, clean.pictures.len() as u64);
            assert!(summary.output < summary.input);
        }
    }

    #[test]
    fn turning_zones_off_stops_the_exclusion() {
        let order = FieldOrder::TopFirst;
        let mut frames = telecined(order);
        for (index, frame) in frames.iter_mut().enumerate() {
            let layout = config(order).layout;
            overlay_30i(&layout, order, &mut frame.data, (0, 32, 96, 32), index);
        }
        let input = bytes(&frames);
        let excluded = |zones: bool| {
            let mut trace = Vec::new();
            let config = RunConfig {
                zones,
                ..config(order)
            };
            run(
                input.as_slice(),
                &mut Vec::new(),
                Some(&mut trace),
                None,
                &config,
            )
            .unwrap();
            String::from_utf8(trace)
                .unwrap()
                .lines()
                .filter(|line| !line.contains(" tl=0 "))
                .count()
        };

        assert!(excluded(true) > 0);
        assert_eq!(excluded(false), 0);
    }

    #[test]
    fn its_trace_can_be_scored() {
        let frames = telecined(FieldOrder::TopFirst);
        let trace = execute(&bytes(&frames), FieldOrder::TopFirst).2;
        let choices = crate::score::parse_trace(&trace).unwrap();

        assert_eq!(choices.len(), FRAMES);
        assert!(choices.iter().any(|c| c.drop));
        assert!(choices.iter().any(|c| c.previous));
        let pictures: Vec<usize> = (0..FRAMES / 5 * 4).collect();
        let report = crate::score::score(&pictures, &choices).unwrap();
        assert_eq!(report.short(), 0, "{report:?}");
    }

    #[test]
    fn side_outputs_do_not_change_the_video() {
        let input = bytes(&telecined(FieldOrder::TopFirst));
        let mut video = Vec::new();
        run(
            input.as_slice(),
            &mut video,
            None,
            None,
            &config(FieldOrder::TopFirst),
        )
        .unwrap();
        assert!(video == execute(&input, FieldOrder::TopFirst).1);
    }

    #[test]
    fn keeps_a_single_frame_and_rejects_empty_or_truncated_input() {
        let size = config(FieldOrder::TopFirst).layout.frame_size();
        let one = vec![128u8; size];
        let (summary, video, trace, _) = execute(&one, FieldOrder::TopFirst);
        assert_eq!(
            summary,
            Summary {
                input: 1,
                output: 1
            }
        );
        assert!(video == one);
        assert_eq!(trace.lines().count(), 1);

        for broken in [Vec::new(), vec![128u8; size + 10]] {
            let result = run(
                broken.as_slice(),
                &mut Vec::new(),
                None,
                None,
                &config(FieldOrder::TopFirst),
            );
            assert!(result.is_err());
        }
    }
}
