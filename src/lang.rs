//! The single front door for label data.
//!
//! Every entry point (CLI, HTTP service, wasm bindings) goes through
//! [`Language`] / [`parse_labels`] instead of picking parser types itself, so
//! adding a language means adding one enum variant and one match arm here —
//! the parsers, elements, and renderer stay untouched.

use crate::elements::label_info::LabelInfo;
use crate::error::LabelizeError;
use crate::parsers::cpcl::parser::CpclParser;
use crate::parsers::dpl::parser::DplParser;
use crate::parsers::epl::parser::EplParser;
use crate::parsers::tspl::parser::TsplParser;
use crate::parsers::{ParsePolicy, ZplParseOptions, ZplParser};

/// Horizontal placement of a declared EPL print buffer on a caller-sized canvas.
/// This does not change the paper dimensions or affect other languages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum EplOrigin {
    /// Keep file coordinates (the ordinary conversion default through 1.16.3).
    #[default]
    Legacy,
    /// Honor the printer's centered `q` buffer as in 1.16.4.
    Centered,
}

impl std::str::FromStr for EplOrigin {
    type Err = LabelizeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "legacy" => Ok(Self::Legacy),
            "centered" => Ok(Self::Centered),
            _ => Err(LabelizeError::Parse(
                "epl_origin must be legacy or centered".into(),
            )),
        }
    }
}

/// Language-specific choices for a file conversion. Defaults preserve the
/// ordinary PNG and PDF APIs. Only the detected language's option applies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct InputOptions {
    pub epl_origin: EplOrigin,
    pub zpl_fields: crate::ZplFieldMode,
}

impl InputOptions {
    pub fn new(epl_origin: EplOrigin, zpl_fields: crate::ZplFieldMode) -> Self {
        Self {
            epl_origin,
            zpl_fields,
        }
    }

    /// Parse with the same rules used by [PNG](Self::render_png) and
    /// [PDF](Self::render_pdf) conversion.
    pub fn parse_labels(
        self,
        language: Language,
        bytes: &[u8],
        dpmm: i32,
        text: crate::TextOptions,
    ) -> Result<Vec<LabelInfo>, LabelizeError> {
        language.parse_with_policy(
            bytes,
            dpmm,
            text,
            ParsePolicy {
                epl_origin: self.epl_origin,
                zpl_fields: self.zpl_fields,
                ..Default::default()
            },
            &mut crate::job::Trace::default(),
        )
    }
}

/// A label printer language the engine understands.
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    /// Zebra Programming Language (`^XA … ^XZ`).
    Zpl,
    /// Eltron Programming Language (line commands `A`, `B`, `P`, …).
    Epl,
    /// TSPL/TSC command language (`SIZE`, `TEXT`, `PRINT`, …).
    Tspl,
    /// CPCL, Zebra's mobile-printer language (`! 0 200 200 …` sessions).
    Cpcl,
    /// Datamax-O'Neil DPL (`<STX>L` … `E` label formats).
    Dpl,
}

impl Language {
    /// Lowercase name used by the HTTP `?language=` parameter, the wasm
    /// `lz_check` binding and JSON reports (`"zpl"`, `"epl"`, `"tspl"`, `"cpcl"` or `"dpl"`).
    pub fn name(self) -> &'static str {
        match self {
            Language::Zpl => "zpl",
            Language::Epl => "epl",
            Language::Tspl => "tspl",
            Language::Cpcl => "cpcl",
            Language::Dpl => "dpl",
        }
    }

    /// Inverse of [`Language::name`]; case-insensitive, unknown → `None`.
    pub fn from_name(name: &str) -> Option<Language> {
        match name.to_ascii_lowercase().as_str() {
            "zpl" => Some(Language::Zpl),
            "epl" => Some(Language::Epl),
            "tspl" => Some(Language::Tspl),
            "cpcl" => Some(Language::Cpcl),
            "dpl" => Some(Language::Dpl),
            _ => None,
        }
    }

    /// Parse `bytes` in this language into one [`LabelInfo`] per label.
    ///
    /// `dpmm` feeds `^MU` unit conversion in ZPL; EPL is dot-native and
    /// ignores it.
    pub fn parse(self, bytes: &[u8], dpmm: i32) -> Result<Vec<LabelInfo>, LabelizeError> {
        parse_labels_with_text_options(self, bytes, dpmm, Default::default())
    }

    // Internal bridge for the native binary. Ordinary parsing, validation
    // and /convert retain their permissive file-preview behavior.
    #[cfg(feature = "serve")]
    #[doc(hidden)]
    pub fn parse_for_printer(
        self,
        bytes: &[u8],
        dpmm: i32,
        text: crate::TextOptions,
        max_labels: usize,
    ) -> Result<Vec<LabelInfo>, LabelizeError> {
        self.parse_for_printer_with_warnings(bytes, dpmm, text, max_labels, |_, _| {})
    }

    // Warnings are indexed by the original zero-based label position, before
    // the receiver drops older labels from a long job.
    #[cfg(feature = "serve")]
    #[doc(hidden)]
    pub fn parse_for_printer_with_warnings(
        self,
        bytes: &[u8],
        dpmm: i32,
        text: crate::TextOptions,
        max_labels: usize,
        mut warn: impl FnMut(usize, &'static str),
    ) -> Result<Vec<LabelInfo>, LabelizeError> {
        let mut trace = crate::job::Trace::active();
        let labels = self.parse_with_policy(
            bytes,
            dpmm,
            text,
            ParsePolicy {
                epl_origin: EplOrigin::Centered,
                zpl_fields: crate::ZplFieldMode::Printer,
                require_complete: true,
                use_declared_dimensions: true,
                ignore_invalid_media: false,
                max_labels: Some(max_labels),
            },
            &mut trace,
        )?;
        if labels.is_empty() {
            return Err(LabelizeError::Parse("No labels found".into()));
        }
        for page in trace.pages {
            for issue in page.diagnostics {
                warn(issue.page - 1, issue.message);
            }
        }
        Ok(labels)
    }

    pub(crate) fn parse_with_policy(
        self,
        bytes: &[u8],
        dpmm: i32,
        text: crate::TextOptions,
        policy: ParsePolicy,
        trace: &mut crate::job::Trace,
    ) -> Result<Vec<LabelInfo>, LabelizeError> {
        match self {
            Language::Zpl => ZplParser::with_dpmm_and_text_options(dpmm, text)
                .with_field_mode(policy.zpl_fields)
                .parse_traced(
                    bytes,
                    ZplParseOptions {
                        use_declared_dimensions: policy.use_declared_dimensions,
                        max_labels: policy.max_labels,
                        require_complete_formats: policy.require_complete,
                    },
                    trace,
                ),
            Language::Epl => EplParser::new().parse_with_policy(bytes, dpmm, policy, trace),
            Language::Tspl => TsplParser::with_dpmm(dpmm).parse_with_policy(bytes, policy, trace),
            Language::Cpcl => CpclParser::with_dpmm(dpmm).parse_with_policy(bytes, policy, trace),
            Language::Dpl => DplParser::with_dpmm(dpmm).parse_with_policy(bytes, policy, trace),
        }
        .map_err(LabelizeError::Parse)
    }
}

/// Outcome of a [`validate`] pass: which language the data was checked as,
/// whether it parsed, and the parse error when it did not.
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    /// Language the data was checked as (auto-detected when not forced).
    pub language: Language,
    /// `true` when the data parsed without errors.
    pub ok: bool,
    /// Number of labels found (`0` when parsing failed).
    pub labels: usize,
    /// Parse error message when [`ValidationReport::ok`] is `false`.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub error: Option<String>,
}

/// Check the syntax of `bytes` without rendering: detect the language (or
/// use `forced` when given), parse, and report pass/fail plus the label
/// count. Empty input parses as zero labels, so it reports `ok`.
///
/// ```
/// use labelize::{validate, Language};
///
/// let job = b"SIZE 30 mm,10 mm\nCLS\nBAR 4,4,16,16\nPRINT 1\n";
/// let report = validate(job, 8, None);
/// assert!(report.ok);
/// assert_eq!(report.language, Language::Tspl);
/// assert_eq!(report.labels, 1);
///
/// let invalid = validate(b"PUTPCX 0,0,\"logo.pcx\"\n", 8, Some(Language::Tspl));
/// assert!(!invalid.ok);
/// assert!(invalid.error.is_some());
/// ```
pub fn validate(bytes: &[u8], dpmm: i32, forced: Option<Language>) -> ValidationReport {
    let language = forced.unwrap_or_else(|| detect_language(bytes));
    match parse_labels(language, bytes, dpmm) {
        Ok(labels) => ValidationReport {
            language,
            ok: true,
            labels: labels.len(),
            error: None,
        },
        Err(e) => ValidationReport {
            language,
            ok: false,
            labels: 0,
            error: Some(e.to_string()),
        },
    }
}

/// Pretty-print label source without changing what it renders: detect the
/// language (or use `forced`), reflow it one command per line, and return
/// the language together with the formatted bytes. Formatters never fail and
/// never touch binary payloads (`^FD` data, `GW`/`BITMAP` graphics), so the
/// output parses to the same labels as the input.
pub fn format_source(bytes: &[u8], forced: Option<Language>) -> (Language, Vec<u8>) {
    let language = forced.unwrap_or_else(|| detect_language(bytes));
    let formatted = match language {
        Language::Zpl => crate::parsers::zpl::format::format_zpl(bytes),
        Language::Epl => crate::parsers::epl::format::format_epl(bytes),
        Language::Tspl => crate::parsers::tspl::format::format_tspl(bytes),
        Language::Cpcl => crate::parsers::cpcl::format::format_cpcl(bytes),
        Language::Dpl => crate::parsers::dpl::format::format_dpl(bytes),
    };
    (language, formatted)
}

/// Parse `bytes` in the given [`Language`] into one [`LabelInfo`] per label.
///
/// Iterate over the result to render every label in a job.
///
/// ```
/// use labelize::{detect_language, parse_labels, DrawerOptions, Renderer};
/// use std::io::Cursor;
///
/// let job = b"^XA^FO8,8^FDBox A^FS^XZ^XA^FO8,8^FDBox B^FS^XZ";
/// let labels = parse_labels(detect_language(job), job, 8)?;
/// assert_eq!(labels.len(), 2);
///
/// let renderer = Renderer::new();
/// for label in &labels {
///     let mut png = Cursor::new(Vec::new());
///     renderer.draw_label_as_png(label, &mut png, DrawerOptions::default())?;
///     assert!(png.get_ref().starts_with(b"\x89PNG\r\n\x1a\n"));
/// }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn parse_labels(
    language: Language,
    bytes: &[u8],
    dpmm: i32,
) -> Result<Vec<LabelInfo>, LabelizeError> {
    language.parse(bytes, dpmm)
}

/// Parse text with the same settings passed to [`crate::render_label_with_text_options`].
/// Decoding happens here, while glyph selection happens during rendering.
pub fn parse_labels_with_text_options(
    language: Language,
    bytes: &[u8],
    dpmm: i32,
    text: crate::TextOptions,
) -> Result<Vec<LabelInfo>, LabelizeError> {
    // Preserve the low-level parser contract for callers inspecting print_width.
    parse_labels_with_origin(language, bytes, dpmm, text, EplOrigin::Centered)
}

/// Parse a file for conversion without replacing the caller's canvas dimensions.
pub fn parse_labels_with_origin(
    language: Language,
    bytes: &[u8],
    dpmm: i32,
    text: crate::TextOptions,
    epl_origin: EplOrigin,
) -> Result<Vec<LabelInfo>, LabelizeError> {
    InputOptions::new(epl_origin, Default::default()).parse_labels(language, bytes, dpmm, text)
}

/// Guess the language of `bytes` from its shape.
///
/// ZPL formats start with a caret or tilde. EPL uses one command letter per
/// line, and TSPL uses words such as `SIZE` and `PRINT`. A numeric `!` session
/// header identifies CPCL, and a leading STX byte identifies DPL. Empty or
/// unrecognized input falls back to ZPL.
pub fn detect_language(bytes: &[u8]) -> Language {
    // DPL streams begin with the <STX> control byte (0x02) — real DPL
    // files carry system-level commands before the first <STX>L.
    // A binary image job can begin with <SOH>D (disable immediate commands).
    let start = bytes.trim_ascii_start();
    let start = start
        .strip_prefix(b"\x01D")
        .unwrap_or(start)
        .trim_ascii_start();
    if start.first() == Some(&0x02) {
        return Language::Dpl;
    }

    let text = String::from_utf8_lossy(bytes);
    for line in text.split(['\n', '\r']) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut chars = line.chars();
        let first = chars.next().unwrap_or(' ');
        if first == '^' || first == '~' {
            return Language::Zpl;
        }
        // CPCL session header: `! {offset} {hdpi} {vdpi} {height} {qty}`
        // with a numeric offset (`! 0 200 200 210 1`). SGD/utility
        // headers (`! U1 setvar`, `! UTILITIES`) hold words, not numbers.
        if first == '!' {
            let rest = line[1..].trim_start();
            let starts_numeric = rest
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == '-');
            if starts_numeric {
                return Language::Cpcl;
            }
        }
        let word: String = line
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        if crate::parsers::tspl::DETECTION_WORDS.contains(&word.to_ascii_uppercase().as_str()) {
            return Language::Tspl;
        }
        if looks_like_epl_line(line) {
            return Language::Epl;
        }
    }
    Language::Zpl
}

/// EPL lines are a command letter plus comma-separated parameters: `q812`,
/// `A50,50,0,1,1,1,N,"Hi"`, a bare `N`, or one of the two-letter graphic
/// commands (`GW`, `GM`, `GG`, `GK`, `LO`, `LE`, `LW`, `LS`). Longer uppercase runs (`TEXT x,y`,
/// `SIZE 4,6`) are the TSPL signature, not EPL.
fn looks_like_epl_line(line: &str) -> bool {
    let command: String = line
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let rest = &line[command.len()..];
    match command.len() {
        0 => false,
        1 => rest.is_empty() || starts_parameter(rest),
        2 if matches!(line, "ZT" | "ZB") => true,
        2 => {
            matches!(
                command.as_str(),
                "FS" | "FR" | "FK" | "PA" | "GW" | "GG" | "GM" | "GK" | "LO" | "LE" | "LW" | "LS"
            ) && starts_parameter(rest)
        }
        _ => false,
    }
}

fn starts_parameter(rest: &str) -> bool {
    match rest.chars().next() {
        Some(c) => c.is_ascii_digit() || c == ',' || c == '"' || c.is_whitespace(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_zpl_from_caret_commands() {
        assert_eq!(
            detect_language(b"^XA\n^FO50,50\n^FDHi\n^FS\n^XZ"),
            Language::Zpl
        );
        assert_eq!(detect_language(b"\n\n~DG..."), Language::Zpl);
    }

    #[test]
    fn detects_epl_from_line_commands() {
        assert_eq!(
            detect_language(b"N\nq812\nA50,50,0,1,1,1,N,\"Hi\"\nP1\n"),
            Language::Epl
        );
        assert_eq!(
            detect_language(b"B50,10,0,3,2,7,200,B,\"123\""),
            Language::Epl
        );
        assert_eq!(detect_language(b"GW50,10,2,10,"), Language::Epl);
        assert_eq!(detect_language(b"LO10,20,100,5"), Language::Epl);
        assert_eq!(detect_language(b"LE10,20,100,5"), Language::Epl);
    }

    #[test]
    fn multi_letter_command_words_are_tspl() {
        assert_eq!(
            detect_language(b"SIZE 100 mm, 60 mm\nCLS\nTEXT 10,10,\"3\",0,1,1,\"Hi\"\nPRINT 1\n"),
            Language::Tspl
        );
        assert_eq!(detect_language(b"GAP 0,0\nPRINT 1\n"), Language::Tspl);
    }

    #[test]
    fn detects_cpcl_from_bang_header() {
        assert_eq!(
            detect_language(b"! 0 200 200 210 1\r\nTEXT 4 0 30 40 Hi\r\nPRINT\r\n"),
            Language::Cpcl
        );
        assert_eq!(
            detect_language(b"! 0.3937 200 200 1 1\nIN-INCHES\nT 4 0 0 0 cm\r\nPRINT"),
            Language::Cpcl
        );
        // SGD/utility headers are not label sessions; the file falls
        // through to the ZPL default.
        assert_eq!(
            detect_language(b"! U1 setvar \"device.friendly_name\" \"x\"\r\n"),
            Language::Zpl
        );
    }

    #[test]
    fn parse_labels_dispatches_cpcl() {
        let labels = parse_labels(
            Language::Cpcl,
            b"! 0 203 203 203 1\r\nPAGE-WIDTH 813\r\nTEXT 4 0 30 40 Hi\r\nPRINT\r\n",
            8,
        )
        .unwrap();
        assert_eq!(labels.len(), 1);
        // 203 dots at the header's 203 dpi = the manual's 8 dots/mm →
        // 25.375 mm, rendered dot-identical at the engine's 8 dpmm.
        assert_eq!(labels[0].label_height_mm, Some(203.0 / 8.0));
    }

    #[test]
    fn parse_labels_dispatches_tspl() {
        let tspl = parse_labels(
            Language::Tspl,
            b"SIZE 101.5 mm,203 mm\nCLS\nTEXT 50,50,\"1\",0,1,1,\"Hi\"\nPRINT 1\n",
            8,
        )
        .unwrap();
        assert_eq!(tspl.len(), 1);
        assert_eq!(tspl[0].label_width_mm, Some(101.5));
    }

    #[test]
    fn empty_or_ambiguous_input_defaults_to_zpl() {
        assert_eq!(detect_language(b""), Language::Zpl);
        assert_eq!(detect_language(b"<<<binary>>>\x00\x01"), Language::Zpl);
    }

    #[test]
    fn parse_labels_dispatches_both_languages() {
        let zpl = parse_labels(Language::Zpl, b"^XA^FO50,50^A0N,30,30^FDHi^FS^XZ", 8).unwrap();
        assert_eq!(zpl.len(), 1);
        let epl = parse_labels(Language::Epl, b"N\nA50,50,0,1,1,1,N,\"Hi\"\nP1\n", 8).unwrap();
        assert_eq!(epl.len(), 1);
    }

    #[test]
    fn language_names_roundtrip() {
        for lang in [Language::Zpl, Language::Epl, Language::Tspl, Language::Cpcl] {
            assert_eq!(Language::from_name(lang.name()), Some(lang));
        }
        assert_eq!(Language::from_name("ZPL"), Some(Language::Zpl));
        assert_eq!(Language::from_name("CPCL"), Some(Language::Cpcl));
        assert_eq!(Language::from_name("dpl"), Some(Language::Dpl));
        assert_eq!(Language::from_name("pdf"), None);
    }

    #[test]
    fn validate_passes_valid_labels() {
        let report = validate(b"^XA^FO50,50^A0N,30,30^FDHi^FS^XZ", 8, None);
        assert_eq!(report.language, Language::Zpl);
        assert!(report.ok);
        assert_eq!(report.labels, 1);
        assert!(report.error.is_none());
    }

    #[test]
    fn validate_reports_parse_errors() {
        let report = validate(b"N\nq812\nB10,10,0,J,2,4,80,B,\"oops\"\nP1\n", 8, None);
        assert_eq!(report.language, Language::Epl);
        assert!(!report.ok);
        assert_eq!(report.labels, 0);
        let err = report.error.expect("error message present");
        assert!(err.contains("Parse error"), "got: {err}");
    }

    #[test]
    fn validate_forced_language_skips_detection() {
        let report = validate(b"A50,50,0,1,1,1,N,\"Hi\"\nP1\n", 8, Some(Language::Epl));
        assert_eq!(report.language, Language::Epl);
        assert!(report.ok);
    }

    #[test]
    fn validate_empty_input_is_ok_with_zero_labels() {
        let report = validate(b"", 8, None);
        assert!(report.ok);
        assert_eq!(report.labels, 0);
    }

    #[test]
    fn format_source_dispatches_all_languages() {
        let (lang, out) = format_source(b"^XA^FDHi^FS^XZ", None);
        assert_eq!(lang, Language::Zpl);
        assert_eq!(out, b"^XA\n  ^FDHi\n^FS\n^XZ\n".to_vec());

        let (lang, out) = format_source(b"N\nA50,50,0,1,1,1,N,\"Hi\"\nP1\n", None);
        assert_eq!(lang, Language::Epl);
        assert_eq!(out, b"N\nA50,50,0,1,1,1,N,\"Hi\"\nP1\n".to_vec());

        let (lang, out) = format_source(b"SIZE 60 mm,30 mm\r\nCLS\r\nPRINT 1\r\n", None);
        assert_eq!(lang, Language::Tspl);
        assert_eq!(out, b"SIZE 60 mm,30 mm\nCLS\nPRINT 1\n".to_vec());
    }

    #[test]
    fn format_source_forced_language_skips_detection() {
        let (lang, _) = format_source(b"A50,50,0,1,1,1,N,\"Hi\"\nP1\n", Some(Language::Epl));
        assert_eq!(lang, Language::Epl);
    }

    #[test]
    fn format_source_round_trips_real_fixtures() {
        // Formatting must never change what parses: same label and element
        // counts on real corpus fixtures.
        let cases: [(&str, Language); 3] = [
            ("testdata/labels/dpdpl.zpl", Language::Zpl),
            ("testdata/labels/dpduk.epl", Language::Epl),
            ("testdata/unit/tspl_graphics.tspl", Language::Tspl),
        ];
        for (path, lang) in cases {
            let Ok(src) = std::fs::read(path) else {
                continue;
            };
            let before = parse_labels(lang, &src, 8).unwrap_or_else(|e| panic!("{path}: {e}"));
            let (_, formatted) = format_source(&src, Some(lang));
            let after = parse_labels(lang, &formatted, 8).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert_eq!(before.len(), after.len(), "{path} label count");
            for (b, a) in before.iter().zip(after.iter()) {
                assert_eq!(b.elements.len(), a.elements.len(), "{path} elements");
            }
        }
    }
}
