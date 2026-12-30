// A dedicated browser worker. Use the same wasm-bindgen module and options as
// the hosted /convert and /validate endpoints, off the editor's main thread.
import * as engine from './labelize_wasm_bg.js';

async function start() {
  const response = await fetch(new URL('./labelize_wasm_bg.wasm', import.meta.url));
  if (!response.ok) throw new Error('Preview engine unavailable');
  const imports = { './labelize_wasm_bg.js': engine };
  const { instance } = WebAssembly.instantiateStreaming &&
      response.headers.get('content-type') === 'application/wasm'
    ? await WebAssembly.instantiateStreaming(response, imports)
    : await WebAssembly.instantiate(await response.arrayBuffer(), imports);
  engine.__wbg_set_wasm(instance.exports);
  instance.exports.__wbindgen_start();
  self.postMessage({ ready: true });
}

const encoder = new TextEncoder();
self.onmessage = ({ data: { kind, code, params: p } }) => {
  const bytes = encoder.encode(code);
  try {
    if (kind === 'validate') {
      self.postMessage({ body: engine.lz_validate(bytes, p.dpmm, ''), status: 200 });
      return;
    }
    const png = engine.lz_render_output_with_text_options(
      bytes, p.w_mm, p.h_mm, p.dpmm, p.aa, false, p.fmt, p.mode, p.scale, false,
      { textMode: p.textMode, zplFields: p.zplFields, locale: p.locale || undefined, strictGlyphs: p.strictGlyphs },
    );
    self.postMessage({ body: png, status: 200 }, [png.buffer]);
  } catch (err) {
    // A normal engine diagnostic must reach the editor, including a strict
    // missing-glyph error. Infrastructure failures retire this worker instead.
    const match = /^([123]):([\s\S]*)$/.exec(String(err?.message ?? err));
    if (!match) throw err;
    const status = { 1: 400, 2: 500, 3: 413 }[match[1]];
    self.postMessage({ status, body: match[2] });
  }
};
start().catch(() => self.postMessage({ ready: false }));
