use crate::features::{CombScore, FrameFeatures};

const HEADER_PREFIX: &str = "frame,";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvError {
    MissingHeader,
    MissingColumn(&'static str),
    BadRow { line: usize },
}

struct Columns {
    comb_c_mean: usize,
    comb_c_max: usize,
    comb_p_mean: usize,
    comb_p_max: usize,
    comb_n_mean: usize,
    comb_n_max: usize,
    sad_fs: usize,
    sad_ss: usize,
    sad_po: usize,
    sad_co: usize,
    sad_frame: usize,
    mean_luma: usize,
}

impl Columns {
    fn locate(header: &str) -> Result<Self, CsvError> {
        let names: Vec<&str> = header.split(',').map(str::trim).collect();
        let find = |name: &'static str| {
            names
                .iter()
                .position(|&n| n == name)
                .ok_or(CsvError::MissingColumn(name))
        };
        Ok(Self {
            comb_c_mean: find("comb_c_mean")?,
            comb_c_max: find("comb_c_max")?,
            comb_p_mean: find("comb_p_mean")?,
            comb_p_max: find("comb_p_max")?,
            comb_n_mean: find("comb_n_mean")?,
            comb_n_max: find("comb_n_max")?,
            sad_fs: find("sad_fs")?,
            sad_ss: find("sad_ss")?,
            sad_po: find("sad_po")?,
            sad_co: find("sad_co")?,
            sad_frame: find("sad_frame")?,
            mean_luma: find("mean_luma")?,
        })
    }
}

fn optional(cells: &[&str], column: usize) -> Result<Option<f64>, ()> {
    match cells.get(column).map(|c| c.trim()) {
        None => Err(()),
        Some("") => Ok(None),
        Some(text) => text.parse().map(Some).map_err(|_| ()),
    }
}

fn required(cells: &[&str], column: usize) -> Result<f64, ()> {
    optional(cells, column)?.ok_or(())
}

fn comb(cells: &[&str], mean: usize, max: usize) -> Result<Option<CombScore>, ()> {
    Ok(match (optional(cells, mean)?, optional(cells, max)?) {
        (Some(mean), Some(max_block)) => Some(CombScore { mean, max_block }),
        (None, None) => None,
        _ => return Err(()),
    })
}

fn parse_row(cells: &[&str], c: &Columns) -> Result<FrameFeatures, ()> {
    Ok(FrameFeatures {
        comb_c: CombScore {
            mean: required(cells, c.comb_c_mean)?,
            max_block: required(cells, c.comb_c_max)?,
        },
        comb_p: comb(cells, c.comb_p_mean, c.comb_p_max)?,
        comb_n: comb(cells, c.comb_n_mean, c.comb_n_max)?,
        sad_fs: optional(cells, c.sad_fs)?,
        sad_ss: optional(cells, c.sad_ss)?,
        sad_po: optional(cells, c.sad_po)?,
        sad_co: required(cells, c.sad_co)?,
        sad_frame: optional(cells, c.sad_frame)?,
        mean_luma: required(cells, c.mean_luma)?,
    })
}

pub fn parse(text: &str) -> Result<Vec<FrameFeatures>, CsvError> {
    let mut lines = text.lines().enumerate();
    let columns = lines
        .by_ref()
        .find(|(_, line)| line.starts_with(HEADER_PREFIX))
        .map(|(_, header)| Columns::locate(header))
        .ok_or(CsvError::MissingHeader)??;

    let mut rows = Vec::new();
    for (index, line) in lines {
        if line.trim().is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split(',').collect();
        let row = parse_row(&cells, &columns).map_err(|()| CsvError::BadRow { line: index + 1 })?;
        rows.push(row);
    }
    Ok(rows)
}
