//! Regenerate the GitHub reports and offline viewers with
//! cargo test --locked --test e2e_diff_report -- --nocapture
mod common;
mod diff_report;
mod golden;
#[path = "common/labelary_i18n.rs"]
mod labelary_i18n;
#[path = "common/language_goldens.rs"]
mod language_goldens;
#[path = "common/reverse_golden.rs"]
mod reverse_golden;

use diff_report::Report;
use golden::Limit::{Fixed, ReportOnly};
use labelize::ReverseLanguage;
use std::collections::BTreeSet;

// The same rows generate the named tests in e2e_golden.
macro_rules! cases {
    ($suite:ident; $($lang:ident { $($test:tt: $name:literal => $limit:tt,)* })*) => {
        fn $suite() -> Vec<golden::Case> {
            vec![$($(golden::Case::new(stringify!($suite), labelize::Language::$lang, $name, $limit),)*)*]
        }
    };
}

include!("golden/labels.rs");
include!("golden/unit.rs");

fn forward(mut report: Report, cases: Vec<golden::Case>) {
    // A new source must not disappear from the report because it has no test.
    // Also catch misspelled paths, duplicate entries and orphaned references.
    let dir = common::render_helpers::testdata_dir().join(report.suite);
    let mut files = BTreeSet::new();
    for case in &cases {
        let input = case.input();
        assert_eq!(case.suite, report.suite);
        assert!(
            files.insert(input.clone()),
            "duplicate case: {}",
            input.display()
        );
        assert!(
            files.insert(input.with_extension("png")),
            "shared reference: {}",
            input.display()
        );
    }
    for entry in std::fs::read_dir(&dir).expect("read fixture directory") {
        let path = entry.unwrap().path();
        if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("zpl" | "epl" | "tspl" | "cpcl" | "dpl" | "png")
        ) {
            assert!(
                files.contains(&path),
                "unregistered {}: add a row in tests/golden/{}.rs",
                path.display(),
                report.suite
            );
        }
    }
    for case in cases {
        let (image, _) = case.compare();
        report.record(
            case.name,
            case.language.name(),
            image,
            case.limit,
            case.exact(),
            None,
        );
    }
    report.write();
}

#[test]
fn diff_report_labels() {
    forward(Report::new("labels", "Carrier labels"), labels());
}

#[test]
fn diff_report_unit() {
    let report = Report::new("unit", "Unit fixtures");
    let dir = common::render_helpers::unit_dir();
    for &(ext, name, _) in language_goldens::FIXED_REFERENCES {
        language_goldens::require_fixture(&dir, ext, name);
    }
    forward(report, unit());
}

#[test]
fn diff_report_reverse() {
    let mut report = Report::new("reverse", "Reverse encoding");
    for language in [ReverseLanguage::Zpl, ReverseLanguage::Tspl] {
        for case in reverse_golden::CASES {
            let image = reverse_golden::compare(case, language);
            report.record(
                case.name,
                language.file_extension(),
                image,
                Some(0.0),
                true,
                None,
            );
        }
    }
    report.write();
}

#[test]
fn diff_report_labelary_i18n() {
    let mut report = Report::new("labelary_i18n", "Labelary international text");
    for (name, case) in labelary_i18n::CASES["fixtures"].as_object().unwrap() {
        let (metrics, image) = labelary_i18n::compare(name);
        let font = case["font"].as_str().unwrap();
        report.record(
            name,
            "zpl",
            image,
            Some(metrics.max_diff),
            false,
            Some((font, metrics)),
        );
    }
    report.write();
}
