use std::io::{self, Read};

use crate::input::read_frame;

pub const DEFAULT_SAME_THRESHOLD: f64 = 8.0;
pub const LIST_HEADER: &str =
    "kind,frame_first,frame_last,source_first,source_last,expected,actual";
pub const BUCKETS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];

const BLOCK: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub previous: bool,
    pub drop: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Sources {
    pub pictures: Vec<usize>,
    pub histogram: [usize; BUCKETS.len() + 1],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Combed,
    Excess,
    Short,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Issue {
    pub kind: Kind,
    pub frames: (usize, usize),
    pub sources: (usize, usize),
    pub expected: usize,
    pub actual: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub issues: Vec<Issue>,
}

impl Report {
    pub fn combed(&self) -> usize {
        self.of(Kind::Combed).count()
    }

    pub fn excess(&self) -> usize {
        self.of(Kind::Excess).map(|i| i.actual - i.expected).sum()
    }

    pub fn short(&self) -> usize {
        self.of(Kind::Short).map(|i| i.expected - i.actual).sum()
    }

    pub fn lost(&self) -> usize {
        self.of(Kind::Short).filter(|i| i.actual == 0).count()
    }

    fn of(&self, kind: Kind) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(move |i| i.kind == kind)
    }

    pub fn list(&self) -> String {
        let mut text = format!("{LIST_HEADER}\n");
        for issue in &self.issues {
            let kind = match issue.kind {
                Kind::Combed => "combed",
                Kind::Excess => "excess",
                Kind::Short => "short",
            };
            text.push_str(&format!(
                "{kind},{},{},{},{},{},{}\n",
                issue.frames.0,
                issue.frames.1,
                issue.sources.0,
                issue.sources.1,
                issue.expected,
                issue.actual
            ));
        }
        text
    }
}

/// ffmpeg の `telecine=pattern=23` が、n 番目のフィールドに使う元フレーム。
fn source_of_field(field: usize) -> usize {
    const GROUP: [usize; 10] = [0, 0, 1, 1, 1, 2, 2, 3, 3, 3];
    field / GROUP.len() * 4 + GROUP[field % GROUP.len()]
}

pub fn telecined_frames(sources: usize) -> usize {
    let fields = sources / 4 * 10 + [0, 2, 5, 7][sources % 4];
    fields / 2
}

fn difference(a: &[u8], b: &[u8], width: usize) -> f64 {
    let height = a.len() / width;
    let mut max = 0.0f64;
    for top in (0..height).step_by(BLOCK) {
        for left in (0..width).step_by(BLOCK) {
            let (mut sum, mut count) = (0u64, 0u64);
            for y in top..height.min(top + BLOCK) {
                for x in left..width.min(left + BLOCK) {
                    let index = y * width + x;
                    sum += u64::from(a[index].abs_diff(b[index]));
                    count += 1;
                }
            }
            max = max.max(sum as f64 / count as f64);
        }
    }
    max
}

/// 連続する元フレームを比べ、同じ絵に同じ番号を付ける。
/// 少しずつの変化が積み重なっても別の絵になるように、番号ごとの最初のフレームと比べる。
pub fn read_sources<R: Read>(
    mut reader: R,
    width: usize,
    height: usize,
    threshold: f64,
) -> io::Result<Sources> {
    let mut sources = Sources::default();
    let mut frame = vec![0u8; width * height];
    let mut first: Option<Vec<u8>> = None;
    let mut picture = 0;

    while read_frame(&mut reader, &mut frame)? {
        match first.as_mut() {
            None => first = Some(frame.clone()),
            Some(first) => {
                let value = difference(first, &frame, width);
                let bucket = BUCKETS.iter().take_while(|&&b| value >= b).count();
                sources.histogram[bucket] += 1;
                if value > threshold {
                    picture += 1;
                    first.copy_from_slice(&frame);
                }
            }
        }
        sources.pictures.push(picture);
    }
    Ok(sources)
}

pub fn parse_trace(text: &str) -> Result<Vec<Choice>, String> {
    let mut choices = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let error = || format!("トレースを解釈できません: {line}");
        let mut tokens = line.split_whitespace();
        if tokens.next() != Some("ivtc") {
            return Err(error());
        }
        let index = tokens.next().and_then(|t| t.strip_prefix('#'));
        if index.and_then(|t| t.parse().ok()) != Some(choices.len()) {
            return Err(error());
        }

        let (mut previous, mut drop) = (None, None);
        for token in tokens {
            match token {
                "w=C" => previous = Some(false),
                "w=P" => previous = Some(true),
                "drop=0" => drop = Some(false),
                "drop=1" => drop = Some(true),
                _ => {}
            }
        }
        choices.push(Choice {
            previous: previous.ok_or_else(error)?,
            drop: drop.ok_or_else(error)?,
        });
    }
    Ok(choices)
}

pub fn score(pictures: &[usize], choices: &[Choice]) -> Result<Report, String> {
    let expected_frames = telecined_frames(pictures.len());
    if choices.is_empty() || choices.len() > expected_frames {
        return Err(format!(
            "フレーム数が合いません: トレース {} / 元映像から求めた上限 {expected_frames}",
            choices.len()
        ));
    }

    let covered = source_of_field(2 * (choices.len() - 1)) + 1;
    let count = pictures[covered - 1] + 1;
    let mut expected = vec![0usize; count];
    let mut actual = vec![0usize; count];
    let mut sources = vec![(usize::MAX, 0usize); count];
    let mut frames = vec![(usize::MAX, 0usize); count];
    let widen = |range: &mut (usize, usize), value: usize| {
        *range = (range.0.min(value), range.1.max(value));
    };

    for (source, &picture) in pictures[..covered].iter().enumerate() {
        expected[picture] += 1;
        widen(&mut sources[picture], source);
    }

    let mut issues = Vec::new();
    for (i, choice) in choices.iter().enumerate() {
        let source = source_of_field(2 * i);
        let picture = pictures[source];
        widen(&mut frames[picture], i);
        if choice.drop {
            continue;
        }
        actual[picture] += 1;

        let partner = if choice.previous {
            (2 * i).checked_sub(1)
        } else {
            Some(2 * i + 1)
        };
        let partner = partner.map(source_of_field);
        if partner.map(|p| pictures[p]) != Some(picture) {
            issues.push(Issue {
                kind: Kind::Combed,
                frames: (i, i),
                sources: (source, partner.unwrap_or(source)),
                expected: 0,
                actual: 1,
            });
        }
    }

    for picture in 0..count {
        let kind = match actual[picture].cmp(&expected[picture]) {
            std::cmp::Ordering::Equal => continue,
            std::cmp::Ordering::Greater => Kind::Excess,
            std::cmp::Ordering::Less => Kind::Short,
        };
        issues.push(Issue {
            kind,
            frames: frames[picture],
            sources: sources[picture],
            expected: expected[picture],
            actual: actual[picture],
        });
    }

    Ok(Report { issues })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4 フレーム周期の各出力の (weave が前フレーム, drop)。AA BB BC CD DD の BC を捨てる。
    fn ideal(frames: usize) -> Vec<Choice> {
        (0..frames)
            .map(|i| Choice {
                previous: matches!(i % 5, 2 | 3),
                drop: i % 5 == 2,
            })
            .collect()
    }

    #[test]
    fn field_mapping_matches_ffmpeg_pattern_23() {
        let pairs: Vec<_> = (0..telecined_frames(8))
            .map(|i| (source_of_field(2 * i), source_of_field(2 * i + 1)))
            .collect();
        let expected = [
            (0, 0),
            (1, 1),
            (1, 2),
            (2, 3),
            (3, 3),
            (4, 4),
            (5, 5),
            (5, 6),
            (6, 7),
            (7, 7),
        ];
        assert_eq!(pairs, expected);
        assert_eq!([1, 2, 3, 4, 20].map(telecined_frames), [1, 2, 3, 5, 25]);
    }

    #[test]
    fn ideal_decisions_have_no_issues_even_with_held_pictures() {
        for hold in [1, 2, 3, 40] {
            let pictures: Vec<usize> = (0..40).map(|s| s / hold).collect();
            let report = score(&pictures, &ideal(50)).unwrap();
            assert_eq!(report.issues, [], "hold {hold}");
        }
    }

    #[test]
    fn counts_frames_that_were_not_decimated() {
        let pictures: Vec<usize> = (0..40).collect();
        let mut choices = ideal(50);
        choices.iter_mut().for_each(|c| c.drop = false);
        let report = score(&pictures, &choices).unwrap();
        assert_eq!(
            (report.combed(), report.excess(), report.short()),
            (0, 10, 0)
        );
    }

    #[test]
    fn detects_a_wrong_weave() {
        let pictures: Vec<usize> = (0..8).collect();
        let mut choices = ideal(10);
        choices[3].previous = false;
        let report = score(&pictures, &choices).unwrap();
        assert_eq!(report.combed(), 1);
        assert_eq!(report.issues[0].frames, (3, 3));
        assert_eq!(report.issues[0].sources, (2, 3));
    }

    #[test]
    fn detects_a_wrong_drop_as_one_lost_and_one_extra() {
        let pictures: Vec<usize> = (0..8).collect();
        let mut choices = ideal(10);
        choices[2].drop = false;
        choices[4].drop = true;
        let report = score(&pictures, &choices).unwrap();
        assert_eq!((report.excess(), report.short(), report.lost()), (1, 1, 1));
    }

    #[test]
    fn scores_a_shorter_trace_only_as_far_as_it_reaches() {
        let pictures: Vec<usize> = (0..40).collect();
        assert_eq!(score(&pictures, &ideal(10)).unwrap().issues, []);
        assert!(score(&pictures, &ideal(51)).is_err());
        assert!(score(&pictures, &[]).is_err());
    }

    #[test]
    fn gives_one_number_to_noisy_copies_and_a_new_one_to_a_local_change() {
        let (width, height) = (64, 48);
        let base = vec![100u8; width * height];
        let noisy: Vec<u8> = (0..base.len()).map(|i| 100 + (i % 3) as u8).collect();
        let mut mouth = base.clone();
        for y in 16..32 {
            for x in 16..32 {
                mouth[y * width + x] = 140;
            }
        }
        let input = [base.clone(), noisy, mouth, base].concat();
        let sources = read_sources(input.as_slice(), width, height, 4.0).unwrap();
        assert_eq!(sources.pictures, [0, 0, 1, 2]);
        assert_eq!(sources.histogram, [0, 1, 0, 0, 0, 2]);
    }

    #[test]
    fn compares_with_the_first_frame_so_slow_changes_are_not_merged_forever() {
        let input: Vec<u8> = (0..6u8).flat_map(|i| vec![i * 2; 256]).collect();
        let sources = read_sources(input.as_slice(), 16, 16, 3.0).unwrap();
        assert_eq!(sources.pictures, [0, 0, 1, 1, 2, 2]);
    }

    #[test]
    fn rejects_broken_traces() {
        let good = "ivtc #0 t=0.000 w=P wl=0 drop=1 out=-\n";
        assert_eq!(
            parse_trace(good).unwrap(),
            [Choice {
                previous: true,
                drop: true
            }]
        );
        for bad in ["ivtc #1 w=C drop=0", "ivtc #0 wl=1 drop=0", "other"] {
            assert!(parse_trace(bad).is_err(), "{bad}");
        }
    }
}
