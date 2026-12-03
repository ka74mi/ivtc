use std::fs;
use std::path::Path;

use ivtc_core::decision::passthrough;
use ivtc_core::features_csv::{CsvError, parse};

const HEADER: &str = "frame,comb_c_mean,comb_c_max,comb_p_mean,comb_p_max,comb_n_mean,comb_n_max,sad_fs,sad_ss,sad_po,sad_co,sad_frame,mean_luma";

#[test]
fn parses_every_checked_in_csv() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data");
    let mut checked = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "csv") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let features = parse(&text).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
        assert!(!features.is_empty(), "{}", path.display());
        assert_eq!(passthrough(&features).len(), features.len());
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn skips_leading_memo_lines_and_reads_blank_optional_cells() {
    let text = format!(
        "メモ\n{HEADER}\n0,0.5,1.5,,,0.25,0.75,,,,3.0,,100.0\n\n1,0,0,0.1,0.2,0.3,0.4,1,2,3,4,5,6\n"
    );
    let features = parse(&text).unwrap();
    assert_eq!(features.len(), 2);

    let first = features[0];
    assert_eq!(first.comb_c.mean, 0.5);
    assert_eq!(first.comb_c.max_block, 1.5);
    assert!(first.comb_p.is_none());
    assert_eq!(first.comb_n.unwrap().max_block, 0.75);
    assert!(first.sad_fs.is_none() && first.sad_frame.is_none());
    assert_eq!(first.sad_co, 3.0);

    let second = features[1];
    assert_eq!(second.comb_p.unwrap().mean, 0.1);
    assert_eq!(second.sad_ss, Some(2.0));
    assert_eq!(second.mean_luma, 6.0);
}

#[test]
fn reports_structural_errors() {
    assert_eq!(parse("メモだけ\n"), Err(CsvError::MissingHeader));

    let without_luma = HEADER.trim_end_matches(",mean_luma");
    assert_eq!(
        parse(without_luma),
        Err(CsvError::MissingColumn("mean_luma"))
    );
}

#[test]
fn reports_the_line_of_a_bad_row() {
    let bad_number = format!("メモ\n{HEADER}\n0,x,1,,,,,,,,1,,1\n");
    assert_eq!(parse(&bad_number), Err(CsvError::BadRow { line: 3 }));

    let half_comb = format!("{HEADER}\n0,0,0,0.1,,,,,,,1,,1\n");
    assert_eq!(parse(&half_comb), Err(CsvError::BadRow { line: 2 }));

    let short = format!("{HEADER}\n0,0,0\n");
    assert_eq!(parse(&short), Err(CsvError::BadRow { line: 2 }));
}
