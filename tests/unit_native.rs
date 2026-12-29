//! Control points are device coordinates from the printer manuals, independent
//! of the parser round trips in the Studio integration suite.
use labelize::elements::field_orientation::FieldOrientation::{self, *};
use labelize::native::{Barcode::*, InkBox, Target};
use labelize::Language::*;

fn ink(orientation: FieldOrientation) -> InkBox {
    InkBox {
        x: 97,
        y: 80,
        width: 285,
        height: 80,
        orientation,
    }
}

#[test]
fn linear_pitch_and_quiet_space_are_charged_once() {
    let cpcl = Target::new(Cpcl, 8, 480).unwrap();
    let normal = cpcl.place(Ean13, ink(Normal), 3).unwrap();
    assert_eq!(
        (normal.x, normal.y, normal.module, normal.bar_height),
        (64, 80, 2, 68)
    );
    let vertical = cpcl.place(Ean13, ink(Rotated270), 3).unwrap();
    assert_eq!((vertical.x, vertical.y, vertical.angle), (97, 398, 270));
    let narrow = cpcl.place(Code128, ink(Normal), 1).unwrap();
    assert_eq!(narrow.module, 0);
    assert!(cpcl
        .place(
            Ean13,
            InkBox {
                x: 32,
                ..ink(Normal)
            },
            3
        )
        .is_err());
    assert!(cpcl.place(Ean13, ink(Rotated90), 3).is_err());
}

#[test]
fn bottom_left_follows_the_rotated_field() {
    let dpl = Target::new(Dpl, 8, 800).unwrap();
    for (orientation, x, y) in [
        (Normal, 121, 800),
        (Rotated90, 121, 900),
        (Rotated180, 478, 900),
        (Rotated270, 221, 544),
    ] {
        let field = dpl.place(Ean13, ink(orientation), 3).unwrap();
        assert_eq!((field.x, field.y), (x, y));
        assert_eq!(field.bar_height, 85);
    }
    let printer = Target::new(Dpl, 12, 800).unwrap();
    assert!(printer
        .module(DataMatrix { rectangular: false }, 4, false)
        .is_err());
    assert_eq!(
        printer
            .module(DataMatrix { rectangular: false }, 4, true)
            .unwrap(),
        3
    );
}

#[test]
fn retail_guards_fit_inside_the_selected_ink_box() {
    for (lang, guard) in [(Zpl, 13), (Epl, 12), (Tspl, 12)] {
        let target = Target::new(lang, 8, 320).unwrap();
        for kind in [Ean8, Ean13, Upca] {
            let b = target.place(kind, ink(Rotated90), 3).unwrap();
            assert_eq!((b.x, b.y, b.bar_height), (97 + guard, 80, 80 - guard));
            assert!(target
                .place(
                    kind,
                    InkBox {
                        height: guard,
                        ..ink(Normal)
                    },
                    3
                )
                .is_err());
        }
    }
}

#[test]
fn explicit_modules_and_invalid_sizes_never_silently_change() {
    assert!(Target::new(Tspl, 0, 100).is_err());
    let printer = Target::new(Tspl, 12, 360).unwrap();
    assert_eq!(printer.module(Code39, 100, true).unwrap(), 10);
    assert!(printer.module(Code39, 100, false).is_err());
    assert!(printer
        .place(
            Code128,
            InkBox {
                width: u32::MAX,
                ..ink(Normal)
            },
            3
        )
        .is_err());
    assert_eq!(
        printer
            .place(
                Pdf417 {
                    security: 2,
                    columns: 3
                },
                ink(Rotated90),
                3
            )
            .unwrap()
            .angle,
        270
    );
}

#[test]
fn pdf417_uses_real_compaction_and_never_widens_a_fixed_template() {
    use labelize::barcodes::pdf417_encoding::text_layout;
    use labelize::PrintTemplate;
    let mixed = "aA".repeat(70);
    let straight = "A".repeat(140);
    assert!(text_layout(&mixed, 1, 2).is_err());
    let fits = text_layout(&straight, 1, 2).unwrap();
    assert_eq!(fits.correction_words, 8);
    assert_eq!(fits.columns, 1);
    assert_eq!(
        usize::from(fits.rows),
        fits.data_words + 1 + fits.correction_words
    );
    let automatic = text_layout(&mixed, 0, 2).unwrap();
    assert!(automatic.columns > 1 && automatic.rows <= 90);
    let tpl = PrintTemplate::load(
        Zpl,
        b"^XA\n^FXLabelize field pdf417^FS\n^FO68,24^BY4,3,1^B7N,12,2,1,,N^FH^FD{{value}}^FS\n^XZ",
    )
    .unwrap();
    let errors = tpl.fill(&[("value".into(), mixed)].into()).unwrap_err();
    assert!(errors.to_string().contains("PDF417"));
    assert!(tpl.fill(&[("value".into(), straight)].into()).is_ok());
    assert!(text_layout(&"9".repeat(2711), 0, 2).is_err());
}
