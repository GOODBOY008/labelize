/// Scans the diff report and identifies labels exceeding their tolerance thresholds.
use std::path::Path;

use super::error::ScanError;
use super::models::{DiffReport, DiffReportEntry, DiffStatus};

/// Parse a forward Markdown report or a legacy box-drawing table.
pub fn parse_diff_report(report_text: &str) -> Result<DiffReport, ScanError> {
    parse_entries(report_text).map(summarize)
}

fn parse_entries(report_text: &str) -> Result<Vec<DiffReportEntry>, ScanError> {
    let mut entries = Vec::new();
    for line in report_text.lines().map(str::trim) {
        if line.starts_with('|') {
            let fields: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
            if matches!(fields.as_slice(), [_, "PASS" | "FAIL" | "REPORT ONLY", ..]) {
                entries.push(
                    parse_markdown_row(&fields).ok_or_else(|| ScanError::ParseError {
                        reason: format!("invalid fixture row: {line}"),
                    })?,
                );
            }
        } else if line.starts_with('║') && !line.contains("Name") && !line.contains("Summary") {
            let parts: Vec<_> = line.trim_matches('║').split('│').map(str::trim).collect();
            if parts.len() < 6 || parts[0].is_empty() {
                continue;
            }
            entries.push(DiffReportEntry {
                label_name: parts[0].to_owned(),
                extension: parts[1].to_owned(),
                diff_percent: parts[2]
                    .trim_end_matches('%')
                    .trim()
                    .parse()
                    .unwrap_or(-1.0),
                actual_dims: parse_dims(parts[3]).unwrap_or_default(),
                expected_dims: parse_dims(parts[4]).unwrap_or_default(),
                status: DiffStatus::from_report_str(parts[5]),
                tolerance: None,
            });
        }
    }

    if entries.is_empty() {
        return Err(ScanError::ParseError {
            reason: "no entries found in diff report".to_string(),
        });
    }
    Ok(entries)
}

// Fixture and reference are Markdown links. The result is a test verdict,
// while the scanner's severity category describes the measured difference.
fn parse_markdown_row(fields: &[&str]) -> Option<DiffReportEntry> {
    let [fixture, result, diff, limit, rendered, reference, _images] = fields else {
        return None;
    };
    fn link_text(cell: &str) -> Option<&str> {
        Some(cell.strip_prefix('[')?.split_once("](")?.0)
    }
    fn percentage(cell: &str) -> Option<f64> {
        cell.strip_suffix('%')?
            .parse()
            .ok()
            .filter(|p| (0.0..=100.0).contains(p))
    }
    let (name, ext) = link_text(fixture)?.rsplit_once('.')?;
    let diff_percent = percentage(diff)?;
    let tolerance = match (*result, *limit) {
        ("REPORT ONLY", "—") => None,
        ("PASS" | "FAIL", limit) => Some(percentage(limit)?),
        _ => return None,
    };
    Some(DiffReportEntry {
        label_name: name.to_owned(),
        extension: ext.to_owned(),
        diff_percent,
        actual_dims: parse_dims(rendered)?,
        expected_dims: parse_dims(link_text(reference)?)?,
        status: DiffStatus::from_percent(diff_percent),
        tolerance,
    })
}

fn summarize(entries: Vec<DiffReportEntry>) -> DiffReport {
    let mut report = DiffReport {
        total_labels: entries.len(),
        entries,
        perfect_count: 0,
        good_count: 0,
        minor_count: 0,
        moderate_count: 0,
        high_count: 0,
        skip_count: 0,
        error_count: 0,
    };
    for entry in &report.entries {
        match entry.status {
            DiffStatus::Perfect => report.perfect_count += 1,
            DiffStatus::Good => report.good_count += 1,
            DiffStatus::Minor => report.minor_count += 1,
            DiffStatus::Moderate => report.moderate_count += 1,
            DiffStatus::High => report.high_count += 1,
            DiffStatus::Skip => report.skip_count += 1,
            DiffStatus::Error => report.error_count += 1,
        }
    }
    report
}

fn parse_dims(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// Load both forward suites. Never mix new and old reports during a migration.
pub fn load_diff_report(testdata_dir: &Path) -> Result<DiffReport, ScanError> {
    let dir = testdata_dir.join("diffs");
    let markdown = ["labels/README.md", "unit/README.md"];
    let text = ["diff_report_labels.txt", "diff_report_unit.txt"];
    let files: &[&str] = if markdown.iter().any(|file| dir.join(file).exists()) {
        &markdown
    } else if text.iter().any(|file| dir.join(file).exists()) {
        &text
    } else {
        &["diff_report.txt"]
    };

    let mut entries = Vec::new();
    for file in files {
        let path = dir.join(file);
        let content = std::fs::read_to_string(&path).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => ScanError::ReportNotFound {
                path: path.display().to_string(),
            },
            _ => ScanError::ParseError {
                reason: format!("failed to read {}: {err}", path.display()),
            },
        })?;
        entries.extend(parse_entries(&content)?);
    }
    Ok(summarize(entries))
}

/// Fill missing legacy tolerances. Generated limits are authoritative.
pub fn enrich_with_tolerances(report: &mut DiffReport, thresholds_text: &str) {
    // Parse the markdown table in DIFF_THRESHOLDS.md
    // | Label | Ext | Diff % | Tolerance | Primary diff source |
    for line in thresholds_text.lines() {
        let line = line.trim();
        if !line.starts_with('|') || line.contains("Label") || line.contains("---") {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 5 {
            continue;
        }
        let name = parts[1].trim();
        let tolerance = parts[4].trim().parse::<f64>().ok();

        if let Some(tol) = tolerance {
            for entry in &mut report.entries {
                if entry.label_name == name
                    && entry.extension == parts[2]
                    && entry.tolerance.is_none()
                {
                    entry.tolerance = Some(tol);
                }
            }
        }
    }
}

/// Find labels that exceed their tolerance threshold.
pub fn find_high_diff_labels(report: &DiffReport) -> Vec<&DiffReportEntry> {
    report
        .entries
        .iter()
        .filter(|e| {
            if let Some(tol) = e.tolerance {
                e.diff_percent > tol
            } else {
                // No tolerance set — use category: anything MODERATE or HIGH
                matches!(e.status, DiffStatus::Moderate | DiffStatus::High)
            }
        })
        .collect()
}

/// Find labels above a specific diff percentage threshold.
pub fn find_labels_above_threshold(report: &DiffReport, threshold: f64) -> Vec<&DiffReportEntry> {
    report
        .entries
        .iter()
        .filter(|e| e.diff_percent > threshold)
        .collect()
}

/// Look up a single label by name.
pub fn scan_label<'a>(
    report: &'a DiffReport,
    name: &str,
) -> Result<&'a DiffReportEntry, ScanError> {
    report
        .entries
        .iter()
        .find(|e| e.label_name == name)
        .ok_or_else(|| {
            let available: Vec<String> = report
                .entries
                .iter()
                .map(|e| e.label_name.clone())
                .collect();
            let suggestion = suggest_closest_label(name, &available);
            ScanError::LabelNotFound {
                name: name.to_string(),
                available,
                suggestion,
            }
        })
}

/// Suggest the closest matching label name using edit distance.
fn suggest_closest_label(name: &str, available: &[String]) -> String {
    available
        .iter()
        .min_by_key(|s| edit_distance(name, s))
        .cloned()
        .unwrap_or_default()
}

/// Simple Levenshtein edit distance.
fn edit_distance(a: &str, b: &str) -> usize {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];

    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    dp[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_dims() {
        assert_eq!(parse_dims("813x1626"), Some((813, 1626)));
        assert_eq!(parse_dims("N/A"), None);
        assert_eq!(parse_dims(""), None);
    }

    #[test]
    fn test_classify_status() {
        assert_eq!(DiffStatus::from_percent(0.0), DiffStatus::Perfect);
        assert_eq!(DiffStatus::from_percent(0.5), DiffStatus::Good);
        assert_eq!(DiffStatus::from_percent(1.0), DiffStatus::Minor);
        assert_eq!(DiffStatus::from_percent(3.0), DiffStatus::Minor);
        assert_eq!(DiffStatus::from_percent(5.0), DiffStatus::Moderate);
        assert_eq!(DiffStatus::from_percent(14.9), DiffStatus::Moderate);
        assert_eq!(DiffStatus::from_percent(15.0), DiffStatus::High);
        assert_eq!(DiffStatus::from_percent(-1.0), DiffStatus::Skip);
    }

    #[test]
    fn test_edit_distance() {
        assert_eq!(edit_distance("amazon", "amazon"), 0);
        assert_eq!(edit_distance("amazon", "amazn"), 1);
        assert_eq!(edit_distance("fedex", "fedx"), 1);
        assert_eq!(edit_distance("ups", "usps"), 1);
    }

    #[test]
    fn test_suggest_closest() {
        let available = vec!["amazon".to_string(), "fedex".to_string(), "ups".to_string()];
        assert_eq!(suggest_closest_label("amazn", &available), "amazon");
        assert_eq!(suggest_closest_label("fedx", &available), "fedex");
    }

    #[test]
    fn markdown_limits_and_severity_are_independent() {
        let sample = "
| Fixture | Result | Diff | Limit | Rendered | Reference | Images |
| --- | --- | --- | --- | --- | --- | --- |
| [one.cpcl](one.cpcl) | PASS | 15.123456% | 17.50% | 812x1624 | [812x1624](one.png) | [Pair](one.png) |
| [two.zpl](two.zpl) | FAIL | 0.0001% | 0.00% | 813x1626 | [812x1624](two.png) | [Pair](two.png) |
| [three.zpl](three.zpl) | REPORT ONLY | 0.00% | — | 813x1626 | [813x1626](three.png) | [Pair](three.png) |";
        let mut report = parse_diff_report(sample).unwrap();
        enrich_with_tolerances(&mut report, "| one | cpcl | 15.12 | 10.0 | legacy |");
        let one = &report.entries[0];
        assert_eq!(one.extension, "cpcl");
        assert_eq!(one.diff_percent, 15.123456);
        assert_eq!(one.tolerance, Some(17.5));
        assert_eq!(one.status, DiffStatus::High);
        let failed = find_high_diff_labels(&report);
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].label_name, "two");
        assert_eq!(failed[0].actual_dims, (813, 1626));
        assert_eq!(failed[0].expected_dims, (812, 1624));
        assert_eq!(report.entries[2].tolerance, None);
        assert!(parse_diff_report(&sample.replace("17.50%", "bogus")).is_err());
    }

    #[test]
    fn test_parse_report_sample() {
        let sample = r#"
╔══════════════════════════════════════════════════════════════════════════════╗
║                    ZPL/EPL Rendering Diff Report                            ║
╠══════════════════════════════════════════════════════════════════════════════╣
║ Name                           │ Ext  │    Diff% │   Actual(WxH) │ Expected(WxH) │ Status       ║
╠══════════════════════════════════════════════════════════════════════════════╣
║ bstc                           │ zpl  │    0.00% │      813x1626 │      813x1626 │ PERFECT      ║
║ amazon                         │ zpl  │    2.26% │      813x1626 │      813x1626 │ MINOR(<5%)   ║
║ ups                            │ zpl  │    6.91% │      813x1626 │      813x1626 │ MODERATE(<15%) ║
╠══════════════════════════════════════════════════════════════════════════════╣
║ Summary: 3 total │ 1 perfect │ 0 good │ 1 minor │ 1 moderate │ 0 high │ 0 skip │ 0 err
╚══════════════════════════════════════════════════════════════════════════════╝
"#;
        let report = parse_diff_report(sample).unwrap();
        assert_eq!(report.entries.len(), 3);
        assert_eq!(report.perfect_count, 1);
        assert_eq!(report.minor_count, 1);
        assert_eq!(report.moderate_count, 1);

        assert_eq!(report.entries[0].label_name, "bstc");
        assert_eq!(report.entries[0].diff_percent, 0.0);
        assert_eq!(report.entries[0].status, DiffStatus::Perfect);

        assert_eq!(report.entries[1].label_name, "amazon");
        assert!((report.entries[1].diff_percent - 2.26).abs() < 0.01);

        assert_eq!(report.entries[2].label_name, "ups");
        assert_eq!(report.entries[2].status, DiffStatus::Moderate);
    }

    #[test]
    fn test_scan_label_not_found() {
        let sample = r#"
╔══════════════════════════════════════════════════════════════════════════════╗
║                    ZPL/EPL Rendering Diff Report                            ║
╠══════════════════════════════════════════════════════════════════════════════╣
║ Name                           │ Ext  │    Diff% │   Actual(WxH) │ Expected(WxH) │ Status       ║
╠══════════════════════════════════════════════════════════════════════════════╣
║ bstc                           │ zpl  │    0.00% │      813x1626 │      813x1626 │ PERFECT      ║
╠══════════════════════════════════════════════════════════════════════════════╣
║ Summary: 1 total │ 1 perfect │ 0 good │ 0 minor │ 0 moderate │ 0 high │ 0 skip │ 0 err
╚══════════════════════════════════════════════════════════════════════════════╝
"#;
        let report = parse_diff_report(sample).unwrap();
        let result = scan_label(&report, "nonexistent");
        assert!(result.is_err());
        match result.unwrap_err() {
            ScanError::LabelNotFound { suggestion, .. } => {
                assert_eq!(suggestion, "bstc");
            }
            _ => panic!("expected LabelNotFound"),
        }
    }
}
