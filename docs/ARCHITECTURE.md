# Labelize Architecture

[Documentation index](README.md)

Labelize turns label-printer data (ZPL, EPL, TSPL, CPCL, DPL) into PNG or PDF. The design goal is
**N languages, one renderer**: each language gets a self-contained frontend
that compiles its commands into a shared, language-neutral IR; a single
language-blind renderer draws whatever the IR describes.

```
Input bytes + Language
  │
  ▼
src/lang.rs ── the only place that picks a parser
  │   Language::{Zpl, Epl, …}          enum of supported languages
  │   parse_labels(lang, bytes, dpmm)  front door every entry point calls
  │   detect_language(bytes)           content sniffing for extension-less input
  │
  ▼
src/parsers/<lang>/ ── per-language frontends (self-contained module trees)
  │   zpl/  parser.rs, virtual_printer.rs (state machine), command_utils.rs,
  │         fs.rs, charsets.rs (^CI), measurement_unit.rs (^MU),
  │         zebra_fonts.rs (font matrices + designator resolution),
  │         qr_payload.rs (^FD format conventions), stored_formats.rs (^FN/^XF)
  │   epl/  parser.rs, fonts.rs (font-number metrics)
  │   tspl/ parser.rs, fonts.rs (resident font cells; SIZE → LabelInfo dims)
  │   cpcl/ parser.rs, fonts.rs (Appendix-D font cells), format.rs,
  │         qr_payload.rs (B QR data conventions); header height /
  │         PAGE-WIDTH → LabelInfo dims
  │   dpl/  parser.rs, fonts.rs (Table C-2 cells + smooth 9 sizes),
  │         format.rs, qr_payload.rs (W1D conventions); bottom-left
  │         home → LabelPosition.from_bottom
  │
  ▼  compiles commands into
src/elements/ ── language-neutral IR
  │   Text, Barcode*WithData, Graphic*, StoredFormat, LabelInfo {…}
  │   CONTRACT: an element must fully describe its rendering without
  │   naming any printer language. Per-language calibration is resolved
  │   BEFORE the element exists (see "Calibration lives parser-side").
  │
  ▼
src/text/ ── Unicode script runs, font registry and grapheme fallback
  │
  ▼
src/drawers/ ── language-blind layout and rendering
  │   dispatches per element type; keys text off FontFace (asset +
  │   substitute calibration), never off a printer's font names.
  │   CI-guarded by tests/unit_architecture.rs.
  │
  ├─ raster (default) ─► src/images/ ─► PNG or image-backed PDF
  │
  └─ vector (opt-in) ──► renderer/scene.rs ─► searchable PDF or tiny-skia PNG
```

Text and barcode layout are shared by the raster renderer and the scene.
`src/output.rs` validates output options and selects the backend. A `LabelScene`
can be reused for PDF and scaled PNG; local pixel regions preserve operations
such as inversion and XOR. PNG previews retain grayscale edge coverage for
text and shapes by default. The raster renderer uses clipped coverage masks
for curves and diagonals. Both backends keep barcode modules binary, including
at fractional scene scales. Monochrome PNG uses the printer dot rendering path.
Both modes store 8-bit grayscale samples. See [Vector output](VECTOR_OUTPUT.md) for
searchable text, multipage output and fidelity limits.

The PDF writers share a scene traversal in `renderer/scene/pdf.rs`.
Single-page labels with simple embedded text can write their TrueType
subsets directly. The first unsupported operation discards that attempt
and routes the entire document through krilla.

### Coordinates and transforms

The parser resolves units and persistent settings. A saved ZPL format keeps
ordered layout steps beside the stored fields. Recall replays these steps on
the caller's defaults without reparsing counted images or field data.
A `LabelPosition` identifies which coordinates still depend on preceding
geometry. The renderer resolves them when the preceding extent is known.
An explicit zero stays fixed. Translations skip continued axes.

A local transform operates about the field's anchor. The raster and scene
paths share glyph placement and keep native PDF text where composition
permits. Width clipping, centering, page inversion and reflection follow
field placement. The vector PNG backend flips the final samples to keep
odd margins and fractional scales symmetric. See the
[low-level position migration](RENDERING_NOTES.md#low-level-rust-positions).

## The two invariants

### 1. Calibration lives parser-side

Everything that encodes "how a specific printer family renders" belongs to
the language's parser module, and is resolved into final semantic values
before an element is built:

| Printer-language knowledge | Resolved into the IR as |
|---|---|
| Zebra font designator (A–H, P–V, 0, 1, GS), ^CW remap, magnification matrices | `FontInfo { face: FontFace, advance_mult, dedot_zero, width, height }` |
| QR input switches, byte counts, optional masks and structured append | `BarcodeQrWithData` contains the correction level and `BarcodeQr.encoding` carries ordered byte segments, mask and append metadata |
| Code 128 subset selectors, control bytes and function expressions | `Barcode128WithData.codewords` holds resolved start and data words for explicit modes. The encoder adds Mod 103 and stop once. |
| Retail fields with a two- or five-digit add-on | Primary barcode and `BarcodeKind::EanSupplement` at resolved positions in reading order |
| Counted and quoted PDF417 input | `BarcodePdf417WithData::payload()` returns the original octets. Compaction is an encoder option. |
| ^CI charset tables | final Unicode text in `TextField` |
| ^MU unit conversion | dot-unit positions/sizes |
| ^FN/^XF template field merging | fully resolved drawable elements |

`parsers/zpl/zebra_fonts.rs` owns the Zebra matrices and the
designator→`FontFace` mapping; other languages map their own font identifiers
onto `FontFace` values (see EPL) and never call into ZPL modules.

### 2. The IR and the renderer are language-blind

`elements` and `drawers` never mention a printer language. `FontFace`
(`elements/font_face.rs`) is the rendering class — which embedded TTF to use
plus the substitute's measured calibration (cap scale, advance ratio,
line-height factor). The renderer's `draw_text` branches on the face, not on
font names. `tests/unit_architecture.rs` enforces both directions in CI:

- shared modules (`text`, `drawers`, `elements`, `barcodes`, `images`) must not
  reference `parsers::`;
- `drawers` code (comments stripped) must carry no `zpl`/`epl`/`tspl` tokens.

Barcode encoders (`src/barcodes/`) are deliberately exempt from the token
scan: symbology-level stream semantics (Code 128 invocation codes, ECC 200
DataMatrix escapes) are encoder concerns — the language flavor is only which
parameters a command exposes.

## Multilingual text

Printer command languages and human writing systems are independent.
The default `Printer` mode keeps the calibrated resident-font path. In
`Unicode` mode each parser still owns field decoding. ZPL records which
deferred text slots had no explicit charset so it can test the final bytes
for valid UTF-8 after template expansion. Barcode and image bytes bypass
that decision. The text engine works on decoded fields only.

`TextOptions` carries a per-job locale, missing-glyph policy and a shared
immutable `FontRegistry`. Build the registry once from trusted local font
bytes. Registration checks outline support and indexes the Unicode character
map. A request cannot change another request's registry. No host fonts are
discovered implicitly. [Unicode text](LANGUAGES.md#unicode-text) describes
the selection order and [custom fonts](USAGE.md#custom-fonts) documents the
manifest used by the CLI and native service.

`FontResolver` selects a face for an entire grapheme, keeping printer-selected
and linked faces ahead of the registry. The layout engine normalizes Unicode
display text to NFC, groups graphemes by face and script within directional
runs and shares measurement and placement across outputs. Explicit shaping
and bidirectional settings still apply. The strict check runs on retained
lines after wrapping. PDF output uses the actual font runs and logical text
order independently of the selected locale.

The parser resolves [international font aliases](LANGUAGES.md#labelary-international-fonts)
to a neutral `FamilyRequest`, including the baseline ratio, and keeps a
resident substitute in `FontInfo.face`. Both modes resolve explicit family
defaults before that substitute. Unicode mode also ranks regional entries
before the family default and considers general fallbacks afterwards.
This keeps regional variants local to the requesting field. The renderer
never needs the printer's font identifier.

To extend glyph coverage, register an outline font with suitable language
tags and test mixed fields, wrapping, rotation and PDF text extraction.
Check regional glyph variants using distinct fonts for the same code point.
For scripts requiring new shaping, bidirectional or line-breaking behavior,
add that behavior and fixtures in the shared text pipeline. Adding a font
alone does not establish full typographic support for a writing system.

## Public API surface

```rust
// Explicit language
let labels = labelize::parse_labels(Language::Zpl, &bytes, dpmm)?;

// Sniffed
let lang = labelize::detect_language(&bytes);

// Or the classic per-parser API (unchanged, still public)
let labels = labelize::ZplParser::with_dpmm(8).parse(&bytes)?;
let labels = labelize::EplParser::new().parse(&bytes)?;
```

Entry points (CLI, HTTP `/convert`, wasm bindings) all delegate to
`parse_labels`/`detect_language`; none of them name parser types.

### Constructing text elements in Rust

The high-level rendering calls take the same arguments. Code that
constructs `elements::text_flow::TextFlow` by listing every field needs
the extra layout values. Add `..Default::default()` to the old literal.
Include `..` when destructuring a subset of the fields.

```rust
use labelize::elements::text_flow::{TextDirection, TextFlow};

let flow = TextFlow {
    direction: TextDirection::Horizontal,
    character_spacing: 2,
    wrap_spacing: 0.0,
    origin_width: 0.0,
    ..Default::default()
};
let TextFlow { direction, character_spacing, .. } = flow;
```

The defaults use a field origin, face metrics and natural size, with
no extra impressions. Set `origin` for a rotating cell corner, `cell`
for native metrics, `line_height` to override the pitch, `fit` for
bounded resizing and `overstrike` for additional impressions.
A reversed field with a fixed-size block and a `reverse_inset` paints
white glyphs on its own black rectangle. The inset reserves dots
above and below a line, or on the sides of an upright column.
Other reversed fields still invert the pixels under their ink.
These additions break exhaustive literals and patterns. No enum in the
previous text API gained a variant. Asian fields may produce multiple
runs when the cell size changes.

### Constructing barcode elements in Rust

The byte-oriented parser and renderer entry points have the same signatures.
Callers that construct elements with Rust struct literals need to initialize
the new fields. The following values keep automatic encoding and the
default interpretation line when building elements directly.

| Element | Fields or constructor |
| --- | --- |
| `Barcode128WithData` | `codewords: None`, `caption_style: Default::default()` |
| `Barcode39WithData` | `caption_style: Default::default()` |
| `Barcode2of5WithData` | `caption_style: Default::default()`, `check_handling: Default::default()` |
| `BarcodeUca` | `check_digit: true` to include the check in the UPC-A caption |
| `BarcodeSymbol` | `caption_alignment: FieldAlignment::Center`. For postal symbols `ratio` is the pitch in modules, normally `2.5`. |
| `BarcodeQr` | `BarcodeQr::new(magnification, orientation)` or `encoding: Default::default()` |
| `BarcodePdf417` | `binary_compaction: false` |
| `BarcodePdf417WithData` | `data_bytes: None` for text or `BarcodePdf417WithData::from_bytes` for printer bytes |

When destructuring `BarcodeUca`, bind `check_digit` or use `..` to ignore
unused fields. The setting affects only the printed text. The shared UPC-E
encoder accepts number systems 0 and 1 and validates the check on complete
eight-digit numbers. A ZPL `^B9` field discards a supplied check before
calling that encoder.

An explicit CPCL `BARCODE-TEXT` font and offset produce a separate
`TextField` after the barcode group. The member barcodes have their own
captions switched off. Consumers walking the elements should keep this
field when moving the group.

Use `BarcodePdf417WithData::payload()` to read the encoded input in both cases.
When the `skill` feature is enabled, exhaustive matches on `ElementType` must
also handle `ElementType::Barcode` for symbols without a dedicated variant.

### Compatibility aliases

The 2026-10 module reorganization moved files into per-language directories.
Old paths remain importable as re-export shims: `parsers::zpl_parser`,
`parsers::epl_parser`, `parsers::virtual_printer`,
`parsers::command_utils`, `parsers::fs`, `encodings`. New code should use
`parsers::zpl::…` / `parsers::epl::…` directly.

## Adding a new language (checklist)

Example: TSPL (shipped — see `parsers/tspl/`).

1. **Frontend module** — `src/parsers/tspl/` (`parser.rs` at minimum, plus
   `fonts.rs` etc. as needed). Map commands onto the shared `LabelElement`
   IR; resolve font identifiers into `FontFace` values yourself (do not
   import another language's font tables); keep your payload conventions
   parser-side so elements carry raw/resolved data. Prefer explicit
   `Err` over silently wrong rendering for unknown or ambiguous syntax.
2. **Front door** — add a `Language::Tspl` variant and one `match` arm in
   `src/lang.rs` (both in `Language::parse` and, if needed, a sniffing rule
   in `detect_language`).
3. **Entry points** — one `match` arm each: CLI `InputFormat` + file
   extension, HTTP Content-Type, wasm parameter. None of these need parser
   types.
4. **Tests** —
   - Parser tests in `tests/unit_tspl_parser.rs` with inline inputs.
   - Shared render helpers in `tests/common/render_helpers.rs` for parsing
     and rendering fixtures at the right dimensions.
   - Cases in the [unit](../tests/golden/unit.rs) or
     [label](../tests/golden/labels.rs) registry. Document reference
     provenance in the [test corpus](TEST_CORPUS.md) and identify local
     renderer baselines explicitly (see [TSPL baselines](TSPL_BASELINES.md)).
   - Run `e2e_golden` and `e2e_diff_report` and review the new language
     section in the [reports](../testdata/diffs/README.md).
5. **Docs** — update language coverage, corpus provenance and relevant tutorials,
   plus the command table in `AGENTS.md` and a CHANGELOG entry. Add new reference
   documents to the [documentation index](README.md).

Do **not** touch `drawers/`, `elements/` semantics, or another language's
module. If the renderer lacks something your language needs, add a neutral
IR field + parser-side resolution and keep the renderer branch
language-blind (`tests/unit_architecture.rs` will hold you to it).
