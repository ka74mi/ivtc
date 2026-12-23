use std::path::PathBuf;

use ivtc_core::features::FieldOrder;
use ivtc_core::nv12::Nv12Layout;

use crate::score::DEFAULT_SAME_THRESHOLD;

pub const DEFAULT_CORING: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub layout: Nv12Layout,
    pub order: FieldOrder,
    pub coring: u8,
}

fn parse_number<T: std::str::FromStr>(name: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{name} の値が不正です: {value}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunConfig {
    pub layout: Nv12Layout,
    pub order: FieldOrder,
    pub zones: bool,
    pub trace: Option<PathBuf>,
    pub times: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoreConfig {
    pub width: usize,
    pub height: usize,
    pub threshold: f64,
    pub trace: PathBuf,
    pub list: Option<PathBuf>,
}

pub fn parse_score(args: &[String]) -> Result<ScoreConfig, String> {
    let (mut width, mut height, mut trace, mut list) = (None, None, None, None);
    let mut threshold = DEFAULT_SAME_THRESHOLD;

    let mut iter = args.iter();
    while let Some(name) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{name} に値がありません"))?;
        match name.as_str() {
            "--width" => width = Some(parse_number::<u32>(name, value)?),
            "--height" => height = Some(parse_number::<u32>(name, value)?),
            "--same-threshold" => {
                threshold = value
                    .parse()
                    .ok()
                    .filter(|t: &f64| t.is_finite() && *t >= 0.0)
                    .ok_or_else(|| format!("{name} は 0 以上の数値を指定してください: {value}"))?;
            }
            "--trace" => trace = Some(PathBuf::from(value)),
            "--list" => list = Some(PathBuf::from(value)),
            _ => return Err(format!("不明なオプションです: {name}")),
        }
    }

    let size = |value: Option<u32>, name: &str| match value {
        Some(0) | None => Err(format!("{name} に 1 以上の値が必要です")),
        Some(v) => Ok(v as usize),
    };
    Ok(ScoreConfig {
        width: size(width, "--width")?,
        height: size(height, "--height")?,
        threshold,
        trace: trace.ok_or("--trace が必要です")?,
        list,
    })
}

fn parse_input(
    args: &[String],
    mut extra: impl FnMut(&str, &str) -> Result<bool, String>,
) -> Result<(Nv12Layout, FieldOrder), String> {
    let mut width = None;
    let mut height = None;
    let mut order = None;

    let mut iter = args.iter();
    while let Some(name) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("{name} に値がありません"))?;
        match name.as_str() {
            "--width" => width = Some(parse_number::<u32>(name, value)?),
            "--height" => height = Some(parse_number::<u32>(name, value)?),
            "--field-order" => {
                order = Some(match value.as_str() {
                    "tff" => FieldOrder::TopFirst,
                    "bff" => FieldOrder::BottomFirst,
                    _ => return Err(format!("{name} は tff か bff を指定してください: {value}")),
                });
            }
            _ => {
                if !extra(name, value)? {
                    return Err(format!("不明なオプションです: {name}"));
                }
            }
        }
    }

    let width = width.ok_or("--width が必要です")?;
    let height = height.ok_or("--height が必要です")?;
    let order = order.ok_or("--field-order が必要です")?;
    let layout = Nv12Layout::packed(width, height)
        .map_err(|e| format!("画像サイズが不正です ({width}x{height}): {e:?}"))?;

    Ok((layout, order))
}

pub fn parse(args: &[String]) -> Result<Config, String> {
    let mut coring = DEFAULT_CORING;
    let (layout, order) = parse_input(args, |name, value| {
        if name != "--coring" {
            return Ok(false);
        }
        coring = parse_number::<u8>(name, value)?;
        Ok(true)
    })?;

    Ok(Config {
        layout,
        order,
        coring,
    })
}

pub fn parse_run(args: &[String]) -> Result<RunConfig, String> {
    let mut trace = None;
    let mut times = None;
    let mut zones = true;
    let (layout, order) = parse_input(args, |name, value| {
        match name {
            "--trace" => trace = Some(PathBuf::from(value)),
            "--times" => times = Some(PathBuf::from(value)),
            "--zones" => {
                zones = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("{name} は on か off を指定してください: {value}")),
                };
            }
            _ => return Ok(false),
        }
        Ok(true)
    })?;

    Ok(RunConfig {
        layout,
        order,
        zones,
        trace,
        times,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_required_options_with_default_coring() {
        let c = parse(&args(&[
            "--width",
            "1440",
            "--height",
            "1080",
            "--field-order",
            "tff",
        ]))
        .unwrap();
        assert_eq!(c.layout, Nv12Layout::packed(1440, 1080).unwrap());
        assert_eq!(c.order, FieldOrder::TopFirst);
        assert_eq!(c.coring, DEFAULT_CORING);
    }

    #[test]
    fn parses_bff_and_explicit_coring_in_any_order() {
        let c = parse(&args(&[
            "--coring",
            "9",
            "--field-order",
            "bff",
            "--height",
            "1080",
            "--width",
            "1920",
        ]))
        .unwrap();
        assert_eq!(c.order, FieldOrder::BottomFirst);
        assert_eq!(c.coring, 9);
        assert_eq!(c.layout.width, 1920);
    }

    #[test]
    fn rejects_missing_unknown_and_invalid_options() {
        assert!(parse(&args(&["--width", "8", "--height", "8"])).is_err());
        assert!(parse(&args(&["--width"])).is_err());
        assert!(parse(&args(&["--bogus", "1"])).is_err());
        assert!(
            parse(&args(&[
                "--width",
                "8",
                "--height",
                "8",
                "--field-order",
                "xyz"
            ]))
            .is_err()
        );
        assert!(
            parse(&args(&[
                "--width",
                "7",
                "--height",
                "8",
                "--field-order",
                "tff"
            ]))
            .is_err()
        );
        assert!(
            parse(&args(&[
                "--width",
                "8",
                "--height",
                "8",
                "--field-order",
                "tff",
                "--coring",
                "300"
            ]))
            .is_err()
        );
    }

    #[test]
    fn parses_run_with_and_without_side_outputs() {
        let base = [
            "--width",
            "1440",
            "--height",
            "1080",
            "--field-order",
            "bff",
        ];
        let plain = parse_run(&args(&base)).unwrap();
        assert_eq!(plain.order, FieldOrder::BottomFirst);
        assert_eq!(plain.layout, Nv12Layout::packed(1440, 1080).unwrap());
        assert_eq!((plain.trace, plain.times), (None, None));

        let mut full = base.to_vec();
        full.extend(["--trace", "a.log", "--times", "b.csv"]);
        let full = parse_run(&args(&full)).unwrap();
        assert_eq!(full.trace, Some(PathBuf::from("a.log")));
        assert_eq!(full.times, Some(PathBuf::from("b.csv")));
    }

    #[test]
    fn zones_are_on_unless_turned_off() {
        let base = ["--width", "8", "--height", "8", "--field-order", "tff"];
        assert!(parse_run(&args(&base)).unwrap().zones);
        for (value, expected) in [("on", Some(true)), ("off", Some(false)), ("0", None)] {
            let mut list = base.to_vec();
            list.extend(["--zones", value]);
            assert_eq!(parse_run(&args(&list)).ok().map(|c| c.zones), expected);
        }
    }

    #[test]
    fn rejects_options_of_the_other_subcommand() {
        let mut run = vec!["--width", "8", "--height", "8", "--field-order", "tff"];
        run.extend(["--coring", "4"]);
        assert!(parse_run(&args(&run)).is_err());

        let mut dump = vec!["--width", "8", "--height", "8", "--field-order", "tff"];
        dump.extend(["--trace", "a.log"]);
        assert!(parse(&args(&dump)).is_err());
    }

    #[test]
    fn parses_score_and_requires_its_inputs() {
        let base = ["--width", "1440", "--height", "1080", "--trace", "a.log"];
        let config = parse_score(&args(&base)).unwrap();
        assert_eq!((config.width, config.height), (1440, 1080));
        assert_eq!(config.threshold, DEFAULT_SAME_THRESHOLD);
        assert_eq!(config.list, None);

        assert!(parse_score(&args(&base[..4])).is_err());
        let mut negative = base.to_vec();
        negative.extend(["--same-threshold", "-1"]);
        assert!(parse_score(&args(&negative)).is_err());
    }
}
