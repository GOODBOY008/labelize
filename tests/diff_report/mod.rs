//! Write each PNG pair immediately so a report only holds small metric rows.
use crate::common::{image_compare::CompareResult, render_helpers::testdata_dir};
use crate::labelary_i18n::Metrics;
use image::{imageops::replace, Rgba, RgbaImage};
use serde_json::json;
use std::{
    collections::BTreeSet,
    fmt::Write,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

// Encoding a full label can be slow in debug builds. Keep the previous
// preview readable while encoding and leave identical tracked files alone.
fn save_png(path: &Path, image: &RgbaImage) {
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("encode comparison PNG");
    if fs::read(path).as_ref().ok() != Some(png.get_ref()) {
        fs::write(path, png.into_inner()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}

pub struct Report {
    pub suite: &'static str,
    title: &'static str,
    markdown_path: PathBuf,
    viewer_path: PathBuf,
    rows: Vec<Row>,
    artifacts: BTreeSet<PathBuf>,
}

struct Row {
    name: &'static str,
    ext: &'static str,
    actual: (u32, u32),
    expected: (u32, u32),
    diff: f64,
    limit: Option<f64>,
    exact: bool,
    text: Option<(&'static str, Metrics)>,
}

// Keep the usual display precision unless rounding would move a measurement
// onto or across its limit. A limit must round-trip through the Markdown
// scanner, so compare it to itself when formatting it.
fn percent(value: f64, digits: usize, boundary: f64) -> String {
    let rounded = format!("{value:.digits$}");
    if rounded.parse::<f64>().unwrap().total_cmp(&boundary) == value.total_cmp(&boundary) {
        format!("{rounded}%")
    } else {
        format!("{value}%")
    }
}

impl Row {
    fn status(&self) -> &'static str {
        let Some(limit) = self.limit else {
            return "REPORT ONLY";
        };
        if self.diff > limit || self.text.as_ref().is_some_and(|(_, m)| !m.passes()) {
            "FAIL"
        } else {
            "PASS"
        }
    }

    fn markdown(&self, suite: &str) -> String {
        let (name, ext) = (self.name, self.ext);
        let limit = self
            .limit
            .map_or_else(|| "—".to_owned(), |max| percent(max, 2, max));
        let diff = percent(self.diff, 6, self.limit.unwrap_or(0.0));
        let (w, h) = self.actual;
        let (rw, rh) = self.expected;
        let mut row = format!(
            "| [{name}.{ext}](../../{suite}/{name}.{ext}) | {} | {diff} | {limit} | \
             {w}x{h} | [{rw}x{rh}](../../{suite}/{name}.png) |",
            self.status(),
        );
        if let Some((font, m)) = &self.text {
            let ink = percent(m.ink_iou, 4, m.min_ink_iou);
            let min = percent(m.min_ink_iou, 2, m.min_ink_iou);
            write!(row, " {font} | {ink} | {min} |").unwrap();
        }
        write!(
            row,
            " [Pair]({ext}/{name}.png) · [Mask]({ext}/{name}_diff.png) |"
        )
        .unwrap();
        row
    }

    fn viewer_data(&self, suite: &str) -> serde_json::Value {
        let (name, ext) = (self.name, self.ext);
        let input = format!("../../testdata/{suite}/{name}");
        let pair = format!("../../testdata/diffs/{suite}/{ext}/{name}");
        let text = self.text.as_ref();
        json!({
            "name":name, "language":ext.to_ascii_uppercase(), "status":self.status(),
            "diff":self.diff, "limit":self.limit, "exact":self.exact,
            "width":self.actual.0, "height":self.actual.1,
            "expectedWidth":self.expected.0, "expectedHeight":self.expected.1,
            "source":format!("{input}.{ext}"), "reference":format!("{input}.png"),
            "comparison":format!("{pair}.png"), "mask":format!("{pair}_diff.png"),
            "font":text.map(|(font,_)|font), "ink":text.map(|(_,m)|m.ink_iou),
            "minInk":text.map(|(_,m)|m.min_ink_iou)
        })
    }
}

impl Report {
    pub fn new(suite: &'static str, title: &'static str) -> Self {
        // The PNGs are updated one at a time. Invalidate both summaries
        // before the first write so a failed render cannot leave a stale PASS.
        let dir = testdata_dir().join("diffs").join(suite);
        let viewers = Path::new("output/diffs");
        fs::create_dir_all(&dir).expect("create report directory");
        fs::create_dir_all(viewers).expect("create viewer directory");
        let markdown_path = dir.join("README.md");
        let viewer_path = viewers.join(format!("{suite}.html"));
        let notice = format!("Incomplete report for {title}. Rerun cargo test --test e2e_diff_report diff_report_{suite}.");
        fs::write(&markdown_path, &notice).expect("mark Markdown report incomplete");
        fs::write(&viewer_path, &notice).expect("mark viewer incomplete");
        Self {
            suite,
            title,
            markdown_path,
            viewer_path,
            rows: Vec::new(),
            artifacts: BTreeSet::new(),
        }
    }

    pub fn record(
        &mut self,
        name: &'static str,
        ext: &'static str,
        image: CompareResult,
        limit: Option<f64>,
        exact: bool,
        text: Option<(&'static str, Metrics)>,
    ) {
        let dir = testdata_dir().join("diffs").join(self.suite).join(ext);
        fs::create_dir_all(&dir).expect("create comparison directory");
        let (rw, rh) = image.expected_dims;
        let (w, h) = image.actual_dims;
        let mut pair = RgbaImage::from_pixel(rw + 4 + w, rh.max(h), Rgba([255; 4]));
        replace(&mut pair, &image.expected_image, 0, 0);
        let rule = RgbaImage::from_pixel(4, pair.height(), Rgba([0, 100, 200, 255]));
        replace(&mut pair, &rule, rw.into(), 0);
        replace(&mut pair, &image.actual_image, (rw + 4).into(), 0);
        for (file, pixels) in [
            (format!("{name}.png"), &pair),
            (format!("{name}_diff.png"), &image.diff_image),
        ] {
            let path = dir.join(file);
            assert!(
                self.artifacts.insert(path.clone()),
                "duplicate report path: {}",
                path.display()
            );
            save_png(&path, pixels);
        }
        self.rows.push(Row {
            name,
            ext,
            actual: image.actual_dims,
            expected: image.expected_dims,
            diff: image.diff_percent,
            limit,
            exact,
            text,
        });
    }

    pub fn write(mut self) {
        assert!(!self.rows.is_empty(), "empty report: {}", self.suite);
        let rows = &mut self.rows;
        rows.sort_by_key(|r| {
            (
                ["zpl", "epl", "tspl", "cpcl", "dpl"]
                    .iter()
                    .position(|e| *e == r.ext),
                r.name,
            )
        });
        let failed: Vec<_> = rows
            .iter()
            .filter(|r| r.status() == "FAIL")
            .map(|r| r.name)
            .collect();
        let only = rows.iter().filter(|r| r.limit.is_none()).count();
        let summary = format!(
            "{} fixtures · {} passed · {} failed · {} report only",
            rows.len(),
            rows.len() - failed.len() - only,
            failed.len(),
            only
        );
        fs::write(&self.markdown_path, self.markdown(&summary)).expect("write Markdown report");
        fs::write(&self.viewer_path, self.viewer()).expect("write offline viewer");
        println!(
            "{} · {summary}\n{} · {}",
            self.title,
            self.markdown_path.display(),
            self.viewer_path.display()
        );
        assert!(
            failed.is_empty(),
            "{} failed: {}",
            self.title,
            failed.join(", ")
        );
    }

    fn markdown(&self, summary: &str) -> String {
        let rows = &self.rows;
        let mut md = format!(
            "# {}\n\n[All reports](../README.md) · \
             [Comparison rules](../../../docs/DIFF_THRESHOLDS.md)\n\n**{summary}**\n\n",
            self.title
        );
        let links = rows
            .chunk_by(|a, b| a.ext == b.ext)
            .map(|group| {
                let ext = group[0].ext;
                format!("[{} ({})](#{ext})", ext.to_ascii_uppercase(), group.len())
            })
            .collect::<Vec<_>>();
        md.push_str(&links.join(" · "));
        md.push_str("\n\nSelect a fixture for its source or a reference size for the expected PNG. **Pair** shows the reference on the left and Labelize on the right. **Mask** marks differences in red.\n");
        for group in rows.chunk_by(|a, b| a.ext == b.ext) {
            let lang = group[0].ext.to_ascii_uppercase();
            writeln!(md, "\n## {lang}\n").unwrap();
            let (text, align) = if group[0].text.is_some() {
                (" Font | Ink IoU | Min IoU |", " --- | ---: | ---: |")
            } else {
                ("", "")
            };
            writeln!(
                md,
                "| Fixture | Result | Diff | Limit | Rendered | Reference |{text} Images |"
            )
            .unwrap();
            writeln!(md, "| --- | --- | ---: | ---: | ---: | ---: |{align} --- |").unwrap();
            for row in group {
                writeln!(md, "{}", row.markdown(self.suite)).unwrap();
            }
        }
        md
    }

    fn viewer(&self) -> String {
        // Inline the metrics so the viewer works from file:// without a server.
        let rows: Vec<_> = self
            .rows
            .iter()
            .map(|r| r.viewer_data(self.suite))
            .collect();
        let data = json!({ "title": self.title, "rows": rows });
        include_str!("viewer.html")
            .replace("__REPORT_JSON__", &data.to_string().replace('<', "\\u003c"))
    }
}

#[cfg(test)]
mod checks;
