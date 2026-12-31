use image::{imageops, GrayImage, Luma};
use labelize::job::coverage::{inspect_composition, Body, SymbolId, SymbolIntent, SymbolMask};

fn paper(w: u32, h: u32) -> GrayImage {
    GrayImage::from_pixel(w, h, Luma([255]))
}

// Independent bar/space run widths from the unobstructed ABC123 fixture.
// This is the physical symbol only. All four layer variants use this mask.
fn reference() -> GrayImage {
    let mut body = paper(202, 128);
    let mut x = 0;
    for (i, digit) in b"2112141113231311231313211232212232112211321411222331112"
        .iter()
        .enumerate()
    {
        for _ in 0..2 * (digit - b'0') {
            if i % 2 == 0 {
                for y in 0..128 {
                    body.put_pixel(x, y, Luma([0]));
                }
            }
            x += 1;
        }
    }
    assert_eq!(x, 202);
    body
}

fn symbol(left: i64, top: i64, pattern: &GrayImage) -> SymbolIntent {
    SymbolIntent::new(
        SymbolId::single(2),
        SymbolMask::from_pixels(left, top, pattern).unwrap(),
    )
}

#[test]
fn final_ink_not_geometric_overlap_controls_the_result() {
    let bars = reference();
    let mut intent = symbol(79, 24, &bars);
    intent.quiet = Some([59, 24, 301, 152]);
    for (x, w, behind, dots) in [
        (328, 120, false, 0),
        (112, 120, true, 0),
        (112, 120, false, 8192),
        (40, 280, false, 14080),
    ] {
        let mut frame = paper(800, 320);
        let block = GrayImage::new(w, 128);
        imageops::overlay(&mut frame, &block, x, 24);
        imageops::overlay(&mut frame, &bars, 79, 24);
        if !behind {
            imageops::overlay(&mut frame, &block, x, 24);
        }
        let result = inspect_composition(&frame, 1, std::slice::from_ref(&intent)).unwrap();
        let r = &result[0];
        assert_eq!(r.body_change.map_or(0, |v| v.changed_dots), dots);
        assert_eq!(
            r.check.body,
            if dots == 0 {
                Body::Intact
            } else {
                Body::Damaged
            }
        );
        if dots == 8192 {
            assert_eq!(r.body_change.unwrap().bounds_dots, [112, 24, 232, 152]);
        }
        // Unrelated ink, including an ellipse in a remote corner, is irrelevant.
        frame.put_pixel(701, 251, Luma([0]));
        assert_eq!(
            result,
            inspect_composition(&frame, 1, std::slice::from_ref(&intent)).unwrap()
        );
    }
}

#[test]
fn transforms_scale_and_polarity_preserve_physical_evidence() {
    let source = imageops::flip_horizontal(&reference());
    for pattern in [
        source.clone(),
        imageops::rotate90(&source),
        imageops::rotate180(&source),
        imageops::rotate270(&source),
    ] {
        for reversed in [false, true] {
            let mut intent = symbol(1, 2, &pattern);
            intent.reversed = reversed;
            let mut page = paper(pattern.width() + 4, pattern.height() + 4);
            imageops::overlay(&mut page, &pattern, 1, 2);
            if reversed {
                imageops::invert(&mut page);
            }
            let check = |p: &GrayImage, k| {
                inspect_composition(p, k, std::slice::from_ref(&intent))
                    .unwrap()
                    .remove(0)
            };
            assert_eq!(check(&page, 1).check.body, Body::Intact);
            let hit = page.get_pixel_mut(3, 7);
            hit[0] = 255 - hit[0];
            for k in 1..=4 {
                let scaled = imageops::resize(
                    &page,
                    page.width() * k,
                    page.height() * k,
                    imageops::FilterType::Nearest,
                );
                let change = check(&scaled, k).body_change.unwrap();
                assert_eq!((change.bounds_dots, change.changed_dots), ([3, 7, 4, 8], 1));
            }
        }
    }
}

#[test]
fn quiet_and_caption_impacts_do_not_count_as_body_damage() {
    let body = reference();
    let mut frame = paper(240, 165);
    imageops::overlay(&mut frame, &body, 15, 4);
    let mut intent = symbol(15, 4, &body);
    intent.caption = Some(SymbolMask::from_bits([21, 135, 25, 136], vec![0xa0]).unwrap());
    intent.quiet = Some([5, 4, 227, 132]);
    frame.put_pixel(21, 135, Luma([0]));
    frame.put_pixel(12, 8, Luma([0]));
    let check = inspect_composition(&frame, 1, &[intent]).unwrap().remove(0);
    assert_eq!(check.check.body, Body::Intact);
    assert_eq!(
        check.caption_change.unwrap().bounds_dots,
        [23, 135, 24, 136]
    );
    assert_eq!(check.quiet_change.unwrap().bounds_dots, [12, 8, 13, 9]);
}

#[test]
fn lost_clipped_and_ambiguous_ink_are_distinct() {
    let mut page = reference();
    let inspect = |p: &GrayImage, x| {
        inspect_composition(p, 1, &[symbol(x, 0, &reference())])
            .unwrap()
            .remove(0)
    };
    assert_eq!(inspect(&page, -202).check.body, Body::Missing);
    assert_eq!(inspect(&page, -1).check.body, Body::Damaged);
    page.put_pixel(0, 0, Luma([85]));
    let result = inspect(&page, 0);
    assert_eq!(result.check.body, Body::Uncertain);
    assert_eq!(result.uncertain.unwrap().changed_dots, 1);
}

#[test]
fn masks_and_budgets_are_validated_before_comparison() {
    assert!(SymbolMask::from_bits([i64::MIN, 0, i64::MAX, 3], vec![]).is_err());
    assert!(SymbolMask::from_bits([0, 0, 3, 1], vec![1]).is_err());
    assert!(SymbolMask::from_pixels(i64::MAX, 0, &reference()).is_err());
    let page = paper(240, 165);
    let a = symbol(0, 0, &reference());
    let mut b = a.clone();
    assert!(inspect_composition(&page, 1, &[a.clone(), b.clone()]).is_err());
    b.id.page = 2;
    assert!(inspect_composition(&page, 1, &[a.clone(), b]).is_err());
    assert!(inspect_composition(&page, 0, std::slice::from_ref(&a)).is_err());
    for n in [16, 17] {
        let many: Vec<_> = (1..=n)
            .map(|source| {
                let mut i = a.clone();
                i.id.source = source;
                i.quiet = Some([0, 0, 4096, 4096]);
                i
            })
            .collect();
        assert_eq!(inspect_composition(&page, 1, &many).is_ok(), n == 16);
    }
}

#[test]
fn a_retail_caption_in_the_guard_band_preserves_module_checks() {
    let mut bars = paper(8, 3);
    for y in 0..3 {
        for x in [0, 7] {
            bars.put_pixel(x, y, Luma([0]));
        }
    }
    let mut s = symbol(0, 0, &bars);
    s.caption = Some(SymbolMask::from_bits([0, 2, 8, 3], vec![0b1010_1000]).unwrap());
    let check = |frame: &GrayImage| {
        inspect_composition(frame, 1, std::slice::from_ref(&s))
            .unwrap()
            .remove(0)
    };
    let mut frame = bars;
    frame.put_pixel(2, 2, Luma([0]));
    frame.put_pixel(4, 2, Luma([0]));
    let intact = check(&frame);
    assert_eq!(intact.check.body, Body::Intact);
    assert!(intact.caption_change.is_none());
    frame.put_pixel(4, 2, Luma([255]));
    let digit = check(&frame);
    assert_eq!(digit.check.body, Body::Intact);
    assert_eq!(digit.caption_change.unwrap().changed_dots, 1);
    frame.put_pixel(0, 2, Luma([255]));
    let guard = check(&frame);
    assert_eq!(guard.check.body, Body::Damaged);
    assert_eq!(guard.body_change.unwrap().bounds_dots, [0, 2, 1, 3]);
}

#[test]
fn required_margin_beyond_paper_is_separate_from_ink_and_body_loss() {
    let mut frame = paper(30, 30);
    let mut bars = paper(10, 10);
    bars.put_pixel(0, 0, Luma([0]));
    imageops::overlay(&mut frame, &bars, 10, 10);
    let mut s = symbol(10, 10, &bars);
    s.quiet = Some([-5, 10, 25, 20]);
    frame.put_pixel(24, 12, Luma([0]));
    let r = inspect_composition(&frame, 1, &[s]).unwrap().remove(0);
    assert_eq!(r.check.body, Body::Intact);
    assert!(!r.clipped);
    let cut = r.quiet_clipping.unwrap();
    assert_eq!(cut.bounds_dots, [-5, 10, 0, 20]);
    assert_eq!(cut.changed_dots, 50);
    assert_eq!(r.quiet_change.unwrap().changed_dots, 1);
    let mut left = symbol(-5, 10, &bars);
    left.quiet = Some([-8, 10, 8, 20]);
    let r = inspect_composition(&frame, 1, &[left]).unwrap().remove(0);
    assert!(r.clipped);
    assert_eq!(r.quiet_clipping.unwrap().changed_dots, 30);
}

#[test]
fn solid_caption_overprint_is_distinct_from_padding_and_body_ink() {
    for reversed in [false, true] {
        let bars = reference();
        let mut frame = paper(210, 140);
        imageops::overlay(&mut frame, &bars, 0, 0);
        let mut intent = symbol(0, 0, &bars);
        intent.reversed = reversed;
        intent.caption = Some(SymbolMask::from_bits([4, 130, 12, 131], vec![0b0010_1000]).unwrap());
        for x in [4, 6, 8, 11] {
            frame.put_pixel(x, 130, Luma([0]));
        }
        if reversed {
            imageops::invert(&mut frame);
        }
        let inspect = |frame: &GrayImage| {
            inspect_composition(frame, 1, std::slice::from_ref(&intent))
                .unwrap()
                .remove(0)
        };
        assert!(inspect(&frame).caption_change.is_none());
        frame.put_pixel(7, 130, Luma([if reversed { 255 } else { 0 }]));
        let r = inspect(&frame);
        assert_eq!(r.check.body, Body::Intact);
        assert_eq!(r.caption_change.unwrap().bounds_dots, [7, 130, 8, 131]);
        assert_eq!(r.caption_change.unwrap().changed_dots, 1);
    }
}

#[test]
fn no_mask_clipping_intrusion_and_missing_are_distinct() {
    use labelize::job::coverage::MarginStatus::*;
    let mut frame = paper(240, 160);
    imageops::overlay(&mut frame, &reference(), 8, 16);
    let mut item = symbol(8, 16, &reference());
    let inspect = |page: &GrayImage, s: &SymbolIntent| {
        inspect_composition(page, 1, std::slice::from_ref(s)).unwrap()[0].inspection
    };
    assert_eq!(inspect(&frame, &item).status, Unsupported);
    item.quiet = Some([-12, 16, 230, 144]);
    let checked = inspect(&frame, &item);
    assert_eq!(checked.status, Clipped);
    assert_eq!(checked.widths_dots, Some([8, 0, 20, 0]));
    frame.put_pixel(6, 26, Luma([0]));
    let intrusion = inspect(&frame, &item);
    assert!(intrusion.clipped);
    assert_eq!(intrusion.status, Intruded);
    let mut missing = symbol(245, 16, &reference());
    missing.quiet = Some([225, 16, 467, 144]);
    assert_eq!(inspect(&frame, &missing).status, Failed);
}
