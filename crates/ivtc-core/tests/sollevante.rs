//! 動きの小さい 3:2 で、平均の縞量が誤った側を選んだ区間 (docs/data/sollevante-*.csv)。
use std::fs;
use std::path::Path;

use ivtc_core::decision::{Decision, Weave};
use ivtc_core::detector::{Detector, FrameTrace};
use ivtc_core::features_csv::parse;

/// 抜粋の先頭は 5 の倍数のフレームなので、番号を 5 で割った余りは元の映像と同じになる。
const TWO_TWO_START: usize = 3600;
const WEAVE_START: usize = 4650;

/// `ivtc-cli score` で縞が残ったフレーム (元の映像の番号)。
const COMBED: [usize; 48] = [
    3993, 3997, 3998, 4003, 4007, 4008, 4012, 4013, 4017, 4018, 4022, 4023, 4027, 4028, 4032, 4033,
    4037, 4038, 4041, 4043, 4047, 4048, 4052, 4053, 4057, 4058, 4062, 4063, 4067, 4068, 4072, 4073,
    4077, 4078, 4082, 4083, 4087, 4088, 4092, 4093, 4097, 4098, 4102, 4103, 4107, 4108, 4112, 4113,
];
const COMBED_BY_WEAVE: [usize; 3] = [4748, 4763, 4793];

fn run(name: &str) -> Vec<(Decision, FrameTrace)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../docs/data/sollevante-{name}.csv"));
    let rows = parse(&fs::read_to_string(path).unwrap()).unwrap();
    let mut detector = Detector::new();
    let mut decided: Vec<_> = rows
        .iter()
        .filter_map(|row| detector.push_traced(row))
        .collect();
    decided.extend(detector.flush_traced());
    decided
}

fn assert_woven_by_position(decided: &[(Decision, FrameTrace)], start: usize, frames: &[usize]) {
    let wrong: Vec<usize> = frames
        .iter()
        .copied()
        .filter(|&frame| {
            let expected = if matches!(frame % 5, 2 | 3) {
                Weave::Previous
            } else {
                Weave::Current
            };
            decided[frame - start].0.weave != expected
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn weak_motion_is_not_taken_for_two_two() {
    let decided = run("two-two");
    assert!(decided.iter().all(|(_, t)| !t.two_two));
    let kept: Vec<usize> = (3992..4117)
        .step_by(5)
        .filter(|frame| !decided[frame - TWO_TWO_START].0.drop)
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
    assert_woven_by_position(&decided, TWO_TWO_START, &COMBED);
}

#[test]
fn a_biased_mean_does_not_override_the_locked_position() {
    let decided = run("weave");
    assert_woven_by_position(&decided, WEAVE_START, &COMBED_BY_WEAVE);
}
