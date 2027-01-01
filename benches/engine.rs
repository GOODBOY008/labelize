//! In-memory, single-label benchmarks. See docs/TESTING.md for baseline comparisons.
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use labelize::{
    render_label_with_output, render_pdf_with_output, render_png, DrawerOptions, InputOptions,
    LabelInfo, Language, OutputMode, OutputOptions, RenderOptions, Rendered,
};
use std::{fmt, hint::black_box, time::Duration};

const DPMM: i32 = 8;

struct Case {
    name: &'static str,
    language: Language,
    source: &'static [u8],
    dots: (u32, u32),
}

const ORDER: Case = Case {
    name: "order",
    language: Language::Zpl,
    source: include_bytes!("../testdata/templates/printers/first.zpl"),
    dots: (800, 400),
};
const AMAZON: Case = Case {
    name: "amazon",
    language: Language::Zpl,
    source: include_bytes!("../testdata/labels/amazon.zpl"),
    dots: (813, 1626),
};
const CASES: [Case; 8] = [
    ORDER,
    Case {
        language: Language::Epl,
        source: include_bytes!("../testdata/templates/printers/first.epl"),
        ..ORDER
    },
    Case {
        language: Language::Tspl,
        source: include_bytes!("../testdata/templates/printers/first.tspl"),
        ..ORDER
    },
    Case {
        language: Language::Cpcl,
        source: include_bytes!("../testdata/templates/printers/first.cpcl"),
        ..ORDER
    },
    Case {
        language: Language::Dpl,
        source: include_bytes!("../testdata/templates/printers/first.dpl"),
        ..ORDER
    },
    AMAZON,
    Case {
        name: "dhlpaket",
        source: include_bytes!("../testdata/labels/dhlpaket.zpl"),
        ..AMAZON
    },
    Case {
        name: "text_auto_script",
        source: include_bytes!("../testdata/unit/text_auto_script.zpl"),
        ..AMAZON
    },
];
const PDF_CASES: [(&Case, &str); 2] = [(&ORDER, "000123"), (&AMAZON, "Amazon")];
const PDF_MODES: &[(&str, OutputMode)] = &[
    ("pdf_raster", OutputMode::Raster),
    #[cfg(feature = "vector")]
    ("pdf_vector", OutputMode::Vector),
];

impl fmt::Display for Case {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.name, self.language.name())
    }
}

impl Case {
    fn id(&self) -> BenchmarkId {
        BenchmarkId::new(self.name, self.language.name())
    }

    fn drawer(&self) -> DrawerOptions {
        DrawerOptions {
            label_width_mm: f64::from(self.dots.0) / f64::from(DPMM),
            label_height_mm: f64::from(self.dots.1) / f64::from(DPMM),
            dpmm: DPMM,
            ..Default::default()
        }
    }

    fn options(&self) -> RenderOptions {
        let drawer = self.drawer();
        RenderOptions {
            width_mm: Some(drawer.label_width_mm),
            height_mm: Some(drawer.label_height_mm),
            dpmm: DPMM,
            ..Default::default()
        }
    }

    fn parse(&self) -> Vec<LabelInfo> {
        // Match file conversion's EPL origin. The standalone parse_labels uses centered EPL.
        InputOptions::default()
            .parse_labels(self.language, self.source, DPMM, Default::default())
            .unwrap_or_else(|err| panic!("parse/{self}: {err}"))
    }

    fn draw(&self, label: &LabelInfo) -> Vec<u8> {
        render_label_with_output(label, self.drawer(), OutputOptions::default(), false)
            .unwrap_or_else(|err| panic!("png_preparsed/{self}: {err}"))
    }

    fn png(&self) -> Rendered {
        render_png(self.source, self.options()).unwrap_or_else(|err| panic!("png/{self}: {err}"))
    }

    fn pdf(&self, mode: OutputMode) -> Rendered {
        let output = OutputOptions {
            mode,
            ..Default::default()
        };
        render_pdf_with_output(self.source, self.options(), output)
            .unwrap_or_else(|err| panic!("{mode:?} PDF for {self}: {err}"))
    }

    // Run the same operations as the measured loops, keeping decoding and checks out of them.
    fn check_png(&self) -> LabelInfo {
        let mut labels = self.parse();
        assert_eq!(labels.len(), 1, "{self}");
        let label = labels.pop().unwrap();
        let png = self.png();
        assert_eq!((png.language, png.labels), (self.language, 1), "{self}");
        let decode = |bytes: &[u8]| {
            image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .unwrap_or_else(|err| panic!("invalid PNG for {self}: {err}"))
        };
        let page = decode(&png.bytes);
        let gray = page
            .as_luma8()
            .expect("expected an 8-bit grayscale preview");
        assert_eq!(gray.dimensions(), self.dots, "{self}");
        let pixels = gray.as_raw();
        assert!(pixels.contains(&0) && pixels.contains(&255), "blank {self}");
        assert!(
            page == decode(&self.draw(&label)),
            "PNG paths disagree for {self}"
        );
        label
    }

    fn check_pdf(&self, mode: OutputMode, expected_text: &str) -> lopdf::Result<()> {
        let rendered = self.pdf(mode);
        assert_eq!(
            (rendered.language, rendered.labels),
            (self.language, 1),
            "{mode:?} {self}"
        );
        let doc = lopdf::Document::load_mem(&rendered.bytes)?;
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 1, "{mode:?} {self}");
        let page = pages[&1];
        let bounds = doc.get_dictionary(page)?.get(b"MediaBox")?.as_array()?;
        assert_eq!(bounds.len(), 4);
        for (bound, dots) in bounds[2..].iter().zip([self.dots.0, self.dots.1]) {
            let points = f64::from(dots) * 72.0 / (25.4 * f64::from(DPMM));
            assert!(
                (bound.as_float_f64()? - points).abs() < 0.001,
                "page size for {mode:?} {self}"
            );
        }
        match mode {
            OutputMode::Raster => {
                let content = doc.get_and_decode_page_content(page)?;
                assert!(
                    content.operations.iter().any(|op| op.operator == "Do"),
                    "missing image draw for {self}"
                );
                let images = doc.get_page_images(page)?;
                assert_eq!(images.len(), 1, "{self}");
                let image = &images[0];
                assert_eq!(
                    (image.width, image.height),
                    (self.dots.0.into(), self.dots.1.into()),
                    "{self}"
                );
                let pixel_count = (self.dots.0 * self.dots.1) as usize;
                let pixels = doc
                    .get_object(image.id)?
                    .as_stream()?
                    .decompressed_content_with_limit(pixel_count)?;
                assert_eq!(pixels.len(), pixel_count, "incomplete image for {self}");
                assert!(pixels.contains(&0) && pixels.contains(&255), "blank {self}");
            }
            OutputMode::Vector => {
                let text = doc.extract_text(&[1])?.replace('\n', "");
                assert!(
                    text.contains(expected_text),
                    "missing {expected_text:?} in {text:?}"
                );
            }
        }
        Ok(())
    }
}

fn engine(c: &mut Criterion) {
    // Reject bad output before Criterion can save a partial baseline.
    let labels = CASES.each_ref().map(Case::check_png);
    for &(name, mode) in PDF_MODES {
        for (case, expected_text) in PDF_CASES {
            case.check_pdf(mode, expected_text)
                .unwrap_or_else(|err| panic!("invalid {name}/{case}: {err}"));
        }
    }
    #[cfg(feature = "vector")]
    let scenes = PDF_CASES.map(|(case, _)| {
        let drawer = DrawerOptions {
            antialias: false,
            ..case.drawer()
        };
        let scene = labelize::LabelScene::new(&case.parse()[0], drawer).unwrap();
        assert!(
            scene.to_pdf().unwrap() == case.pdf(OutputMode::Vector).bytes,
            "scene and direct vector PDF disagree for {case}"
        );
        (case, scene)
    });

    let mut parse = c.benchmark_group("parse");
    for case in &CASES {
        parse.throughput(Throughput::ElementsAndBytes {
            elements: 1,
            bytes: case.source.len() as u64,
        });
        parse.bench_function(case.id(), |b| b.iter(|| black_box(case).parse()));
    }
    parse.finish();

    let mut draw = c.benchmark_group("png_preparsed");
    draw.throughput(Throughput::Elements(1));
    for (case, label) in CASES.iter().zip(&labels) {
        draw.bench_function(case.id(), |b| b.iter(|| case.draw(black_box(label))));
    }
    draw.finish();

    let mut png = c.benchmark_group("png");
    png.throughput(Throughput::Elements(1));
    for case in &CASES {
        png.bench_function(case.id(), |b| b.iter(|| black_box(case).png()));
    }
    png.finish();

    for &(name, mode) in PDF_MODES {
        let mut pdf = c.benchmark_group(name);
        pdf.throughput(Throughput::Elements(1));
        for (case, _) in PDF_CASES {
            pdf.bench_function(case.id(), |b| b.iter(|| black_box(case).pdf(mode)));
        }
        pdf.finish();
    }

    #[cfg(feature = "vector")]
    {
        let mut encode = c.benchmark_group("pdf_vector_encode");
        encode.throughput(Throughput::Elements(1));
        for (case, scene) in &scenes {
            encode.bench_function(case.id(), |b| b.iter(|| black_box(scene).to_pdf().unwrap()));
        }
        encode.finish();
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3))
        .sample_size(30)
        .confidence_level(0.95)
        .noise_threshold(0.05);
    targets = engine
}
criterion_main!(benches);
