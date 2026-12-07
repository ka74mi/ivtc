use crate::passthrough::SampleMeta;

pub const CYCLE: u8 = 5;
pub const OUTPUT_AVG_TIME_PER_FRAME: i64 = 417_083;

const INPUT_AVG_TIME_PER_FRAME: i64 = 333_667;
const RESYNC_TOLERANCE: i64 = 2 * INPUT_AVG_TIME_PER_FRAME;
const OUTPUT_PERIOD_NUMERATOR: i128 = 10_000_000 * 1001;
const OUTPUT_PERIOD_DENOMINATOR: i128 = 24_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimestampMode {
    Keep,
    Regrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecimationConfig {
    pub phase: u8,
    pub timestamps: TimestampMode,
}

impl DecimationConfig {
    pub fn from_settings(phase: Option<&str>, timestamps: Option<&str>) -> Option<Self> {
        let phase = phase?.trim().parse::<u8>().ok().filter(|p| *p < CYCLE)?;
        let timestamps = match timestamps.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
            Some("keep") => TimestampMode::Keep,
            _ => TimestampMode::Regrid,
        };
        Some(Self { phase, timestamps })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Drop,
    Keep(SampleMeta),
}

fn grid_offset(index: u64) -> i64 {
    (i128::from(index) * OUTPUT_PERIOD_NUMERATOR / OUTPUT_PERIOD_DENOMINATOR) as i64
}

#[derive(Debug)]
pub struct Decimator {
    config: DecimationConfig,
    position: u8,
    anchor: Option<i64>,
    emitted: u64,
    carried_discontinuity: bool,
    resyncs: u64,
}

impl Decimator {
    pub fn new(config: DecimationConfig) -> Self {
        Self {
            config,
            position: 0,
            anchor: None,
            emitted: 0,
            carried_discontinuity: false,
            resyncs: 0,
        }
    }

    pub fn config(&self) -> DecimationConfig {
        self.config
    }

    pub fn resyncs(&self) -> u64 {
        self.resyncs
    }

    pub fn reset(&mut self) {
        self.position = 0;
        self.anchor = None;
        self.emitted = 0;
        self.carried_discontinuity = false;
    }

    pub fn drops_next(&self, discontinuity: bool) -> bool {
        let position = if discontinuity { 0 } else { self.position };
        position == self.config.phase
    }

    pub fn judge(&mut self, meta: SampleMeta) -> Verdict {
        if meta.discontinuity {
            self.position = 0;
            self.anchor = None;
            self.emitted = 0;
        }
        let dropped = self.position == self.config.phase;
        self.position = (self.position + 1) % CYCLE;
        let discontinuity = meta.discontinuity || self.carried_discontinuity;
        if dropped {
            self.carried_discontinuity = discontinuity;
            return Verdict::Drop;
        }
        self.carried_discontinuity = false;
        let meta = SampleMeta {
            discontinuity,
            ..meta
        };
        Verdict::Keep(match self.config.timestamps {
            TimestampMode::Keep => meta,
            TimestampMode::Regrid => self.regrid(meta),
        })
    }

    fn regrid(&mut self, meta: SampleMeta) -> SampleMeta {
        let Some(time) = meta.time else {
            return SampleMeta {
                time: None,
                length: None,
                ..meta
            };
        };
        let anchor = match self.anchor {
            Some(a) if (time - (a + grid_offset(self.emitted))).abs() <= RESYNC_TOLERANCE => a,
            previous => {
                if previous.is_some() {
                    self.resyncs += 1;
                }
                self.anchor = Some(time);
                self.emitted = 0;
                time
            }
        };
        let start = anchor + grid_offset(self.emitted);
        let end = anchor + grid_offset(self.emitted + 1);
        self.emitted += 1;
        SampleMeta {
            time: Some(start),
            length: Some(end - start),
            ..meta
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(time: i64) -> SampleMeta {
        SampleMeta {
            time: Some(time),
            length: Some(INPUT_AVG_TIME_PER_FRAME),
            discontinuity: false,
        }
    }

    fn input_time(index: i64) -> i64 {
        index * 10_010_000_000 / 30_000
    }

    fn decimator(phase: u8, timestamps: TimestampMode) -> Decimator {
        Decimator::new(DecimationConfig { phase, timestamps })
    }

    #[test]
    fn settings_accept_only_a_phase_inside_the_cycle() {
        let parse = |p: Option<&str>| DecimationConfig::from_settings(p, None);
        assert_eq!(parse(None), None);
        assert_eq!(parse(Some("")), None);
        assert_eq!(parse(Some("x")), None);
        assert_eq!(parse(Some("5")), None);
        assert_eq!(parse(Some("-1")), None);
        for phase in 0..CYCLE {
            let config = parse(Some(&format!(" {phase} "))).unwrap();
            assert_eq!(config.phase, phase);
        }
    }

    #[test]
    fn settings_default_to_regrid_and_recognize_keep() {
        let mode = |t: Option<&str>| {
            DecimationConfig::from_settings(Some("0"), t)
                .unwrap()
                .timestamps
        };
        assert_eq!(mode(None), TimestampMode::Regrid);
        assert_eq!(mode(Some("regrid")), TimestampMode::Regrid);
        assert_eq!(mode(Some("unknown")), TimestampMode::Regrid);
        assert_eq!(mode(Some("keep")), TimestampMode::Keep);
        assert_eq!(mode(Some(" KEEP ")), TimestampMode::Keep);
    }

    #[test]
    fn every_phase_drops_exactly_one_frame_in_five() {
        for phase in 0..CYCLE {
            let mut d = decimator(phase, TimestampMode::Keep);
            let dropped: Vec<i64> = (0..15)
                .filter(|&i| d.judge(meta(input_time(i))) == Verdict::Drop)
                .collect();
            let p = i64::from(phase);
            assert_eq!(dropped, vec![p, p + 5, p + 10], "phase={phase}");
        }
    }

    #[test]
    fn drops_next_agrees_with_judge() {
        let mut d = decimator(3, TimestampMode::Keep);
        for i in 0..20 {
            let m = SampleMeta {
                discontinuity: i == 7,
                ..meta(input_time(i))
            };
            let predicted = d.drops_next(m.discontinuity);
            assert_eq!(predicted, d.judge(m) == Verdict::Drop, "frame {i}");
        }
    }

    #[test]
    fn keep_mode_leaves_times_untouched() {
        let mut d = decimator(1, TimestampMode::Keep);
        assert_eq!(d.judge(meta(100)), Verdict::Keep(meta(100)));
        assert_eq!(d.judge(meta(200)), Verdict::Drop);
        assert_eq!(d.judge(meta(300)), Verdict::Keep(meta(300)));
    }

    #[test]
    fn a_dropped_discontinuity_is_carried_to_the_next_kept_frame() {
        let mut d = decimator(0, TimestampMode::Keep);
        let flagged = SampleMeta {
            discontinuity: true,
            ..meta(100)
        };
        assert_eq!(d.judge(flagged), Verdict::Drop);
        let Verdict::Keep(next) = d.judge(meta(200)) else {
            panic!("second frame must be kept");
        };
        assert!(next.discontinuity);
        let Verdict::Keep(after) = d.judge(meta(300)) else {
            panic!("third frame must be kept");
        };
        assert!(!after.discontinuity);
    }

    #[test]
    fn a_discontinuity_restarts_the_cycle() {
        let mut d = decimator(2, TimestampMode::Keep);
        for i in 0..4 {
            d.judge(meta(input_time(i)));
        }
        let flagged = SampleMeta {
            discontinuity: true,
            ..meta(input_time(4))
        };
        assert!(matches!(d.judge(flagged), Verdict::Keep(_)));
        assert!(matches!(d.judge(meta(input_time(5))), Verdict::Keep(_)));
        assert_eq!(d.judge(meta(input_time(6))), Verdict::Drop);
    }

    #[test]
    fn regrid_places_kept_frames_on_the_24000_1001_grid() {
        let mut d = decimator(2, TimestampMode::Regrid);
        let kept: Vec<SampleMeta> = (0..10)
            .filter_map(|i| match d.judge(meta(1_000 + input_time(i))) {
                Verdict::Keep(m) => Some(m),
                Verdict::Drop => None,
            })
            .collect();
        assert_eq!(kept.len(), 8);
        for (k, m) in kept.iter().enumerate() {
            assert_eq!(m.time, Some(1_000 + grid_offset(k as u64)), "k={k}");
            assert_eq!(
                m.length,
                Some(grid_offset(k as u64 + 1) - grid_offset(k as u64))
            );
        }
        let total: i64 = kept.iter().map(|m| m.length.unwrap()).sum();
        assert_eq!(total, grid_offset(8));
    }

    #[test]
    fn regrid_stays_close_to_the_input_without_resync_for_every_phase_and_start() {
        for phase in 0..CYCLE {
            for skip in 0..i64::from(CYCLE) {
                let mut d = decimator(phase, TimestampMode::Regrid);
                let mut worst = 0i64;
                for i in skip..skip + 3_000 {
                    let t = 7_777 + input_time(i);
                    if let Verdict::Keep(m) = d.judge(meta(t)) {
                        worst = worst.max((m.time.unwrap() - t).abs());
                    }
                }
                assert_eq!(d.resyncs(), 0, "phase={phase} skip={skip}");
                assert!(
                    worst <= INPUT_AVG_TIME_PER_FRAME + 2,
                    "phase={phase} skip={skip} worst={worst}"
                );
            }
        }
    }

    #[test]
    fn regrid_resyncs_when_the_input_jumps() {
        let mut d = decimator(4, TimestampMode::Regrid);
        for i in 0..8 {
            d.judge(meta(input_time(i)));
        }
        assert_eq!(d.resyncs(), 0);
        let jumped = 50_000_000;
        let mut first = None;
        for i in 8..13 {
            if let Verdict::Keep(m) = d.judge(meta(jumped + input_time(i - 8))) {
                first.get_or_insert(m);
            }
        }
        assert_eq!(d.resyncs(), 1);
        assert_eq!(first.unwrap().time, Some(jumped));
    }

    #[test]
    fn regrid_passes_through_samples_without_a_time() {
        let mut d = decimator(4, TimestampMode::Regrid);
        let untimed = SampleMeta::default();
        assert_eq!(d.judge(untimed), Verdict::Keep(untimed));
    }

    #[test]
    fn reset_forgets_the_cycle_and_the_anchor() {
        let mut d = decimator(0, TimestampMode::Regrid);
        for i in 0..7 {
            d.judge(meta(input_time(i)));
        }
        d.reset();
        assert_eq!(d.judge(meta(900)), Verdict::Drop);
        let Verdict::Keep(m) = d.judge(meta(1_300)) else {
            panic!("second frame must be kept");
        };
        assert_eq!(m.time, Some(1_300));
    }
}
