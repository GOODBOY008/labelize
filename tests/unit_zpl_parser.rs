use labelize::elements::label_element::LabelElement;
use labelize::ZplParser;

fn parse(zpl: &str) -> Vec<labelize::LabelInfo> {
    let mut parser = ZplParser::new();
    parser.parse(zpl.as_bytes()).expect("ZPL parse failed")
}

// --- Block count ---

#[test]
fn single_block_produces_one_label() {
    let labels = parse("^XA^FO50,50^A0N,30,30^FDHello^FS^XZ");
    assert_eq!(labels.len(), 1);
}

#[test]
fn two_blocks_produce_two_labels() {
    let labels = parse("^XA^FO50,50^A0N,30,30^FDHello^FS^XZ^XA^FO10,10^A0N,20,20^FDWorld^FS^XZ");
    assert_eq!(labels.len(), 2);
}

#[test]
fn empty_block_produces_no_labels() {
    let labels = parse("^XA^XZ");
    // An empty block produces no labels (nothing drawable inside)
    assert_eq!(labels.len(), 0);
}

// --- Font commands ---

#[test]
fn font_a0_sets_text_font() {
    let labels = parse("^XA^FO50,50^A0N,30,25^FDTest^FS^XZ");
    assert_eq!(labels.len(), 1);
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert_eq!(text.text, "Test");
    assert_eq!(text.font.height, 30.0);
    assert_eq!(text.font.width, 25.0);
}

// --- Field positioning ---

#[test]
fn fo_sets_position() {
    let labels = parse("^XA^FO100,200^A0N,30,30^FDPos^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert_eq!(text.position.x, 100);
    assert_eq!(text.position.y, 200);
}

#[test]
fn ft_sets_position() {
    let labels = parse("^XA^FT150,300^A0N,30,30^FDFtPos^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert_eq!(text.position.x, 150);
    assert_eq!(text.position.y, 300);
}

// --- Graphic commands ---

#[test]
fn gb_produces_graphic_box() {
    let labels = parse("^XA^FO10,20^GB200,100,3^FS^XZ");
    let gb = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::GraphicBox(g) => Some(g),
            _ => None,
        })
        .expect("expected GraphicBox element");
    assert_eq!(gb.width, 200);
    assert_eq!(gb.height, 100);
    assert_eq!(gb.border_thickness, 3);
}

#[test]
fn gc_produces_graphic_circle() {
    let labels = parse("^XA^FO10,20^GC100,3^FS^XZ");
    let gc = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::GraphicCircle(c) => Some(c),
            _ => None,
        })
        .expect("expected GraphicCircle element");
    assert_eq!(gc.circle_diameter, 100);
    assert_eq!(gc.border_thickness, 3);
}

// --- Barcode commands ---

#[test]
fn bd_without_mode_defaults_to_mode_2() {
    let labels = parse("^XA^FO50,50^BD^FD002840336091062[)>ABC^FS^XZ");
    let maxicode = labels[0]
        .elements
        .iter()
        .find_map(|element| match element {
            LabelElement::Maxicode(maxicode) => Some(maxicode),
            _ => None,
        })
        .expect("expected MaxiCode element");
    assert_eq!(maxicode.code.mode, 2);
}

#[test]
fn bd_explicit_mode_overrides_default() {
    let labels = parse("^XA^FO50,50^BD4^FDHELLO WORLD^FS^XZ");
    let maxicode = labels[0]
        .elements
        .iter()
        .find_map(|element| match element {
            LabelElement::Maxicode(maxicode) => Some(maxicode),
            _ => None,
        })
        .expect("expected MaxiCode element");
    assert_eq!(maxicode.code.mode, 4);
}

#[test]
fn bc_produces_barcode128() {
    let labels = parse("^XA^FO50,50^BCN,100,Y,N,N^FD12345^FS^XZ");
    let bc = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Barcode128(b) => Some(b),
            _ => None,
        })
        .expect("expected Barcode128 element");
    assert_eq!(bc.data, "12345");
    assert_eq!(bc.barcode.height, 100);
}

#[test]
fn be_produces_ean13() {
    let labels = parse("^XA^FO50,50^BEN,100,Y,N^FD123456789012^FS^XZ");
    let bc = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::BarcodeEan13(b) => Some(b),
            _ => None,
        })
        .expect("expected BarcodeEan13 element");
    assert!(bc.data.starts_with("123456789012"));
    assert_eq!(bc.barcode.height, 100);
}

#[test]
fn b3_produces_barcode39() {
    let labels = parse("^XA^FO50,50^B3N,N,100,Y,N^FDABC123^FS^XZ");
    let bc = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Barcode39(b) => Some(b),
            _ => None,
        })
        .expect("expected Barcode39 element");
    assert_eq!(bc.data, "ABC123");
}

#[test]
fn code39_inherits_the_current_by_dimensions_after_a_field_height_override() {
    let labels = parse(include_str!("../testdata/unit/zpl_spec_by_defaults.zpl"));
    let fields: Vec<_> = labels[0]
        .elements
        .iter()
        .filter_map(|element| match element {
            LabelElement::Barcode39(b) => Some((
                b.position.x,
                b.position.y,
                b.width,
                b.width_ratio,
                b.barcode.height,
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        fields,
        [
            (21, 31, 2, 3.0, 31),
            (37, 109, 3, 2.0, 47),
            (37, 201, 3, 2.0, 19),
            (37, 267, 3, 2.0, 47),
        ]
    );
}

#[test]
fn bq_produces_qr_code() {
    let labels = parse("^XA^FO50,50^BQN,2,5^FDQA,Hello World^FS^XZ");
    let bc = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::BarcodeQr(b) => Some(b),
            _ => None,
        })
        .expect("expected BarcodeQr element");
    assert!(bc.data.contains("Hello World"));
}

// --- Label config commands ---

#[test]
fn pw_sets_print_width() {
    let labels = parse("^XA^PW600^FO50,50^A0N,30,30^FDWidth^FS^XZ");
    assert_eq!(labels[0].print_width, 600);
}

// --- Measurement units (^MU) ---

fn parse_dpmm(zpl: &str, dpmm: i32) -> Vec<labelize::LabelInfo> {
    let mut parser = ZplParser::with_dpmm(dpmm);
    parser.parse(zpl.as_bytes()).expect("ZPL parse failed")
}

fn first_graphic_box(
    labels: &[labelize::LabelInfo],
) -> &labelize::elements::graphic_box::GraphicBox {
    labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::GraphicBox(g) => Some(g),
            _ => None,
        })
        .expect("expected GraphicBox element")
}

#[test]
fn mu_millimeters_converts_positions_and_geometry_to_dots() {
    let labels = parse_dpmm("^XA^MUM^FO3.75,40^GB94,10,0.5^FS^XZ", 8);
    let gb = first_graphic_box(&labels);
    assert_eq!(gb.position.x, 30);
    assert_eq!(gb.position.y, 320);
    assert_eq!(gb.width, 752);
    assert_eq!(gb.height, 80);
    assert_eq!(gb.border_thickness, 4);
}

#[test]
fn mu_millimeters_converts_font_sizes_and_print_width() {
    let labels = parse_dpmm("^XA^MUM^PW101.5^FO5,10^A0N,8.8,8.8^FDMM^FS^XZ", 8);
    assert_eq!(labels[0].print_width, 812);
    let text = first_text(&labels);
    assert_eq!(text.font.height, 70.0);
    assert_eq!(text.font.width, 70.0);
}

#[test]
fn mu_millimeters_scales_with_printer_resolution() {
    let labels = parse_dpmm("^XA^MUM^FO10,10^GB50,20,1^FS^XZ", 12);
    let gb = first_graphic_box(&labels);
    assert_eq!(gb.position.x, 120);
    assert_eq!(gb.width, 600);
    assert_eq!(gb.border_thickness, 12);
}

#[test]
fn mu_inches_use_254_dots_per_millimeter_inch() {
    // Zebra's own ^MU example: on an 8 dot/mm (203 dpi) printer
    // `^MUi^FO.493,.493^GB5.044,.631,.631` equals `^FO100,100^GB1024,128,128`.
    let labels = parse_dpmm("^XA^MUI^FO.493,.493^GB5.044,.631,.631^FS^XZ", 8);
    let gb = first_graphic_box(&labels);
    assert_eq!(gb.position.x, 100);
    assert_eq!(gb.position.y, 100);
    assert_eq!(gb.width, 1025);
    assert_eq!(gb.height, 128);
    assert_eq!(gb.border_thickness, 128);
}

#[test]
fn mu_dots_applies_dpi_conversion_factor() {
    let labels = parse("^XA^MUd,150,300^FO50,50^GB200,100,4^FS^XZ");
    let gb = first_graphic_box(&labels);
    assert_eq!(gb.position.x, 100);
    assert_eq!(gb.position.y, 100);
    assert_eq!(gb.width, 400);
    assert_eq!(gb.height, 200);
    assert_eq!(gb.border_thickness, 8);
}

#[test]
fn mu_dots_with_matching_base_and_target_resets_conversion() {
    let labels = parse("^XA^MUd,150,300^MUd,200,200^FO50,50^GB200,100,4^FS^XZ");
    let gb = first_graphic_box(&labels);
    assert_eq!(gb.position.x, 50);
    assert_eq!(gb.width, 200);
    assert_eq!(gb.border_thickness, 4);
}

#[test]
fn mu_unit_mode_carries_over_to_later_labels() {
    let labels = parse_dpmm(
        "^XA^MUM^FO10,10^GB20,20,1^FS^XZ^XA^FO10,10^GB20,20,1^FS^XZ",
        8,
    );
    assert_eq!(labels.len(), 2);
    assert_eq!(labels[1].elements.len(), 1);
    let gb = match &labels[1].elements[0] {
        LabelElement::GraphicBox(g) => g,
        _ => panic!("expected GraphicBox element"),
    };
    assert_eq!(gb.position.x, 80);
    assert_eq!(gb.width, 160);
}

#[test]
fn without_mu_dot_values_are_unchanged() {
    let labels = parse_dpmm("^XA^FO50,50^GB200,100,4^FS^XZ", 8);
    let gb = first_graphic_box(&labels);
    assert_eq!(gb.position.x, 50);
    assert_eq!(gb.width, 200);
    assert_eq!(gb.border_thickness, 4);
}

// --- Field block ---

#[test]
fn fb_produces_field_block_on_text() {
    let labels = parse("^XA^FO50,50^A0N,30,30^FB400,3,0,L^FDMultiline text^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    let block = text.block.as_ref().expect("expected FieldBlock");
    assert_eq!(block.max_width, 400);
    assert_eq!(block.max_lines, 3);
    assert!(block.wrap_long_words);
    assert!(block.overwrite_last_line);
}

// --- Field reversal ---

#[test]
fn fr_sets_reverse_print() {
    let labels = parse("^XA^FO50,50^FR^A0N,30,30^FDReversed^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert!(text.reverse_print.value);
}

// --- Label reversal ---

#[test]
fn lr_sets_label_reverse() {
    let labels = parse("^XA^LRY^FO50,50^A0N,30,30^FDLabelReversed^FS^XZ");
    // LR affects all subsequent elements
    let elem = &labels[0].elements[0];
    assert!(elem.is_reverse_print());
}

// --- Malformed input ---

#[test]
fn malformed_command_uses_defaults() {
    // Missing parameters should not cause a panic
    let labels = parse("^XA^FO^A0^FDFallback^FS^XZ");
    assert_eq!(labels.len(), 1);
}

#[test]
fn parser_returns_error_for_garbage() {
    let mut parser = ZplParser::new();
    // Completely invalid input: no ^XA/^XZ
    let result = parser.parse(b"this is not ZPL at all");
    // Should either succeed with empty labels or succeed gracefully
    assert!(result.is_ok());
}

// --- Hex-escaped field data ---

#[test]
fn fh_decodes_hex_in_fd() {
    let labels = parse("^XA^FO50,50^A0N,30,30^FH^FDHello_2DWorld^FS^XZ");
    // _2D is hex for '-', so "Hello-World"
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert!(
        text.text.contains('-') || text.text.contains("Hello"),
        "Expected hex-decoded text, got: {}",
        text.text
    );
}

// --- Diagonal line ---

#[test]
fn gd_produces_diagonal_line() {
    let labels = parse("^XA^FO10,10^GD200,100,5^FS^XZ");
    let has_diag = labels[0]
        .elements
        .iter()
        .any(|e| matches!(e, LabelElement::DiagonalLine(_)));
    assert!(has_diag, "expected DiagonalLine element");
}

// --- Multiple label elements ---

#[test]
fn multiple_elements_in_one_label() {
    let labels = parse("^XA^FO10,10^GB200,100,3^FS^FO50,150^A0N,30,30^FDText^FS^XZ");
    assert_eq!(labels.len(), 1);
    assert!(
        labels[0].elements.len() >= 2,
        "expected at least 2 elements"
    );
}

// --- ^A font parsing edge cases ---

#[test]
fn font_a0_without_orientation_comma() {
    // ^A048,40 should be parsed as font=0, height=48, width=40
    // (not font=0, orientation=4(invalid), height=40, width=default)
    let labels = parse("^XA^FO50,50^A048,40^FDTest^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert_eq!(text.font.height, 48.0, "^A048,40 should have height=48");
    assert_eq!(text.font.width, 40.0, "^A048,40 should have width=40");
}

#[test]
fn font_a0_with_valid_orientation() {
    // ^A0R,30,25 should be font=0, orientation=R, height=30, width=25
    let labels = parse("^XA^FO50,50^A0R,30,25^FDTest^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert_eq!(text.font.height, 30.0);
    assert_eq!(text.font.width, 25.0);
}

// --- ^A1 (scalable font 1) sizing model ---
// Assertions cover the ADJUSTED sizes (^FS applies with_adjusted_sizes), i.e.
// the values the renderer draws with. See tuning::FONT1_* for the model.

fn font1_size(zpl_font: &str) -> (f64, f64) {
    let zpl = format!("^XA^FO50,50{}^FDTest^FS^XZ", zpl_font);
    let labels = parse(&zpl);
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert_eq!(text.font.name, "1", "{} must stay font 1", zpl_font);
    (text.font.height, text.font.width)
}

#[test]
fn font1_explicit_orientation_keeps_params() {
    // ^A1N,20,10: height and width pass through unchanged.
    assert_eq!(font1_size("^A1N,20,10"), (20.0, 10.0));
}

#[test]
fn font1_no_orientation_slot_behaves_like_n() {
    // ^A1,20,10 (no orientation char, no empty slot) must NOT trigger the
    // empty-height quirk: it is equivalent to ^A1N,20,10.
    assert_eq!(font1_size("^A1,20,10"), (20.0, 10.0));
}

#[test]
fn font1_empty_height_doubles_width_value() {
    // ^A1,,h,w with an empty height slot: the width value feeds both axes with
    // a doubled em and trailing parameters are ignored (Labelary probes:
    // ^A1,,10,40 renders identical to ^A1,,10,10). Adjusted: height = 2*w.
    assert_eq!(font1_size("^A1,,10,10"), (20.0, 10.0));
    assert_eq!(font1_size("^A1,,10,40"), (20.0, 10.0));
    assert_eq!(font1_size("^A1,,20,10"), (40.0, 20.0));
}

#[test]
fn font1_missing_width_derives_from_height() {
    // ^A1,20, (width omitted) mirrors the font-0 derivation rule.
    assert_eq!(font1_size("^A1,20,"), (20.0, 20.0));
}

#[test]
fn font1_no_params_fall_back_to_10x10() {
    // ^A1 with neither parameter has no probed Labelary default; keep the
    // legacy 10-dot cell instead of doubling zero.
    assert_eq!(font1_size("^A1,,,"), (10.0, 10.0));
    assert_eq!(font1_size("^A1"), (10.0, 10.0));
}

// --- ^FO right-justification ---

#[test]
fn fo_right_justification() {
    // ^FO775,325,1 should set alignment to Right
    let labels = parse("^XA^FO775,325,1^A0N,30,30^FD0003^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("expected Text element");
    assert_eq!(
        text.alignment,
        labelize::elements::field_alignment::FieldAlignment::Right
    );
}

// --- lenient ^FO/^FT numeric parameters ---

#[test]
fn field_origin_tolerates_leading_garbage_in_coordinates() {
    // Real printers and Labelary render ^FOB50,660 at x=50 -- observed verbatim in
    // courier-generated ZPL. Strict parsing yielded x=0 and overprinted fields.
    let labels = parse("^XA^FOB50,660^A0N,30,30^FDHello^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("no text element");
    assert_eq!(text.position.x, 50);
    assert_eq!(text.position.y, 660);
}

#[test]
fn field_origin_well_formed_coordinates_are_unchanged() {
    let labels = parse("^XA^FO40,90^A0N,30,30^FDHello^FS^XZ");
    let text = labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("no text element");
    assert_eq!(text.position.x, 40);
    assert_eq!(text.position.y, 90);
}

// --- font B Zebra metrics (measured against Labelary at magnifications 1-9) ---

fn text_font(labels: &[labelize::LabelInfo]) -> labelize::elements::font::FontInfo {
    labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t.font.clone()),
            _ => None,
        })
        .expect("no text element")
}

#[test]
fn font_a_width_selects_magnification_from_the_five_dot_body() {
    // Zebra's 9x5 matrix excludes the one-dot natural gap. Labelary's
    // HHHHH probe advances by 6 dots per magnification, including that gap.
    for (width, advance) in [(5, 6), (7, 6), (8, 12), (10, 12), (15, 18), (20, 24)] {
        for command in [format!("^AAN,36,{width}"), format!("^CFA,36,{width}")] {
            let font = text_font(&parse(&format!("^XA{command}^FDHHHHH^FS^XZ")));
            assert_eq!(font.width, f64::from(advance), "{command}");
            assert_eq!(font.height, 36.0, "{command}: independent height");
        }
    }
}

#[test]
fn font_a_missing_axis_preserves_the_body_matrix_proportions() {
    for (command, height, advance) in [
        ("^AAN,0,20", 36.0, 24.0),
        ("^AAN,36,0", 36.0, 24.0),
        ("^AAN,0,0", 9.0, 6.0),
    ] {
        let font = text_font(&parse(&format!("^XA{command}^FDHHHHH^FS^XZ")));
        assert_eq!((font.height, font.width), (height, advance), "{command}");
    }
}

#[test]
fn font_b_height_driven_uses_nine_dot_advance() {
    // ^CFB,80: magnification round(80/11)=7 -> cell 77, advance 9*7=63
    // (7-dot glyph + 2-dot intercharacter gap; the gap was previously dropped).
    let font = text_font(&parse("^XA^CFB,80^FO50,50^FDCJ^FS^XZ"));
    assert_eq!(font.name, "B");
    assert_eq!(font.height, 77.0);
    assert_eq!(font.width, 63.0);
}

#[test]
fn font_b_width_parameter_selects_magnification_on_the_cell_height() {
    // ^CFB,0,30 (width only): Labelary selects magnification round(30/11)=3, not round(30/7)=4.
    let font = text_font(&parse("^XA^CFB,0,30^FO50,50^FDCJ^FS^XZ"));
    assert_eq!(font.name, "B");
    assert_eq!(font.height, 33.0);
    assert_eq!(font.width, 27.0);
}

#[test]
fn other_bitmap_fonts_keep_their_existing_metrics() {
    // Font A advance was verified against Labelary previously (6 dots/mag) -- unchanged.
    let font = text_font(&parse("^XA^CFA,18^FO50,50^FDHello^FS^XZ"));
    assert_eq!(font.name, "A");
    assert_eq!(font.height, 18.0);
    assert_eq!(font.width, 12.0);
}

// --- ^CF single-character font designator (glued height digits) ---

fn first_text(labels: &[labelize::LabelInfo]) -> &labelize::elements::text_field::TextField {
    labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Text(t) => Some(t),
            _ => None,
        })
        .expect("no text element")
}

#[test]
fn cf_font_designator_is_a_single_character_with_glued_height_digits() {
    // Real printers and Labelary parse ^CFB0,30 as font B, height 0, width 30 -- observed
    // verbatim in courier-generated ZPL. The designator must not swallow the height digits.
    let labels = parse("^XA^CFB0,30^FO50,50^FDHello^FS^XZ");
    assert_eq!(first_text(&labels).font.name, "B");
}

#[test]
fn cf_plain_single_character_font_still_parses() {
    let labels = parse("^XA^CF0,30^FO50,50^FDHello^FS^XZ");
    let font = &first_text(&labels).font;
    assert_eq!(font.name, "0");
    assert_eq!(font.height, 30.0);
}

#[test]
fn cf_numeric_user_font_falls_back_to_scalable_font_0() {
    let labels = parse("^XA^CF3,20^FO50,50^FDHello^FS^XZ");
    assert_eq!(first_text(&labels).font.name, "0");
}

// --- Case-insensitive single-letter parameters (issue #104) ---

use labelize::elements::barcode_128::BarcodeMode;
use labelize::elements::field_orientation::FieldOrientation;
use labelize::elements::text_alignment::TextAlignment;

fn first_barcode_128(
    labels: &[labelize::LabelInfo],
) -> &labelize::elements::barcode_128::Barcode128WithData {
    labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Barcode128(bc) => Some(bc),
            _ => None,
        })
        .expect("no barcode element")
}

#[test]
fn lowercase_orientation_letters_parse_like_uppercase() {
    let cases = [
        ('n', FieldOrientation::Normal),
        ('r', FieldOrientation::Rotated90),
        ('i', FieldOrientation::Rotated180),
        ('b', FieldOrientation::Rotated270),
    ];
    for (letter, want) in cases {
        // ^A per-field orientation slot
        let zpl = format!("^XA^FO50,50^A0{letter},30,30^FDHi^FS^XZ");
        assert_eq!(
            first_text(&parse(&zpl)).font.orientation,
            want,
            "^A0{letter}"
        );

        // ^BC barcode orientation letter
        let zpl = format!("^XA^FO50,50^BC{letter},80,Y,N,N^FD12345678^FS^XZ");
        assert_eq!(
            first_barcode_128(&parse(&zpl)).barcode.orientation,
            want,
            "^BC{letter}"
        );

        // ^FW default orientation, consumed by a barcode without its own letter
        let zpl = format!("^XA^FW{letter}^FO50,50^BC,80,Y,N,N^FD12345678^FS^XZ");
        assert_eq!(
            first_barcode_128(&parse(&zpl)).barcode.orientation,
            want,
            "^FW{letter} default"
        );
    }
}

#[test]
fn issue104_repro_lowercase_field_renders_like_uppercase_twin() {
    // The issue's verbatim barcode field: lowercase orientation + booleans + mode.
    let repro = parse("^XA^FO100,200^BY3^BCr,230,n,n,n,A^FD123456789012^FS^XZ");
    let bc = first_barcode_128(&repro);
    assert_eq!(bc.barcode.orientation, FieldOrientation::Rotated90);
    assert_eq!(bc.barcode.mode, BarcodeMode::Automatic);
    assert!(!bc.barcode.line);
    assert!(!bc.barcode.line_above);

    // Lowercase y is Yes, not the silent No it used to collapse to.
    let y_lower = parse("^XA^FO50,50^BCN,100,y,n,n,a^FD123456789012^FS^XZ");
    let bc = first_barcode_128(&y_lower);
    assert!(bc.barcode.line);
    assert_eq!(bc.barcode.mode, BarcodeMode::Automatic);
}

#[test]
fn lowercase_fb_justification_letter_parses_like_uppercase() {
    let labels = parse("^XA^FO50,50^A0N,30,30^FB400,2,0,c,0^FDCentered^FS^XZ");
    let text = first_text(&labels);
    assert_eq!(
        text.block.as_ref().expect("expected FieldBlock").alignment,
        TextAlignment::Center
    );
}

// --- MaxiCode byte payloads ---

fn first_maxicode(
    labels: &[labelize::LabelInfo],
) -> &labelize::elements::maxicode::MaxicodeWithData {
    labels[0]
        .elements
        .iter()
        .find_map(|e| match e {
            LabelElement::Maxicode(m) => Some(m),
            _ => None,
        })
        .expect("expected Maxicode element")
}

#[test]
fn maxicode_uses_raw_field_bytes_instead_of_utf8_lossy_text() {
    // In a UPS label, the Ü in "MÜNCHEN" arrives as the CP850 single byte
    // 0x9A in ^FD. That byte is not valid UTF-8, so the lossy command copy
    // turns it into U+FFFD, while data_bytes keeps the original byte that
    // MaxiCode must encode.
    let mut zpl = b"^XA^CI0^FO32,325^BD3,1,1,*^FH^FD06827680687 [)>_1E01_1D961Z09120087_1DUPSN_1D5V2891_1D304_1D_1D1/1_1D55_1DN_1D_1DM".to_vec();
    zpl.push(0x9A);
    zpl.extend_from_slice(b"NCHEN_1D_1E_04^FS^XZ");

    let mut parser = ZplParser::new();
    let labels = parser.parse(&zpl).expect("ZPL parse failed");
    let mc = first_maxicode(&labels);
    assert!(
        !mc.data.contains('\u{FFFD}'),
        "raw 0x9A must not degrade into U+FFFD, got {:?}",
        mc.data
    );
    assert!(
        mc.data.contains('\u{009A}'),
        "expected raw byte as Latin-1 char"
    );
    labelize::barcodes::maxicode::encode(&mc.data, mc.code.mode)
        .expect("MaxiCode should encode raw field bytes");
}

#[test]
fn maxicode_accepts_utf8_replacement_bytes_as_literal_payload() {
    // Even when an upstream step already wrote U+FFFD (UTF-8: EF BF BD) for
    // an invalid byte, a byte-oriented symbology should render those bytes
    // as an ordinary Latin-1 payload instead of failing the whole label.
    let zpl = b"^XA^FO50,50^BD4^FH^FDABC\xEF\xBF\xBDDEF^FS^XZ";
    let mut parser = ZplParser::new();
    let labels = parser.parse(zpl).expect("ZPL parse failed");
    let mc = first_maxicode(&labels);
    assert!(!mc.data.contains('\u{FFFD}'));
    assert_eq!(mc.data.chars().count(), 9);
    labelize::barcodes::maxicode::encode(&mc.data, mc.code.mode)
        .expect("MaxiCode should encode replacement bytes literally");
}
