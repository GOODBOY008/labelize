//! The golden assertions and the report must use the same renderer, reference
//! and pixel policy. Only e2e_golden may explicitly update a mutable snapshot.

use crate::common::{image_compare, labelary_client, render_helpers};
use crate::language_goldens;
use labelize::{DrawerOptions, Language};
use std::path::PathBuf;

pub enum Limit {
    Percent(f64),
    Fixed,
    ReportOnly,
}

impl From<f64> for Limit {
    fn from(value: f64) -> Self {
        Self::Percent(value)
    }
}

pub struct Case {
    pub suite: &'static str,
    pub language: Language,
    pub name: &'static str,
    pub limit: Option<f64>,
    fixed: bool,
}

impl Case {
    pub fn new(
        suite: &'static str,
        language: Language,
        name: &'static str,
        rule: impl Into<Limit>,
    ) -> Self {
        let independent =
            language_goldens::fixed_tolerance(language.name(), name).filter(|_| suite == "unit");
        let limit = match (rule.into(), independent) {
            (Limit::Fixed, Some(max)) => Some(max),
            (Limit::Fixed, None) => panic!("{name}: missing fixed reference policy"),
            (_, Some(_)) => panic!("{name}: independent references require Fixed"),
            (Limit::Percent(max), None) => {
                assert!((0.0..=100.0).contains(&max), "{name}: invalid percentage");
                Some(max)
            }
            (Limit::ReportOnly, None) => None,
        };
        Self {
            suite,
            language,
            name,
            limit,
            fixed: independent.is_some(),
        }
    }

    pub fn input(&self) -> PathBuf {
        render_helpers::testdata_dir()
            .join(self.suite)
            .join(format!("{}.{}", self.name, self.language.name()))
    }

    pub fn exact(&self) -> bool {
        self.fixed && self.limit == Some(0.0)
    }

    fn evolabel(&self) -> bool {
        self.language == Language::Dpl && self.name.starts_with("dpl_real_")
    }

    fn bootstrap(&self, source: &[u8]) -> Vec<u8> {
        let name = self.name;
        match self.language {
            Language::Zpl => {
                // Request Labelary's native canvas. Deriving inches from mm
                // shifts inverted labels by one column and two rows.
                let (w, h) = render_helpers::LABELARY_LABEL_SIZE_IN;
                let opts = render_helpers::default_options();
                let png = labelary_client::labelary_bytes(source, opts.dpmm as u8, w, h)
                    .unwrap_or_else(|| {
                        panic!("{name}: missing Labelary capture, cannot bootstrap ZPL")
                    });
                let image = image::load_from_memory(&png).expect("decode Labelary response");
                assert_eq!((image.width(), image.height()), (813, 1626), "{name}");
                eprintln!("[bootstrap] {name}: Labelary");
                return png;
            }
            Language::Dpl if self.evolabel() => {
                return language_goldens::bootstrap_evolabel_dpl(name, source)
            }
            Language::Tspl | Language::Cpcl => {
                let fallback = if self.language == Language::Cpcl {
                    (576, 812)
                } else {
                    (812, 1624)
                };
                return language_goldens::bootstrap_preview(
                    self.language,
                    source,
                    render_helpers::unit_options(),
                    fallback,
                );
            }
            _ => {}
        }
        eprintln!("[bootstrap] {name}: renderer baseline");
        self.render(source)
    }

    fn render(&self, source: &[u8]) -> Vec<u8> {
        if self.evolabel() {
            let (w, h) = image::image_dimensions(self.input().with_extension("png"))
                .expect("DPL reference size");
            return language_goldens::render_evolabel_dpl(source, w, h);
        }
        if self.suite == "labels"
            && self.language == Language::Epl
            && matches!(self.name, "dpduk" | "epl2_showcase")
        {
            return render_helpers::render_epl_to_png(
                source,
                DrawerOptions {
                    // Carrier captures show the upright EPL image buffer,
                    // before feed direction. Unit masks test the printed page.
                    enable_inverted_labels: false,
                    antialias: false,
                    ..render_helpers::default_options()
                },
            );
        }
        language_goldens::render_unit(self.language, source)
    }

    pub fn compare(&self) -> (image_compare::CompareResult, Vec<u8>) {
        let input = self.input();
        let reference = input.with_extension("png");
        let source = std::fs::read(&input).unwrap_or_else(|e| panic!("{}: {e}", input.display()));
        if !self.fixed && !reference.exists() {
            std::fs::write(&reference, self.bootstrap(&source)).expect("write new golden PNG");
        }
        let expected =
            std::fs::read(&reference).unwrap_or_else(|e| panic!("{}: {e}", reference.display()));
        let actual = self.render(&source);
        let result = if self.exact() {
            image_compare::compare_images_exact(&actual, &expected)
        } else {
            image_compare::compare_images(&actual, &expected)
        };
        (result, actual)
    }

    pub fn can_update(&self) -> bool {
        self.language != Language::Zpl && !self.fixed && self.limit.is_some()
    }
}
