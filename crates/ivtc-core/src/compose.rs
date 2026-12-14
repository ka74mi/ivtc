use crate::decision::Weave;
use crate::features::FieldOrder;
use crate::nv12::Nv12Layout;

pub fn compose(
    layout: &Nv12Layout,
    order: FieldOrder,
    weave: Weave,
    previous: Option<&[u8]>,
    current: &[u8],
) -> Vec<u8> {
    let mut picture = current[..layout.frame_size()].to_vec();
    let Some(previous) = previous.filter(|_| weave == Weave::Previous) else {
        return picture;
    };
    let second = match order {
        FieldOrder::TopFirst => 1,
        FieldOrder::BottomFirst => 0,
    };
    let stride = layout.stride as usize;
    let width = layout.width as usize;
    let height = layout.height as usize;
    for (offset, rows) in [(0, height), (layout.uv_offset(), height / 2)] {
        for y in (second..rows).step_by(2) {
            let start = offset + y * stride;
            picture[start..start + width].copy_from_slice(&previous[start..start + width]);
        }
    }
    picture
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(layout: &Nv12Layout, base: u8) -> Vec<u8> {
        let stride = layout.stride as usize;
        (0..layout.frame_size())
            .map(|i| base + (i / stride) as u8)
            .collect()
    }

    fn rows(layout: &Nv12Layout, picture: &[u8]) -> Vec<u8> {
        picture
            .iter()
            .step_by(layout.stride as usize)
            .copied()
            .collect()
    }

    #[test]
    fn previous_weave_takes_the_second_field_of_both_planes() {
        let layout = Nv12Layout::packed(4, 4).unwrap();
        let (prev, cur) = (frame(&layout, 100), frame(&layout, 0));
        let top = compose(
            &layout,
            FieldOrder::TopFirst,
            Weave::Previous,
            Some(&prev),
            &cur,
        );
        assert_eq!(rows(&layout, &top), [0, 101, 2, 103, 4, 105]);
        let bottom = compose(
            &layout,
            FieldOrder::BottomFirst,
            Weave::Previous,
            Some(&prev),
            &cur,
        );
        assert_eq!(rows(&layout, &bottom), [100, 1, 102, 3, 104, 5]);
    }

    #[test]
    fn current_weave_and_a_missing_previous_frame_keep_the_current_picture() {
        let layout = Nv12Layout::packed(4, 4).unwrap();
        let (prev, cur) = (frame(&layout, 100), frame(&layout, 0));
        let order = FieldOrder::TopFirst;
        assert_eq!(
            compose(&layout, order, Weave::Current, Some(&prev), &cur),
            cur
        );
        assert_eq!(compose(&layout, order, Weave::Previous, None, &cur), cur);
    }
}
