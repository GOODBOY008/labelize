/// Analyzes which ZPL elements contribute most to the pixel diff.
use std::path::Path;

use image::RgbaImage;

use crate::elements::label_element::LabelElement;
use crate::elements::label_info::LabelInfo;

use super::error::AnalyzeError;
use super::models::{ElementBBox, ElementDiffContribution, ElementType};

/// Compute bounding box for a rendered element.
pub fn compute_element_bbox(element: &LabelElement, index: usize) -> Option<ElementBBox> {
    let options = crate::DrawerOptions::default();
    let height = crate::drawers::renderer::canvas_dots(options.label_height_mm, options.dpmm);
    compute_bbox(element, index, height as u32)
}

fn compute_bbox(element: &LabelElement, index: usize, height: u32) -> Option<ElementBBox> {
    match element {
        LabelElement::Text(t) => {
            let font = &t.font;
            let h = font.height.max(10.0) as i32;
            let w = if let Some(ref block) = t.block {
                block.max_width.max(1)
            } else {
                // Estimate text width from font and data length
                let char_w = (font.width.max(1.0) * font.get_scale_x()) as i32;
                (char_w * t.text.len() as i32).max(1)
            };
            let block_h = if let Some(ref block) = t.block {
                let lines = block.max_lines.max(1);
                h * lines + block.line_spacing * (lines - 1)
            } else {
                h
            };
            Some(ElementBBox {
                x: t.position.x,
                y: t.position.y,
                width: w,
                height: block_h,
                element_index: index,
                element_type: ElementType::Text,
                zpl_command: "^A/^FD".to_string(),
            })
        }
        LabelElement::GraphicBox(g) => Some(ElementBBox {
            x: g.position.x,
            y: g.position.y,
            width: g.width.max(1),
            height: g.height.max(1),
            element_index: index,
            element_type: ElementType::GraphicBox,
            zpl_command: "^GB".to_string(),
        }),
        LabelElement::GraphicCircle(g) => Some(ElementBBox {
            x: g.position.x,
            y: g.position.y,
            width: g.circle_diameter.max(1),
            height: g.circle_diameter.max(1),
            element_index: index,
            element_type: ElementType::GraphicCircle,
            zpl_command: "^GC".to_string(),
        }),
        LabelElement::DiagonalLine(g) => Some(ElementBBox {
            x: g.position.x,
            y: g.position.y,
            width: g.width.max(1),
            height: g.height.max(1),
            element_index: index,
            element_type: ElementType::DiagonalLine,
            zpl_command: "^GD".to_string(),
        }),
        LabelElement::GraphicField(g) => {
            let rows = if g.row_bytes > 0 {
                g.total_bytes / g.row_bytes
            } else {
                1
            };
            Some(ElementBBox {
                x: g.position.x,
                y: g.position.y,
                width: (g.row_bytes * 8 * g.magnification_x).max(1),
                height: (rows * g.magnification_y).max(1),
                element_index: index,
                element_type: ElementType::GraphicField,
                zpl_command: "^GF".to_string(),
            })
        }
        _ => barcode_bbox(element, index, height),
    }
}

/// Use the renderer's positions, encoded dimensions and caption buffers.
/// In particular, a QR gap is a displacement, not a scale factor. Transparent
/// quiet zones must not attribute nearby fields to a QR symbol.
fn barcode_bbox(element: &LabelElement, index: usize, height: u32) -> Option<ElementBBox> {
    use crate::drawers::renderer::barcode_layout;
    use crate::elements::barcode_symbol::{BarcodeKind, PostalCode};
    let (element_type, command) = match element {
        LabelElement::Barcode128(_) => (ElementType::Barcode128, "^BC"),
        LabelElement::BarcodeEan13(_) => (ElementType::BarcodeEan13, "^BE"),
        LabelElement::BarcodeEan8(_) => (ElementType::Barcode, "^B8"),
        LabelElement::BarcodeUca(_) => (ElementType::Barcode, "^BU"),
        LabelElement::BarcodeUcpe(_) => (ElementType::Barcode, "^B9"),
        LabelElement::Barcode2of5(_) => (ElementType::Barcode2of5, "^B2"),
        LabelElement::Barcode39(_) => (ElementType::Barcode39, "^B3"),
        LabelElement::BarcodePdf417(_) => (ElementType::BarcodePdf417, "^B7"),
        LabelElement::BarcodeAztec(_) => (ElementType::BarcodeAztec, "^BO"),
        LabelElement::BarcodeDatamatrix(_) => (ElementType::BarcodeDatamatrix, "^BX"),
        LabelElement::BarcodeQr(_) => (ElementType::BarcodeQr, "^BQ"),
        LabelElement::Maxicode(_) => (ElementType::Maxicode, "^BD"),
        LabelElement::BarcodeSymbol(b) => match b.symbol.kind {
            BarcodeKind::Aztec { .. } => (ElementType::BarcodeAztec, "^BO"),
            BarcodeKind::Code11 { .. } => (ElementType::Barcode, "^B1"),
            BarcodeKind::Code49 { .. } => (ElementType::Barcode, "^B4"),
            BarcodeKind::Code93 => (ElementType::Barcode, "^BA"),
            BarcodeKind::Codablock { .. } => (ElementType::Barcode, "^BB"),
            BarcodeKind::MicroPdf417 { .. } => (ElementType::Barcode, "^BF"),
            BarcodeKind::Industrial2of5 => (ElementType::Barcode, "^BI"),
            BarcodeKind::Standard2of5 => (ElementType::Barcode, "^BJ"),
            BarcodeKind::Codabar { .. } => (ElementType::Barcode, "^BK"),
            BarcodeKind::Logmars => (ElementType::Barcode, "^BL"),
            BarcodeKind::Msi { .. } => (ElementType::Barcode, "^BM"),
            BarcodeKind::Plessey => (ElementType::Barcode, "^BP"),
            BarcodeKind::DataBar { .. } => (ElementType::Barcode, "^BR"),
            BarcodeKind::EanSupplement => (ElementType::Barcode, "^BS"),
            BarcodeKind::Tlc39 { .. } => (ElementType::Barcode, "^BT"),
            BarcodeKind::Postal(PostalCode::Planet) => (ElementType::Barcode, "^B5"),
            BarcodeKind::Postal(_) => (ElementType::Barcode, "^BZ"),
        },
        _ => return None,
    };

    let layout = barcode_layout::layout(element, height, &Default::default()).ok()?;
    let mut bounds = layout.parts.iter().filter_map(|part| part.bounds());
    let first = bounds.next()?;
    let mut area = bounds.try_fold(first, |area, other| {
        tiny_skia::IntRect::from_ltrb(
            area.left().min(other.left()),
            area.top().min(other.top()),
            area.right().max(other.right()),
            area.bottom().max(other.bottom()),
        )
    })?;
    if let LabelElement::BarcodeQr(qr) = element {
        let margin = 4 * qr.barcode.magnification.max(1);
        area = area.inset(margin, margin)?;
    }
    Some(ElementBBox {
        x: area.left(),
        y: area.top(),
        width: area.width() as i32,
        height: area.height() as i32,
        element_index: index,
        element_type,
        zpl_command: command.into(),
    })
}

/// Count red diff pixels (R>200, G<50, B<50, A>200) in the entire image.
pub fn count_red_pixels(img: &RgbaImage) -> u64 {
    let mut count = 0u64;
    for pixel in img.pixels() {
        if pixel[0] > 200 && pixel[1] < 50 && pixel[2] < 50 && pixel[3] > 200 {
            count += 1;
        }
    }
    count
}

/// Count red diff pixels within a rectangular region.
pub fn count_red_pixels_in_rect(img: &RgbaImage, x1: i32, y1: i32, x2: i32, y2: i32) -> u64 {
    let mut count = 0u64;
    let img_w = img.width() as i32;
    let img_h = img.height() as i32;

    let x1 = x1.max(0);
    let y1 = y1.max(0);
    let x2 = x2.min(img_w);
    let y2 = y2.min(img_h);

    for y in y1..y2 {
        for x in x1..x2 {
            let pixel = img.get_pixel(x as u32, y as u32);
            if pixel[0] > 200 && pixel[1] < 50 && pixel[2] < 50 && pixel[3] > 200 {
                count += 1;
            }
        }
    }
    count
}

/// Correlate diff pixels with element bounding boxes.
pub fn correlate_diff_regions(
    diff_image: &RgbaImage,
    bboxes: &[ElementBBox],
) -> Vec<ElementDiffContribution> {
    let total_red = count_red_pixels(diff_image);
    if total_red == 0 {
        return Vec::new();
    }

    let mut contributions: Vec<ElementDiffContribution> = bboxes
        .iter()
        .map(|bbox| {
            let diff_in_bbox = count_red_pixels_in_rect(
                diff_image,
                bbox.x,
                bbox.y,
                bbox.x + bbox.width,
                bbox.y + bbox.height,
            );
            let total_in_bbox = (bbox.width as u64) * (bbox.height as u64);
            let local_diff = if total_in_bbox > 0 {
                diff_in_bbox as f64 / total_in_bbox as f64 * 100.0
            } else {
                0.0
            };
            let contribution = diff_in_bbox as f64 / total_red as f64 * 100.0;

            ElementDiffContribution {
                bbox: bbox.clone(),
                diff_pixels_in_bbox: diff_in_bbox,
                total_pixels_in_bbox: total_in_bbox,
                local_diff_percent: local_diff,
                contribution_to_total: contribution,
                classification: None,
                position_offset: None,
            }
        })
        .collect();

    // Sort by contribution descending
    contributions.sort_by(|a, b| {
        b.contribution_to_total
            .partial_cmp(&a.contribution_to_total)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    contributions
}

/// Analyze a label: parse ZPL → compute bboxes → load diff image → correlate.
///
/// Classification is NOT performed here (requires the original ZPL string and
/// optionally the Labelary API).  Use `analyze_label_with_classification()`
/// for the full pipeline.
pub fn analyze_label(
    label: &LabelInfo,
    diff_image_path: &Path,
) -> Result<Vec<ElementDiffContribution>, AnalyzeError> {
    // Load diff image
    let diff_img = image::open(diff_image_path)
        .map_err(|_| AnalyzeError::DiffImageNotFound {
            path: diff_image_path.display().to_string(),
        })?
        .to_rgba8();

    // Compute bounding boxes
    let bboxes: Vec<ElementBBox> = label
        .elements
        .iter()
        .enumerate()
        .filter_map(|(i, el)| compute_bbox(el, i, diff_img.height()))
        .collect();

    if bboxes.is_empty() {
        return Err(AnalyzeError::NoElements);
    }

    Ok(correlate_diff_regions(&diff_img, &bboxes))
}

/// Full pipeline: analyze + classify diffs as ContentDiff / PositionDiff / Mixed.
///
/// `label_zpl` is needed to extract isolated snippets for classification.
/// Pass `use_labelary = false` to skip network calls (offline/unit-test mode).
pub fn analyze_label_with_classification(
    label: &LabelInfo,
    diff_image_path: &Path,
    label_zpl: &str,
    use_labelary: bool,
) -> Result<Vec<ElementDiffContribution>, AnalyzeError> {
    use super::diff_classifier::{classify_element_diffs, ClassifyOptions};

    let mut contributions = analyze_label(label, diff_image_path)?;

    // Load diff image again for offset detection (already decoded once above,
    // but that image is not accessible here — open a second time).
    let diff_img = image::open(diff_image_path)
        .map_err(|_| AnalyzeError::DiffImageNotFound {
            path: diff_image_path.display().to_string(),
        })?
        .to_rgba8();

    let classify_opts = ClassifyOptions {
        use_labelary,
        ..Default::default()
    };

    classify_element_diffs(&mut contributions, label_zpl, &diff_img, &classify_opts)?;

    Ok(contributions)
}

/// Format analysis results as a human-readable report.
pub fn format_analysis_report(contributions: &[ElementDiffContribution]) -> String {
    use super::models::{DiffClassification, PositionOffsetInfo};

    let mut report = String::new();
    report.push_str("Element Diff Contribution Analysis\n");
    report.push_str("==================================\n\n");
    report.push_str(&format!(
        "{:<6} {:<16} {:<8} {:<12} {:<8} {:<10} {:<14} {}\n",
        "Index", "Type", "Command", "DiffPixels", "Local%", "Contrib%", "Classification", "Offset"
    ));
    report.push_str(&"-".repeat(95));
    report.push('\n');

    for c in contributions {
        if c.diff_pixels_in_bbox == 0 {
            continue;
        }
        let class_str = match &c.classification {
            None => "-".to_string(),
            Some(DiffClassification::ContentDiff) => "Content".to_string(),
            Some(DiffClassification::PositionDiff) => "Position".to_string(),
            Some(DiffClassification::Mixed) => "Mixed".to_string(),
        };
        let offset_str = match &c.position_offset {
            None => String::new(),
            Some(PositionOffsetInfo {
                dx, dy, confidence, ..
            }) => {
                format!("dx={:+} dy={:+} ({:.0}%)", dx, dy, confidence * 100.0)
            }
        };
        report.push_str(&format!(
            "{:<6} {:<16} {:<8} {:<12} {:<8.2} {:<10.2} {:<14} {}\n",
            c.bbox.element_index,
            format!("{:?}", c.bbox.element_type),
            c.bbox.zpl_command,
            c.diff_pixels_in_bbox,
            c.local_diff_percent,
            c.contribution_to_total,
            class_str,
            offset_str,
        ));
    }
    report
}
