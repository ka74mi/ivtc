use crate::nv12::Nv12Layout;

pub const BLOCK_WIDTH: usize = 16;
pub const BLOCK_HEIGHT: usize = 32;
const WINDOW_ROWS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOrder {
    TopFirst,
    BottomFirst,
}

impl FieldOrder {
    fn first_parity(self) -> usize {
        match self {
            Self::TopFirst => 0,
            Self::BottomFirst => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureError {
    PictureTooSmall,
    FrameTooShort,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombScore {
    pub mean: f64,
    pub max_block: f64,
}

pub const ZONES: usize = 3;
pub const REST: usize = 0;
pub const TELOP: usize = 1;
pub const LOGO: usize = 2;

const TELOP_START_PERCENT: usize = 85;
const LOGO_PICTURE_WIDTH: usize = 1920;
const LOGO_WIDTH: usize = 544;
const LOGO_HEIGHT: usize = 246;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zones {
    telop_row: usize,
    logo_cols: usize,
    logo_rows: usize,
}

impl Zones {
    pub const fn none() -> Self {
        Self {
            telop_row: usize::MAX,
            logo_cols: 0,
            logo_rows: 0,
        }
    }

    pub const fn new(telop_row: usize, logo_cols: usize, logo_rows: usize) -> Self {
        Self {
            telop_row,
            logo_cols,
            logo_rows,
        }
    }

    pub fn for_layout(layout: &Nv12Layout) -> Self {
        let telop_row = (layout.height as usize * TELOP_START_PERCENT / 100 / BLOCK_HEIGHT).max(1);
        let (logo_cols, logo_rows) = if layout.width as usize == LOGO_PICTURE_WIDTH {
            (
                LOGO_WIDTH.div_ceil(BLOCK_WIDTH),
                LOGO_HEIGHT.div_ceil(BLOCK_HEIGHT),
            )
        } else {
            (0, 0)
        };
        Self::new(telop_row, logo_cols, logo_rows)
    }

    fn zone(&self, block_x: usize, block_y: usize) -> usize {
        if block_y >= self.telop_row {
            TELOP
        } else if block_x < self.logo_cols && block_y < self.logo_rows {
            LOGO
        } else {
            REST
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Zone {
    pub sum: f64,
    pub area: f64,
    pub max_block: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ZonedComb(pub [Zone; ZONES]);

impl ZonedComb {
    pub fn whole(score: CombScore) -> Self {
        let mut zones = [Zone::default(); ZONES];
        zones[REST] = Zone {
            sum: score.mean,
            area: 1.0,
            max_block: score.max_block,
        };
        Self(zones)
    }

    pub fn max_block(&self, zone: usize) -> f64 {
        self.0[zone].max_block
    }

    pub fn combine(&self, telop_excluded: bool, logo_excluded: bool) -> CombScore {
        let mut sum = 0.0;
        let mut area = 0.0;
        let mut max_block: f64 = 0.0;
        for (zone, z) in self.0.iter().enumerate() {
            if (zone == TELOP && telop_excluded) || (zone == LOGO && logo_excluded) {
                continue;
            }
            sum += z.sum;
            area += z.area;
            max_block = max_block.max(z.max_block);
        }
        CombScore {
            mean: if area > 0.0 { sum / area } else { 0.0 },
            max_block,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZonedFeatures {
    pub comb_c: ZonedComb,
    pub comb_p: Option<ZonedComb>,
    pub sad_frame: Option<f64>,
}

impl ZonedFeatures {
    pub fn combine(&self, telop_excluded: bool, logo_excluded: bool) -> DetectionFeatures {
        DetectionFeatures {
            comb_c: self.comb_c.combine(telop_excluded, logo_excluded),
            comb_p: self
                .comb_p
                .map(|p| p.combine(telop_excluded, logo_excluded)),
            sad_frame: self.sad_frame,
        }
    }
}

impl From<DetectionFeatures> for ZonedFeatures {
    fn from(f: DetectionFeatures) -> Self {
        Self {
            comb_c: ZonedComb::whole(f.comb_c),
            comb_p: f.comb_p.map(ZonedComb::whole),
            sad_frame: f.sad_frame,
        }
    }
}

impl From<&FrameFeatures> for ZonedFeatures {
    fn from(f: &FrameFeatures) -> Self {
        DetectionFeatures::from(f).into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameFeatures {
    pub comb_c: CombScore,
    pub comb_p: Option<CombScore>,
    pub comb_n: Option<CombScore>,
    pub sad_fs: Option<f64>,
    pub sad_ss: Option<f64>,
    pub sad_po: Option<f64>,
    pub sad_co: f64,
    pub sad_frame: Option<f64>,
    pub mean_luma: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectionFeatures {
    pub comb_c: CombScore,
    pub comb_p: Option<CombScore>,
    pub sad_frame: Option<f64>,
}

impl From<&FrameFeatures> for DetectionFeatures {
    fn from(f: &FrameFeatures) -> Self {
        Self {
            comb_c: f.comb_c,
            comb_p: f.comb_p,
            sad_frame: f.sad_frame,
        }
    }
}

#[derive(Clone, Copy)]
struct Luma<'a> {
    data: &'a [u8],
    stride: usize,
    width: usize,
    height: usize,
}

impl<'a> Luma<'a> {
    fn new(data: &'a [u8], layout: &Nv12Layout) -> Self {
        Self {
            data,
            stride: layout.stride as usize,
            width: layout.width as usize,
            height: layout.height as usize,
        }
    }

    fn row(&self, y: usize) -> &'a [u8] {
        let start = y * self.stride;
        &self.data[start..start + self.width]
    }
}

fn sign_row(a: &[u8], b: &[u8], coring: i16, out: &mut [i8]) {
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        let d = i16::from(y) - i16::from(x);
        *o = i8::from(d > coring) - i8::from(d < -coring);
    }
}

fn reversal_counts(before: &[i8], after: &[i8], counts: &mut [u32]) {
    for ((a, b), count) in before
        .chunks(BLOCK_WIDTH)
        .zip(after.chunks(BLOCK_WIDTH))
        .zip(counts)
    {
        *count = a
            .iter()
            .zip(b)
            .map(|(&s, &t)| u8::from(s * t < 0))
            .sum::<u8>()
            .into();
    }
}

fn comb_zones(top: Luma, bottom: Luma, coring: i32, zones: &Zones) -> ZonedComb {
    let width = top.width;
    let height = top.height;
    let windows = height - WINDOW_ROWS + 1;
    let blocks_x = width.div_ceil(BLOCK_WIDTH);
    let blocks_y = windows.div_ceil(BLOCK_HEIGHT);
    let mut blocks = vec![0u64; blocks_x * blocks_y];
    let coring = coring.clamp(0, 255) as i16;

    let pick = |y: usize| {
        if y.is_multiple_of(2) {
            top.row(y)
        } else {
            bottom.row(y)
        }
    };

    let mut before = vec![0i8; width];
    let mut after = vec![0i8; width];
    let mut counts = vec![0u32; blocks_x];
    sign_row(pick(0), pick(1), coring, &mut before);
    for k in 0..=height - WINDOW_ROWS + 1 {
        sign_row(pick(k + 1), pick(k + 2), coring, &mut after);
        reversal_counts(&before, &after, &mut counts);
        for window in [(k < windows).then_some(k), k.checked_sub(1)]
            .into_iter()
            .flatten()
        {
            let row = (window / BLOCK_HEIGHT) * blocks_x;
            for (block, &count) in blocks[row..row + blocks_x].iter_mut().zip(&counts) {
                *block += u64::from(count);
            }
        }
        std::mem::swap(&mut before, &mut after);
    }

    let mut out = [Zone::default(); ZONES];
    for (i, &count) in blocks.iter().enumerate() {
        let (block_x, block_y) = (i % blocks_x, i / blocks_x);
        let cols = BLOCK_WIDTH.min(width - block_x * BLOCK_WIDTH);
        let rows = if block_y + 1 == blocks_y {
            height - block_y * BLOCK_HEIGHT
        } else {
            BLOCK_HEIGHT
        };
        let zone = &mut out[zones.zone(block_x, block_y)];
        zone.sum += count as f64;
        zone.area += (cols * rows) as f64;
        zone.max_block = zone
            .max_block
            .max(count as f64 / (BLOCK_WIDTH * BLOCK_HEIGHT) as f64);
    }
    ZonedComb(out)
}

fn comb_score(top: Luma, bottom: Luma, coring: i32) -> CombScore {
    comb_zones(top, bottom, coring, &Zones::none()).combine(false, false)
}

fn row_sum(row: &[u8]) -> u64 {
    row.iter().map(|&x| u32::from(x)).sum::<u32>().into()
}

fn row_sad(a: &[u8], b: &[u8]) -> u64 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| u32::from(x.abs_diff(y)))
        .sum::<u32>()
        .into()
}

fn field_sad(a: Luma, parity_a: usize, b: Luma, parity_b: usize) -> f64 {
    let rows = a.height / 2;
    let sum: u64 = (0..rows)
        .map(|k| row_sad(a.row(2 * k + parity_a), b.row(2 * k + parity_b)))
        .sum();
    sum as f64 / (rows * a.width) as f64
}

fn frame_sad(a: Luma, b: Luma) -> f64 {
    let sum: u64 = (0..a.height).map(|y| row_sad(a.row(y), b.row(y))).sum();
    sum as f64 / (a.height * a.width) as f64
}

fn mean_luma(a: Luma) -> f64 {
    let sum: u64 = (0..a.height).map(|y| row_sum(a.row(y))).sum();
    sum as f64 / (a.height * a.width) as f64
}

fn arrange<'a>(first_parity: usize, anchor: Luma<'a>, other: Luma<'a>) -> (Luma<'a>, Luma<'a>) {
    if first_parity == 0 {
        (anchor, other)
    } else {
        (other, anchor)
    }
}

fn check_sizes(
    layout: &Nv12Layout,
    cur: &[u8],
    prev: Option<&[u8]>,
    next: Option<&[u8]>,
) -> Result<(), FeatureError> {
    if (layout.height as usize) < WINDOW_ROWS {
        return Err(FeatureError::PictureTooSmall);
    }
    let size = layout.frame_size();
    if cur.len() < size
        || prev.is_some_and(|p| p.len() < size)
        || next.is_some_and(|n| n.len() < size)
    {
        return Err(FeatureError::FrameTooShort);
    }
    Ok(())
}

pub fn comb_current(
    layout: &Nv12Layout,
    coring: u8,
    cur: &[u8],
) -> Result<CombScore, FeatureError> {
    check_sizes(layout, cur, None, None)?;
    let cur = Luma::new(cur, layout);
    Ok(comb_score(cur, cur, i32::from(coring)))
}

pub fn comb_current_zoned(
    layout: &Nv12Layout,
    coring: u8,
    cur: &[u8],
    zones: &Zones,
    telop_excluded: bool,
    logo_excluded: bool,
) -> Result<CombScore, FeatureError> {
    check_sizes(layout, cur, None, None)?;
    let cur = Luma::new(cur, layout);
    Ok(comb_zones(cur, cur, i32::from(coring), zones).combine(telop_excluded, logo_excluded))
}

pub fn analyze_detection(
    layout: &Nv12Layout,
    order: FieldOrder,
    coring: u8,
    zones: &Zones,
    prev: Option<&[u8]>,
    cur: &[u8],
) -> Result<ZonedFeatures, FeatureError> {
    check_sizes(layout, cur, prev, None)?;
    let coring = i32::from(coring);
    let cur = Luma::new(cur, layout);
    let prev = prev.map(|d| Luma::new(d, layout));
    Ok(ZonedFeatures {
        comb_c: comb_zones(cur, cur, coring, zones),
        comb_p: prev.map(|p| {
            let (top, bottom) = arrange(order.first_parity(), cur, p);
            comb_zones(top, bottom, coring, zones)
        }),
        sad_frame: prev.map(|p| frame_sad(cur, p)),
    })
}

pub fn analyze_frame(
    layout: &Nv12Layout,
    order: FieldOrder,
    coring: u8,
    prev: Option<&[u8]>,
    cur: &[u8],
    next: Option<&[u8]>,
) -> Result<FrameFeatures, FeatureError> {
    check_sizes(layout, cur, prev, next)?;

    let coring = i32::from(coring);
    let first = order.first_parity();
    let second = 1 - first;
    let cur = Luma::new(cur, layout);
    let prev = prev.map(|d| Luma::new(d, layout));
    let next = next.map(|d| Luma::new(d, layout));

    let candidate = |other: Option<Luma>| {
        other.map(|o| {
            let (top, bottom) = arrange(first, cur, o);
            comb_score(top, bottom, coring)
        })
    };

    Ok(FrameFeatures {
        comb_c: comb_score(cur, cur, coring),
        comb_p: candidate(prev),
        comb_n: candidate(next),
        sad_fs: prev.map(|p| field_sad(cur, first, p, first)),
        sad_ss: prev.map(|p| field_sad(cur, second, p, second)),
        sad_po: prev.map(|p| field_sad(cur, first, p, second)),
        sad_co: field_sad(cur, first, cur, second),
        sad_frame: prev.map(|p| frame_sad(cur, p)),
        mean_luma: mean_luma(cur),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 32;
    const H: u32 = 64;

    fn layout() -> Nv12Layout {
        Nv12Layout::packed(W, H).unwrap()
    }

    fn frame(top: u8, bottom: u8) -> Vec<u8> {
        let l = layout();
        let mut buf = vec![128u8; l.frame_size()];
        for y in 0..H as usize {
            let v = if y % 2 == 0 { top } else { bottom };
            buf[y * W as usize..(y + 1) * W as usize].fill(v);
        }
        buf
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "actual={actual} expected={expected}"
        );
    }

    #[test]
    fn static_flat_frames_have_no_comb_and_no_difference() {
        let f = frame(100, 100);
        let r = analyze_frame(&layout(), FieldOrder::TopFirst, 4, Some(&f), &f, Some(&f)).unwrap();
        assert_eq!(r.comb_c.mean, 0.0);
        assert_eq!(r.comb_c.max_block, 0.0);
        assert_eq!(r.comb_p.unwrap().mean, 0.0);
        assert_eq!(r.comb_n.unwrap().mean, 0.0);
        assert_eq!(r.sad_fs, Some(0.0));
        assert_eq!(r.sad_ss, Some(0.0));
        assert_eq!(r.sad_po, Some(0.0));
        assert_eq!(r.sad_co, 0.0);
        assert_eq!(r.sad_frame, Some(0.0));
        assert_eq!(r.mean_luma, 100.0);
    }

    #[test]
    fn fully_combed_frame_counts_two_reversals_per_window_pixel() {
        let cur = frame(200, 50);
        let r = analyze_frame(&layout(), FieldOrder::TopFirst, 4, None, &cur, None).unwrap();
        assert_close(r.comb_c.mean, 2.0 * f64::from(H - 3) / f64::from(H));
        assert_close(r.comb_c.max_block, 2.0);
    }

    #[test]
    fn coring_suppresses_small_differences() {
        let cur = frame(200, 50);
        let r = analyze_frame(&layout(), FieldOrder::TopFirst, 150, None, &cur, None).unwrap();
        assert_eq!(r.comb_c.mean, 0.0);
        assert_eq!(r.comb_c.max_block, 0.0);
    }

    #[test]
    fn missing_neighbours_yield_none() {
        let cur = frame(10, 20);
        let r = analyze_frame(&layout(), FieldOrder::TopFirst, 4, None, &cur, None).unwrap();
        assert_eq!(r.comb_p, None);
        assert_eq!(r.comb_n, None);
        assert_eq!(r.sad_fs, None);
        assert_eq!(r.sad_ss, None);
        assert_eq!(r.sad_po, None);
        assert_eq!(r.sad_frame, None);
        assert_close(r.sad_co, 10.0);
    }

    #[test]
    fn top_first_candidates_pair_current_top_with_neighbour_bottom() {
        let prev = frame(0, 200);
        let cur = frame(200, 50);
        let next = frame(0, 50);
        let r = analyze_frame(
            &layout(),
            FieldOrder::TopFirst,
            4,
            Some(&prev),
            &cur,
            Some(&next),
        )
        .unwrap();
        assert!(r.comb_c.mean > 0.0);
        assert_eq!(r.comb_p.unwrap().mean, 0.0);
        assert!(r.comb_n.unwrap().mean > 0.0);
    }

    #[test]
    fn bottom_first_candidates_pair_current_bottom_with_neighbour_top() {
        let prev = frame(50, 0);
        let cur = frame(200, 50);
        let next = frame(200, 0);
        let r = analyze_frame(
            &layout(),
            FieldOrder::BottomFirst,
            4,
            Some(&prev),
            &cur,
            Some(&next),
        )
        .unwrap();
        assert!(r.comb_c.mean > 0.0);
        assert_eq!(r.comb_p.unwrap().mean, 0.0);
        assert!(r.comb_n.unwrap().mean > 0.0);

        let swapped = analyze_frame(
            &layout(),
            FieldOrder::TopFirst,
            4,
            Some(&prev),
            &cur,
            Some(&next),
        )
        .unwrap();
        assert!(swapped.comb_p.unwrap().mean > 0.0);
    }

    #[test]
    fn sad_metrics_follow_field_order() {
        let prev = frame(10, 25);
        let cur = frame(20, 30);

        let tff =
            analyze_frame(&layout(), FieldOrder::TopFirst, 4, Some(&prev), &cur, None).unwrap();
        assert_close(tff.sad_fs.unwrap(), 10.0);
        assert_close(tff.sad_ss.unwrap(), 5.0);
        assert_close(tff.sad_po.unwrap(), 5.0);
        assert_close(tff.sad_co, 10.0);
        assert_close(tff.sad_frame.unwrap(), 7.5);
        assert_close(tff.mean_luma, 25.0);

        let bff = analyze_frame(
            &layout(),
            FieldOrder::BottomFirst,
            4,
            Some(&prev),
            &cur,
            None,
        )
        .unwrap();
        assert_close(bff.sad_fs.unwrap(), 5.0);
        assert_close(bff.sad_ss.unwrap(), 10.0);
        assert_close(bff.sad_po.unwrap(), 20.0);
        assert_close(bff.sad_co, 10.0);
    }

    #[test]
    fn rejects_short_buffers_and_tiny_pictures() {
        let cur = frame(1, 2);
        assert_eq!(
            analyze_frame(&layout(), FieldOrder::TopFirst, 4, None, &cur[..10], None),
            Err(FeatureError::FrameTooShort)
        );
        assert_eq!(
            analyze_frame(
                &layout(),
                FieldOrder::TopFirst,
                4,
                Some(&cur[..10]),
                &cur,
                None
            ),
            Err(FeatureError::FrameTooShort)
        );
        let tiny = Nv12Layout::packed(8, 2).unwrap();
        let buf = vec![0u8; tiny.frame_size()];
        assert_eq!(
            analyze_frame(&tiny, FieldOrder::TopFirst, 4, None, &buf, None),
            Err(FeatureError::PictureTooSmall)
        );
    }

    #[test]
    fn honours_stride_padding() {
        let padded = Nv12Layout::new(W, H, W + 8, H + 2).unwrap();
        let mut buf = vec![255u8; padded.frame_size()];
        for y in 0..H as usize {
            let v = if y % 2 == 0 { 200 } else { 50 };
            let start = y * padded.stride as usize;
            buf[start..start + W as usize].fill(v);
        }
        let r = analyze_frame(&padded, FieldOrder::TopFirst, 4, None, &buf, None).unwrap();
        assert_close(r.comb_c.mean, 2.0 * f64::from(H - 3) / f64::from(H));
        assert_close(r.sad_co, 150.0);
        assert_close(r.mean_luma, 125.0);
    }

    fn reference_comb_score(top: Luma, bottom: Luma, coring: i32) -> CombScore {
        let cored = |a: u8, b: u8| {
            let d = i32::from(b) - i32::from(a);
            if d.abs() <= coring { 0 } else { d }
        };
        let (width, height) = (top.width, top.height);
        let windows = height - WINDOW_ROWS + 1;
        let blocks_x = width.div_ceil(BLOCK_WIDTH);
        let mut blocks = vec![0u64; blocks_x * windows.div_ceil(BLOCK_HEIGHT)];
        let mut total = 0u64;
        let pick = |y: usize| {
            if y.is_multiple_of(2) {
                top.row(y)
            } else {
                bottom.row(y)
            }
        };
        for y in 0..windows {
            let rows = [pick(y), pick(y + 1), pick(y + 2), pick(y + 3)];
            for x in 0..width {
                let d0 = cored(rows[0][x], rows[1][x]);
                let d1 = cored(rows[1][x], rows[2][x]);
                let d2 = cored(rows[2][x], rows[3][x]);
                let count = u64::from(d0 * d1 < 0) + u64::from(d1 * d2 < 0);
                total += count;
                blocks[(y / BLOCK_HEIGHT) * blocks_x + x / BLOCK_WIDTH] += count;
            }
        }
        CombScore {
            mean: total as f64 / (width * height) as f64,
            max_block: blocks.iter().copied().max().unwrap_or(0) as f64
                / (BLOCK_WIDTH * BLOCK_HEIGHT) as f64,
        }
    }

    fn pseudo_random(len: usize, seed: u32, amplitude: u32) -> Vec<u8> {
        let mut state = seed;
        (0..len)
            .map(|i| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                ((i % 61) as u32 * 3 + state % (amplitude + 1)).min(255) as u8
            })
            .collect()
    }

    #[test]
    fn comb_score_matches_the_straightforward_implementation() {
        for (w, h) in [(16, 4), (18, 6), (38, 70), (64, 64), (100, 132), (48, 200)] {
            let layout = Nv12Layout::packed(w, h).unwrap();
            for (seed, amplitude) in [(1, 0), (2, 3), (3, 40), (4, 255)] {
                let a = pseudo_random(layout.frame_size(), seed, amplitude);
                let b = pseudo_random(layout.frame_size(), seed + 10, amplitude);
                for coring in [0, 4, 30, 255] {
                    let (top, bottom) = (Luma::new(&a, &layout), Luma::new(&b, &layout));
                    assert_eq!(
                        comb_score(top, bottom, coring),
                        reference_comb_score(top, bottom, coring),
                        "{w}x{h} seed={seed} amplitude={amplitude} coring={coring}"
                    );
                }
            }
        }
    }

    #[test]
    fn detection_features_match_the_full_analysis() {
        let layout = Nv12Layout::packed(64, 40).unwrap();
        let prev = pseudo_random(layout.frame_size(), 7, 30);
        let cur = pseudo_random(layout.frame_size(), 8, 30);
        for zones in [
            Zones::none(),
            Zones::new(1, 2, 1),
            Zones::for_layout(&layout),
        ] {
            for order in [FieldOrder::TopFirst, FieldOrder::BottomFirst] {
                let full = analyze_frame(&layout, order, 4, Some(&prev), &cur, None).unwrap();
                let lite = analyze_detection(&layout, order, 4, &zones, Some(&prev), &cur).unwrap();
                assert_eq!(lite.combine(false, false), DetectionFeatures::from(&full));
                let first = analyze_detection(&layout, order, 4, &zones, None, &cur).unwrap();
                assert_eq!(first.combine(false, false).comb_c, full.comb_c);
                assert_eq!((first.comb_p, first.sad_frame), (None, None));
            }
        }
        assert_eq!(
            comb_current(&layout, 4, &cur).unwrap(),
            analyze_frame(&layout, FieldOrder::TopFirst, 4, None, &cur, None)
                .unwrap()
                .comb_c
        );
    }

    #[test]
    fn zones_split_the_blocks_and_exclusion_leaves_the_rest() {
        let layout = Nv12Layout::packed(64, 128).unwrap();
        let (a, b) = (
            pseudo_random(layout.frame_size(), 21, 255),
            pseudo_random(layout.frame_size(), 22, 255),
        );
        let (top, bottom) = (Luma::new(&a, &layout), Luma::new(&b, &layout));
        let zones = Zones::new(3, 2, 1);
        let zoned = comb_zones(top, bottom, 4, &zones);
        let whole = comb_score(top, bottom, 4);
        assert_eq!(zoned.combine(false, false), whole);
        let area: f64 = zoned.0.iter().map(|z| z.area).sum();
        assert_eq!(area, 64.0 * 128.0);
        assert!(zoned.0.iter().all(|z| z.area > 0.0));
        let rest = zoned.combine(true, true);
        assert_eq!(rest.max_block, zoned.max_block(REST));
        assert_eq!(rest.mean, zoned.0[REST].sum / zoned.0[REST].area);
        assert_eq!(
            zoned
                .max_block(TELOP)
                .max(zoned.max_block(LOGO))
                .max(rest.max_block),
            whole.max_block
        );
    }

    #[test]
    fn logo_zone_exists_only_for_1920_wide_pictures() {
        let wide = Nv12Layout::packed(1920, 1080).unwrap();
        let narrow = Nv12Layout::packed(1440, 1080).unwrap();
        assert_eq!(Zones::for_layout(&wide), Zones::new(28, 34, 8));
        assert_eq!(Zones::for_layout(&narrow), Zones::new(28, 0, 0));
    }
}
