/**
 * Parse ZPL/EPL and render to PNG (or PDF when `want_pdf` is true).
 *
 * `src` is the raw label data (ZPL by default; pass `is_epl = true` for EPL
 * input, matching the server's Content-Type detection). For TSPL input use
 * [`lz_render_lang`] instead.
 *
 * Pass `antialias = true` for grayscale previews or `false` for black and white.
 *
 * Errors throw a string prefixed with the stage code: `1:` is a parse error
 * (HTTP 400 equivalent), `2:` a rendering error (HTTP 500 equivalent).
 */
export function lz_render(
  src: Uint8Array,
  width_mm: number,
  height_mm: number,
  dpmm: number,
  antialias: boolean,
  want_pdf: boolean,
  is_epl: boolean,
): Uint8Array;

/**
 * Language-explicit variant: `lang` is `"zpl"`, `"epl"` or `"tspl"`.
 * Unknown values fall back to ZPL, matching the CLI's sniff fallback.
 */
export function lz_render_lang(
  src: Uint8Array,
  width_mm: number,
  height_mm: number,
  dpmm: number,
  antialias: boolean,
  want_pdf: boolean,
  lang: string,
): Uint8Array;

/** The playground HTML page served by the labelize HTTP server. */
export function lz_playground_html(): string;
/** Encode a raster as ZPL text or binary TSPL. Invalid input throws a `1:` error. */
export function lz_encode(
  src: Uint8Array,
  dpmm: number,
  threshold: number,
  lang: string,
): Uint8Array;

/** Fill a Studio template using a UTF-8 JSON request (language, template_base64,
 * values). Returns native printer bytes. Invalid input throws a `1:` error and
 * exceeding the request or output byte limit throws a `3:` error. */
export function lz_template_fill(body: Uint8Array): Uint8Array;

/** Shared-layout output. Zero dimensions use declared sizes; unknown languages/modes fail.
 * scale applies only to vector PNG; all_pages applies only to vector PDF. */
export function lz_render_output(
  src: Uint8Array, width_mm: number, height_mm: number, dpmm: number,
  antialias: boolean, want_pdf: boolean, lang: string, mode: string,
  scale: number, all_pages: boolean,
): Uint8Array;

export type FontFamily = "sans" | "cjk" | "arabic";

/** Registration validates and copies each font. Release the registry after its last render. */
export class FontRegistry {
  constructor();
  registerBytes(id: string, bytes: Uint8Array, locales: readonly string[]): void;
  registerFamilyBytes(family: FontFamily, id: string, bytes: Uint8Array, locales: readonly string[]): void;
  free(): void;
}

export interface TextOptions {
  textMode?: "printer" | "unicode";
  eplOrigin?: "legacy" | "centered";
  /** Local preview only. Command order can change barcode content. */
  zplFields?: "printer" | "labelary";
  locale?: string;
  strictGlyphs?: boolean;
  /** Printer mode only uses untagged defaults for explicitly requested families. */
  fonts?: FontRegistry;
}

/** As lz_render_output, with per-render text handling. */
export function lz_render_output_with_text_options(
  src: Uint8Array, width_mm: number, height_mm: number, dpmm: number,
  antialias: boolean, want_pdf: boolean, lang: string, mode: string,
  scale: number, all_pages: boolean, options: TextOptions,
): Uint8Array;
