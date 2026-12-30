// Run after wasm/build.sh: node --experimental-vm-modules --test workers/*.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createContext, runInNewContext, SourceTextModule, SyntheticModule } from 'node:vm';
import test from 'node:test';
import { execFileSync } from 'node:child_process';
import * as glue from '../wasm/npm/labelize_wasm_bg.js';

// Use the actual generated wasm-bindgen glue and WASM. Only the bundler's
// binary import is adapted for Node; no engine/encode behavior is mocked.
const wasmBytes = readFileSync(new URL('../wasm/npm/labelize_wasm_bg.wasm', import.meta.url));
const wasm = new WebAssembly.Module(wasmBytes);
const spec = JSON.parse(readFileSync(new URL('../src/playground/openapi.json', import.meta.url), 'utf8'));
async function loadWorker(context) {
  const module = new SourceTextModule(readFileSync(new URL('./worker.js', import.meta.url), 'utf8'), { context });
  // Keep the synthetic imports alive until their evaluation callbacks
  // finish. Node 22 can otherwise crash in SyntheticModule evaluation.
  const dependencies = [];
  await module.link((specifier) => {
    const values = specifier.endsWith('.json') ? { default: spec } : specifier.endsWith('.wasm') ? { default: wasm } : glue;
    const dependency = new SyntheticModule(Object.keys(values), function () {
      for (const [name, value] of Object.entries(values)) this.setExport(name, value);
    }, { context });
    dependencies.push(dependency);
    return dependency;
  });
  await module.evaluate();
  dependencies.length = 0;
  return module.namespace.default;
}
const worker = await loadWorker();
const png = readFileSync(new URL('../testdata/labels/amazon.png', import.meta.url));
const call = (query, body = png) => worker.fetch(new Request(`https://example.com/encode${query}`, { method: 'POST', body }), {});

const fill = (body, type = 'application/json', headers = {}) => worker.fetch(
  new Request('https://example.com/template/fill', {
    method: 'POST', body, duplex: 'half', headers: { 'content-type': type, ...headers },
  }), {},
);

test('Worker returns native template jobs for all five printer languages', async () => {
  const fixture = name => readFileSync(new URL(`../testdata/templates/${name}`, import.meta.url));
  const values = JSON.parse(fixture('second.json'));
  for (const [language, requested] of [['zpl', 'ZPL'], ['tspl', 'tsc'], ['epl', 'epl2'], ['cpcl', 'cpcl'], ['dpl', 'dpl']]) {
    const source = fixture(`printers/shipping.tpl.${language}`);
    const bytes = Buffer.from(JSON.stringify({ language: requested, template_base64: source.toString('base64'), values }));
    const body = new ReadableStream({
      start(controller) {
        controller.enqueue(bytes.subarray(0, 13));
        controller.enqueue(bytes.subarray(13));
        controller.close();
      },
    });
    const response = await fill(body, 'Application/JSON; charset=utf-8', { origin: 'https://client.example' });
    assert.equal(response.status, 200);
    assert.equal(response.headers.get('content-type'), 'application/octet-stream');
    assert.equal(response.headers.get('content-disposition'), `attachment; filename="job.${language}"`);
    assert.equal(response.headers.get('access-control-allow-origin'), '*');
    assert.equal(response.headers.get('access-control-expose-headers'), 'Content-Disposition');
    assert.deepEqual(Buffer.from(await response.arrayBuffer()), fixture(`printers/second.${language}`));
  }
});

test('Worker enforces the template fill media type and raw request limit', async () => {
  assert.equal((await fill('{}', 'text/plain')).status, 415);
  const bad = await fill('{');
  assert.equal(bad.status, 400);
  assert.equal(bad.headers.has('content-disposition'), false);
  assert.ok(await bad.text());
  const source = Buffer.from('^XA\n^FXLabelize field text^FS\n^FO5,5^FH^FD{{order_no}}^FS\n^XZ\n').toString('base64');
  assert.equal((await fill(JSON.stringify(['zpl', source, { order_no: '000123' }]))).status, 400);
  const limit = 2 * 1024 * 1024;
  assert.equal((await fill('{}', 'application/json', { 'content-length': String(limit + 1) })).status, 413);
  const body = new ReadableStream({
    start(controller) {
      controller.enqueue(new Uint8Array(limit));
      controller.enqueue(new Uint8Array(1));
      controller.close();
    },
  });
  assert.equal((await fill(body)).status, 413);
  // Keep the WASM binding's error contract for callers independent of HTTP.
  assert.throws(() => glue.lz_template_fill(new Uint8Array(limit + 1)), /3:.*2 MiB/);
});

test('Worker rejects filled jobs over the conversion size limit', async () => {
  const field = '^FXLabelize field text^FS\n^FO1,1^A0N,20,20^FH^FD{{product}}^FS\n';
  const source = Buffer.from('^XA\n' + field.repeat(1024) + '^XZ\n');
  const response = await fill(JSON.stringify({
    language: 'zpl', template_base64: source.toString('base64'),
    values: { product: 'p'.repeat(2048) },
  }));
  assert.equal(response.status, 413);
  assert.match(await response.text(), /2 MiB/);
});

test('public API supports preflight and schema without initializing WASM', async () => {
  let initializations = 0;
  const isolated = await loadWorker(createContext({
    Request, Response, Headers, URL, Uint8Array,
    WebAssembly: { Instance: WebAssembly.Instance, instantiate() { initializations++; throw new Error('engine unavailable'); } },
  }));
  for (const path of [...Object.keys(spec.paths), '/openapi.json']) {
    const response = await isolated.fetch(new Request(`https://example.com${path}`, {
      method: 'OPTIONS', headers: { origin: 'https://client.example', 'access-control-request-method': path === '/health' || path === '/openapi.json' ? 'GET' : 'POST', 'access-control-request-headers': 'content-type' },
    }), {});
    assert.equal(response.status, 204);
    assert.equal(await response.text(), '');
    assert.equal(response.headers.get('access-control-allow-origin'), '*');
    assert.match(response.headers.get('access-control-allow-headers'), /content-type/i);
    assert.equal(response.headers.has('access-control-allow-credentials'), false);
  }
  const schema = await isolated.fetch(new Request('https://example.com/openapi.json'), {});
  assert.equal(schema.headers.get('content-type'), 'application/json');
  assert.deepEqual(await schema.json(), spec);
  assert.equal((await isolated.fetch(new Request('https://example.com/health'), {})).status, 200);
  assert.equal(initializations, 0);
  const failure = await isolated.fetch(new Request('https://example.com/convert', { method: 'POST', body: '^XA^XZ' }), {});
  assert.equal(failure.status, 500);
  assert.equal(failure.headers.get('access-control-allow-origin'), '*');
  assert.equal(initializations, 1);
});

test('CORS survives actual WASM success, bad requests, and validation failures', async () => {
  for (const [path, body, status] of [
    ['/convert?width=100&height=60', '^XA^FO10,10^FDAPI^FS^XZ', 200],
    ['/convert?dpmm=0', '^XA^XZ', 400],
    ['/validate?language=bogus', '^XA^XZ', 400],
    ['/validate?language=tspl', 'AZTEC', 200],
    ['/format?language=zpl', '^XA^FDAPI^FS^XZ', 200],
    ['/encode?language=tspl', png, 200],
  ]) {
    const response = await worker.fetch(new Request(`https://example.com${path}`, {
      method: 'POST', headers: { origin: 'https://client.example', 'content-type': 'application/zpl' }, body,
    }), {});
    assert.equal(response.status, status, path);
    assert.equal(response.headers.get('access-control-allow-origin'), '*', path);
    if (path.startsWith('/validate?language=tspl')) assert.equal((await response.json()).ok, false);
  }
  const html = await worker.fetch(new Request('https://example.com/playground/'), {});
  assert.equal(html.headers.has('access-control-allow-origin'), false);
  assert.deepEqual(JSON.parse(/<script id="api-data" type="application\/json">([\s\S]*?)<\/script>/.exec(await html.text())[1]), spec);
});

// Run the browser module with its own wasm-bindgen globals, just as a
// dedicated worker would. Transfer responses across the context boundary.
async function loadPreview(response) {
  let receive;
  const next = () => new Promise(resolve => { receive = resolve; });
  const self = { postMessage: (data, transfer) => receive(structuredClone(data, { transfer })) };
  const context = createContext({
    self, WebAssembly, URL, TextDecoder, TextEncoder,
    fetch: async url => url.pathname === '/assets/preview/labelize_wasm_bg.wasm' ? response : Response.error(),
  });
  const entry = new SourceTextModule(readFileSync(new URL('./preview-worker.js', import.meta.url), 'utf8'), {
    context, initializeImportMeta(meta) { meta.url = 'https://example.com/assets/preview/worker.js'; },
  });
  await entry.link(specifier => {
    assert.equal(specifier, './labelize_wasm_bg.js');
    return new SourceTextModule(readFileSync(new URL('../wasm/npm/' + specifier, import.meta.url), 'utf8'), { context });
  });
  const initialized = next();
  await entry.evaluate();
  return {
    ready: (await initialized).ready,
    send(data) {
      const result = next();
      self.onmessage({ data });
      return result;
    },
  };
}

test('only hosted previews opt into browser WASM and report initialization failure', async () => {
  const page = await worker.fetch(new Request('https://example.com/playground/'), {});
  assert.match(await page.text(), /<meta name="labelize-preview-worker" content="\/assets\/preview\/worker\.js">/);
  assert.doesNotMatch(glue.lz_playground_html(), /<meta name="labelize-preview-worker"/);
  assert.equal((await loadPreview(new Response(null, { status: 404 }))).ready, false);
});

test('browser WASM matches hosted PNG, validation and strict glyph diagnostics', async () => {
  const preview = await loadPreview(new Response(wasmBytes, { headers: { 'content-type': 'application/wasm' } }));
  assert.equal(preview.ready, true);
  const chinese = '^XA\n^CI28\n^CFJ,50\n^FO100,100^FD千军易得, 一将难求^FS\n^XZ';
  const tspl = 'SIZE 40 mm,30 mm\nDIRECTION 1\nCLS\nTEXT 10,10,"1",0,1,1,"Sized"\nPRINT 1\n';
  const raster = { w_mm: 101.6, h_mm: 152.4, dpmm: 8, aa: true, fmt: 'zpl', mode: 'raster',
    scale: 1, textMode: 'unicode', locale: '', strictGlyphs: false };
  for (const [code, params, query, status] of [
    [chinese, raster, 'width=101.6&height=152.4&text_mode=unicode', 200],
    ['^XA^FO15,19^FN7^FS^FN7^FDONE^FS^FN7^FDTWO^FS^XZ',
      { ...raster, zplFields: 'labelary' }, 'width=101.6&height=152.4&text_mode=unicode&zpl_fields=labelary', 200],
    [chinese.replace('千', '𠀀'), { ...raster, strictGlyphs: true }, 'width=101.6&height=152.4&text_mode=unicode&strict_glyphs=true', 400],
    [tspl, { ...raster, fmt: 'tspl', textMode: 'printer', mode: 'vector', scale: 2, aa: false, w_mm: 40, h_mm: 30 },
      'width=40&height=30&mode=vector&scale=2&antialias=false', 200],
  ]) {
    const post = path => worker.fetch(new Request('https://example.com' + path, {
      method: 'POST', headers: { 'content-type': 'application/' + params.fmt }, body: code,
    }), {});
    const report = await preview.send({ kind: 'validate', code, params });
    assert.deepEqual(JSON.parse(report.body), await (await post('/validate?dpmm=8')).json());
    const local = await preview.send({ kind: 'png', code, params });
    const remote = await post('/convert?' + query);
    assert.equal(local.status, status);
    assert.equal(remote.status, status);
    if (remote.ok) assert.ok(Buffer.from(await remote.arrayBuffer()).equals(local.body), query);
    else assert.equal(local.body, await remote.text());
  }
});

test('playground and npm package include the complete embedded font notices', async () => {
  const response = await worker.fetch(new Request('https://example.com/playground/'), {});
  const html = await response.text();
  for (const [id, file] of [
    ['unifont-license', 'Unifont-OFL.txt'],
    ['roboto-condensed-license', 'Roboto-Condensed-Apache2.txt'],
    ['roboto-flex-license', 'Roboto-Flex-OFL.txt'],
  ]) {
    const notice = readFileSync(new URL(`../licenses/${file}`, import.meta.url), 'utf8');
    assert.ok(html.includes(`<pre id="${id}">${notice}</pre>`), file);
    assert.equal(readFileSync(new URL(`../wasm/npm/${file}`, import.meta.url), 'utf8'), notice);
  }
});

test('project pages and sitemap use the configured origin without initializing WASM', async () => {
  const isolated = await loadWorker(createContext({
    Request, Response, URL, WebAssembly: { instantiate() { throw new Error('unexpected WASM'); } },
  }));
  const origin = 'https://labelize.764629910.workers.dev';
  const base = 'https://labels.example';
  const ASSETS = { fetch(request) {
    if (new URL(request.url).pathname === '/sitemap.xml') {
      return new Response(`<urlset><url><loc>${origin}/docs/</loc></url></urlset>`, { headers: { 'content-type': 'application/xml' } });
    }
    const html = `<head><link rel="canonical" href="${origin}/docs/cli/"></head><body>${origin}/convert</body>`;
    return new Response(html, { headers: { 'content-type': 'text/html', etag: '"original"' } });
  } };
  const env = { ASSETS, PUBLIC_BASE_URL: base };
  const get = (url, method = 'GET') => isolated.fetch(new Request(url, { method }), env);
  const redirect = await get(origin + '/docs/cli/?q=test');
  assert.equal(redirect.status, 301);
  assert.equal(redirect.headers.get('location'), base + '/docs/cli/?q=test');
  const canonical = await get(base + '/docs/cli/');
  assert.equal(canonical.headers.has('etag'), false);
  const head = await get(base + '/docs/cli/', 'HEAD');
  assert.equal(head.headers.has('etag'), false);
  assert.equal(await head.text(), '');
  assert.equal(await canonical.text(), `<head><link rel="canonical" href="${base}/docs/cli/"></head><body>${origin}/convert</body>`);
  assert.match(await (await get(base + '/sitemap.xml')).text(), /labels\.example\/docs\//);
  assert.ok((await (await get(base + '/robots.txt')).text()).includes(base + '/sitemap.xml'));
  assert.equal((await get(base + '/playground')).headers.get('location'), base + '/playground/');
  assert.equal(await (await get(base + '/playground/', 'HEAD')).text(), '');
});

test('legacy homepage fragments migrate without sending shared label code to the server', () => {
  const script = readFileSync(new URL('./site/assets/legacy.js', import.meta.url), 'utf8');
  for (const [hash, expected] of [
    ['', null], ['#integrate', null], ['#docs', '/docs/'],
    ['#docs/http/post-convert', '/docs/http/#post-convert'], ['#docs/rust', '/docs/rust/'],
    ['#api', '/playground/#api'], ['#playground', '/playground/#playground'],
    ['#f=dpl&u=mm&d=8&c=bZXhhbXBsZQ', '/playground/#f=dpl&u=mm&d=8&c=bZXhhbXBsZQ'],
  ]) {
    let destination = null;
    runInNewContext(script, { location: { hash, search: '', replace(value) { destination = value; } }, URLSearchParams });
    assert.equal(destination, expected);
  }
});

test('worker uses real WASM and preserves both round trips', async () => {
  const { lz_render_lang } = glue;
  const outputs = [];
  for (const lang of ['zpl', 'tspl']) {
    const response = await call(`?language=${lang}`);
    assert.equal(response.status, 200);
    assert.equal(response.headers.get('content-type'), lang === 'zpl' ? 'text/plain; charset=utf-8' : 'application/octet-stream');
    const code = new Uint8Array(await response.arrayBuffer());
    const converted = await worker.fetch(new Request('https://example.com/convert?width=101.625&height=203.25&dpmm=8', {
      method: 'POST', headers: { 'content-type': 'application/' + lang }, body: code,
    }), {});
    assert.equal(converted.status, 200);
    const preview = new Uint8Array(await converted.arrayBuffer());
    assert.deepEqual(preview, lz_render_lang(code, 101.625, 203.25, 8, false, false, lang));
    outputs.push(preview);
  }
  assert.deepEqual(outputs[0], outputs[1]);
});

test('worker rejects invalid query parameters instead of silently defaulting', async () => {
  for (const query of ['dpmm=0', 'dpmm=-1', 'dpmm=8junk', 'dpmm=1.5', 'dpmm=2147483648', 'dpmm=', 'threshold=-0', 'threshold=-1', 'threshold=256', 'threshold=2.5', 'threshold=abc', 'threshold=', 'language=', 'language=epl', 'dpmm=8&dpmm=12', 'language=zpl&language=tspl']) {
    assert.equal((await call(`?${query}`)).status, 400, query);
  }
  assert.equal((await call('', new Uint8Array())).status, 400);
  assert.equal((await call('', 'not an image')).status, 400);
  const oversized = await call('', 'P6\n4097 4096\n255\n');
  assert.equal(oversized.status, 400);
  assert.match(await oversized.text(), /16 Mi pixels/);
});

test('worker respects threshold extremes and uppercase language', async () => {
  for (const [threshold, byte] of [[0, '00'], [255, 'FF']]) {
    const response = await call(`?language=ZPL&threshold=${threshold}`);
    assert.equal(response.status, 200);
    const code = await response.text();
    if (threshold === 0) {
      for (const field of code.split('^GFA,').slice(1)) {
        const hex = field.slice(field.indexOf('\n') + 1).split('^FS')[0].replace(/\s/g, '');
        assert.match(hex, /^0+$/);
      }
    }
    else assert.ok(code.includes(byte));
  }
});

test('Node init subpath exposes image encoding, template filling and per-instance fonts', () => {
  // init.mjs owns a separate engine instance; use a fresh process so its
  // wasm-bindgen memory caches cannot alias the worker's instance.
  execFileSync(process.execPath, ['--input-type=module', '-e', `
    import assert from 'node:assert/strict';
    import { readFileSync } from 'node:fs';
    import { FontRegistry, lz_encode, lz_template_fill, lz_render_output, lz_render_output_with_text_options } from ${JSON.stringify(new URL('../wasm/npm/init.mjs', import.meta.url).href)};
    const png = readFileSync(new URL(${JSON.stringify(new URL('../testdata/labels/amazon.png', import.meta.url).href)}));
    assert.throws(() => lz_encode(png, 8, 128, 'epl'), /1:.*expected zpl or tspl/);
    assert.throws(() => lz_encode(png, 0, 128, 'zpl'), /1:.*dpmm must be positive/);
    assert.ok(lz_encode(png, 8, 128, 'ZPL').length > 0);
    const fixtures = ${JSON.stringify(new URL('../testdata/templates/', import.meta.url).href)};
    const read = path => readFileSync(new URL(path, fixtures));
    const request = {
      language: 'dpl', values: JSON.parse(read('second.json')),
      template_base64: read('printers/shipping.tpl.dpl').toString('base64'),
    };
    const job = lz_template_fill(new TextEncoder().encode(JSON.stringify(request)));
    assert.deepEqual(Buffer.from(job), read('printers/second.dpl'));
    const args = [Buffer.from('^XA^CI28^FO10,10^A0N,32,32^FDΩЖ^FS^XZ'), 20, 10, 8, false, false, 'zpl', 'raster', 1, false];
    const render = options => lz_render_output_with_text_options(...args, options);
    const original = lz_render_output(...args);
    assert.deepEqual(render({}), original);
    const unicode = {textMode:'unicode', locale:'ja', strictGlyphs:true};
    const embedded = render(unicode);
    const fonts = new FontRegistry();
    const other = new FontRegistry();
    const mono = readFileSync(new URL(${JSON.stringify(new URL('../src/assets/fonts/DejaVuSansMono.ttf', import.meta.url).href)}));
    const bold = readFileSync(new URL(${JSON.stringify(new URL('../src/assets/fonts/DejaVuSansMonoBold.ttf', import.meta.url).href)}));
    const family = new FontRegistry();
    for (const bad of ['unknown', '', null, 1]) {
      assert.throws(() => family.registerFamilyBytes(bad, 'jp', mono, []), /1:/);
    }
    assert.throws(() => family.registerFamilyBytes('cjk', 'sc', bold, ['zh_CN']), /1:/);
    family.registerFamilyBytes('cjk', 'sc', bold, ['zh-CN']);
    const printer = {fonts:family};
    assert.throws(() => render(printer), /1:fonts require Unicode mode/);
    family.registerFamilyBytes('cjk', 'jp', mono, []);
    family.registerFamilyBytes('sans', 'latin', mono, []);
    family.registerFamilyBytes('arabic', 'arabic', bold, []);
    assert.throws(() => family.registerBytes('sc', mono, []), /1:/);
    const auto = {textMode:'unicode', strictGlyphs:true, fonts:family};
    const simplified = {...auto, locale:'zh-CN'};
    const alias = (id, options) => lz_render_output_with_text_options(
      Buffer.from('^XA^CI28^FO10,10^A' + id + 'N,32,32^FDΩЖ^FS^XZ'), ...args.slice(1), options);
    // With identical outlines, each alias should produce the same source dots.
    assert.notDeepEqual(alias('J', auto), alias('J', simplified));
    assert.deepEqual(alias('N', simplified), alias('J', auto));
    assert.deepEqual(alias('L', auto), alias('J', simplified));
    assert.deepEqual(render(simplified), embedded);
    for (const id of ['N', 'J', 'L']) {
      assert.deepEqual(alias(id, printer), alias(id, auto));
    }
    family.registerBytes('general', bold, []);
    assert.deepEqual(render(printer), original);
    assert.throws(() => render({...printer, locale:'zh-CN'}), /1:/);
    assert.throws(() => render({...printer, strictGlyphs:true}), /1:/);
    family.free();
    assert.throws(() => fonts.registerBytes('invalid', new Uint8Array([1]), []), /1:/);
    assert.throws(() => fonts.registerBytes('invalid', mono, ['ja_JP']), /1:/);
    const tags = ['ja', 'ko'];
    const japanese = {...unicode, fonts};
    const greek = {...unicode, fonts, locale:'el'};
    fonts.registerBytes('regular', mono, tags);
    const regular = render(japanese);
    assert.deepEqual(render(greek), embedded);
    assert.deepEqual(render({...unicode, fonts:other}), embedded);
    tags[0] = 'el';
    mono.fill(0);
    fonts.registerBytes('bold', bold, ['ja', 'el']);
    other.registerBytes('regular', bold, ['ja']);
    assert.throws(() => fonts.registerBytes('regular', bold, []), /1:/);
    const alternate = render({...unicode, fonts:other});
    assert.deepEqual(render(japanese), regular);
    assert.notDeepEqual(regular, embedded);
    assert.notDeepEqual(regular, alternate);
    assert.deepEqual(render({...unicode, fonts, locale:'ja-JP'}), regular);
    assert.deepEqual(render(greek), alternate);
    assert.deepEqual(render({...unicode, fonts, locale:'en'}), embedded);
    assert.deepEqual(render(unicode), embedded);
    assert.deepEqual(render({textMode:'printer'}), original);
    for (const invalid of [true, {fonts}, {...unicode, fonts:{}}, {...unicode, strictGlyphs:'true'}, {locale:'ja'}]) {
      assert.throws(() => render(invalid), /1:/);
    }
    fonts.free();
    assert.throws(() => render(japanese), /1:/);
    assert.deepEqual(render({...unicode, fonts:other}), alternate);
    other.free();
  `]);
});

test('Worker uses antialiased PNG previews by default and supports explicit black and white', async () => {
  const source = Buffer.from('^XA^FO5,6^A0N,36,36^FDAb8^FS^XZ');
  const convert = query => worker.fetch(new Request('https://example.com/convert?width=20&height=10&' + query, {
    method: 'POST', headers: { 'content-type': 'application/zpl' }, body: source,
  }), {});
  for (const mode of ['raster', 'vector']) {
    const render = async query => {
      const response = await convert('mode=' + mode + query);
      assert.equal(response.status, 200);
      return new Uint8Array(await response.arrayBuffer());
    };
    const preview = await render('');
    const binary = await render('&antialias=false');
    assert.deepEqual(preview, await render('&output=png&antialias=true'));
    assert.deepEqual(preview, glue.lz_render_output(source, 20, 10, 8, true, false, 'zpl', mode, 1, false));
    assert.deepEqual(binary, glue.lz_render_output(source, 20, 10, 8, false, false, 'zpl', mode, 1, false));
    assert.notDeepEqual(binary, preview);
  }
  for (const query of ['antialias=', 'antialias=1', 'antialias=yes', 'antialias=false&antialias=true']) {
    assert.equal((await convert(query)).status, 400, query);
  }
});

test('raw UTF-8 font J draws Chinese without enabling Unicode fallback', async () => {
  const source = '^XA\n^CI28\n^FO20,20^AJN,36,36\n^FD商品：保温杯^FS\n^XZ';
  const response = await worker.fetch(new Request('https://example.com/convert?width=60&height=25', {
    method: 'POST', headers: { 'content-type': 'application/zpl' }, body: source,
  }), {});
  assert.equal(response.status, 200);
  const png = new Uint8Array(await response.arrayBuffer());
  const bitmap = new TextDecoder().decode(glue.lz_encode(png, 8, 128, 'zpl'));
  assert.match(bitmap.split('^GFA,')[1].split('^FS')[0].split(',')[3], /[1-9A-F]/);
});

test('Worker supports Unicode and keeps subsequent printer defaults unchanged', async () => {
  const source = '^XA^CI28^FO10,10^A0N,32,32^FD中文^FS^XZ';
  const convert = (query, body = source) => worker.fetch(new Request(`https://example.com/convert?width=20&height=10&${query}`, {
    method: 'POST', headers: { 'content-type': 'application/zpl' }, body,
  }), {});
  for (const mode of ['raster', 'vector']) {
    const render = async parameter => {
      const response = await convert(`mode=${mode}&${parameter}`);
      assert.equal(response.status, 200);
      return new Uint8Array(await response.arrayBuffer());
    };
    const enabled = await render('text_mode=unicode&locale=ja&strict_glyphs=true');
    const original = await render('');
    assert.deepEqual(await render('text_mode=printer'), original);
    assert.deepEqual(await render('text_mode=unicode&font_path=/ignored.ttf&font_config=untrusted.json'), enabled);
    // Read the actual rendered ink via the same public raster encoder as /encode.
    const bitmap = png => new TextDecoder().decode(glue.lz_encode(png, 8, 128, 'zpl'))
      .split('^GFA,')[1].split('^FS')[0].split(',')[3];
    assert.match(bitmap(enabled), /[1-9A-F]/, mode);
    assert.doesNotMatch(bitmap(original), /[1-9A-F]/, mode);
  }
  for (const query of ['text_mode=', 'text_mode=auto', 'text_mode=printer&text_mode=unicode',
    'text_mode=unicode&locale=', 'text_mode=unicode&locale=ja_JP', 'text_mode=unicode&locale=ja&locale=ko',
    'locale=ja', 'strict_glyphs=true', 'strict_glyphs=1', 'strict_glyphs=', 'strict_glyphs=TRUE',
    'text_mode=unicode&strict_glyphs=false&strict_glyphs=true']) {
    assert.equal((await convert(query)).status, 400, query);
  }
  // The Worker shares this WASM instance with a direct SDK caller. Passing
  // an SDK registry must never change the Worker's built-in faces.
  const greek = source.replace('中文', 'ΩЖ');
  const query = 'text_mode=unicode&locale=ja&strict_glyphs=true';
  const preview = async () => new Uint8Array(await (await convert(query, greek)).arrayBuffer());
  const before = await preview();
  const fonts = new glue.FontRegistry();
  try {
    fonts.registerBytes('mono', readFileSync(new URL('../src/assets/fonts/DejaVuSansMono.ttf', import.meta.url)), ['ja']);
    const custom = glue.lz_render_output_with_text_options(
      Buffer.from(greek), 20, 10, 8, true, false, 'zpl', 'raster', 1, false,
      { textMode: 'unicode', locale: 'ja', strictGlyphs: true, fonts },
    );
    assert.notDeepEqual(custom, before);
    assert.deepEqual(await preview(), before);
  } finally {
    fonts.free();
  }
  for (const output of ['output=png', 'output=pdf&mode=vector']) {
    const missing = source.replace('中文', '𠀀');
    const response = await convert(output + '&text_mode=unicode&strict_glyphs=true', missing);
    assert.equal(response.status, 400);
    assert.match(await response.text(), /20000/i);
    assert.equal((await convert(output + '&text_mode=unicode', missing)).status, 200);
  }
});

test('vector output uses shared geometry without changing source resolution', async () => {
  const source = '^XA^FO20,20^A0N,30,20^FDPage One^FS^XZ^XA^FDPage Two^FS^XZ';
  const convert = query => worker.fetch(new Request(`https://example.com/convert?${query}`, {
    method: 'POST', headers: { 'content-type': 'application/zpl' }, body: source,
  }), {});
  const response = await convert('mode=vector&scale=3&width=40&height=30');
  assert.equal(response.status, 200);
  const png = new DataView(await response.arrayBuffer());
  assert.equal(png.getUint32(16), 960);
  assert.equal(png.getUint32(20), 720);
  const pdf = await convert('mode=vector&output=pdf&pages=all');
  assert.equal(pdf.status, 200);
  assert.equal(pdf.headers.get('content-type'), 'application/pdf');
  assert.equal((await pdf.text()).slice(0, 4), '%PDF');
  for (const query of ['mode=bogus', 'mode=vector&scale=0', 'mode=vector&scale=NaN', 'mode=vector&scale=10000',
    'mode=vector&output=pdf&scale=2', 'mode=raster&scale=2', 'pages=all', 'mode=vector&pages=all',
    'mode=vector&width=inf', 'mode=vector&dpmm=0', 'output=svg', 'pages=last', 'scale=2&scale=3', 'scale=3junk']) {
    assert.equal((await convert(query)).status, 400, query);
  }
  assert.throws(() => glue.lz_render_output(new TextEncoder().encode(source), 40, 30, 8, false, false, 'bogus', 'vector', 1, false), /1:unknown/);
});

test('EPL paper declarations do not change the Worker conversion canvas', async () => {
  const body = 'N\nq384\nQ256,24\nLO16,16,80,24\nP1\n';
  for (const mode of ['raster', 'vector']) {
    for (const [dimensions, width, height] of [
      ['', 816, 1216],
      ['&width=60', 480, 1216],
      ['&height=40', 816, 320],
      ['&width=60&height=40', 480, 320],
    ]) {
      const url = 'https://example.com/convert?mode=' + mode + dimensions;
      const response = await worker.fetch(new Request(url, {
        method: 'POST', headers: { 'content-type': 'application/epl' }, body,
      }), {});
      assert.equal(response.status, 200, url);
      const png = new DataView(await response.arrayBuffer());
      assert.deepEqual([png.getUint32(16), png.getUint32(20)], [width, height], url);
    }
  }
});

test('EPL origins preserve the three legacy jobs and make centering explicit', async () => {
  const matrix = JSON.parse(readFileSync(new URL('../testdata/quality/conversions.json', import.meta.url)));
  const request = (body, query) => worker.fetch(new Request('https://example.com/convert?' + query, {
    method: 'POST', headers: {'content-type': 'application/epl'}, body,
  }), {});
  const render = async (body, query) => {
    const result = await request(body, query);
    assert.equal(result.status, 200, query);
    return Buffer.from(await result.arrayBuffer());
  };
  for (const {query, size} of matrix.pixels) {
    const plain = matrix.jobs[2];
    const legacy = await render(plain, query);
    assert.deepEqual([legacy.readUInt32BE(16), legacy.readUInt32BE(20)], size);
    const center = await render(plain.replace('LO10,', 'LO' + (10 + (size[0] - 384) / 2) + ','), query);
    assert.ok(!legacy.equals(center));
    for (const body of matrix.jobs) {
      assert.ok(legacy.equals(await render(body, query)));
      const expected = body === plain ? legacy : center;
      assert.ok(expected.equals(await render(body, query + '&epl_origin=centered')));
    }
  }
  for (const query of ['epl_origin=', 'epl_origin=guess', 'epl_origin=legacy&epl_origin=centered']) {
    assert.equal((await request(matrix.jobs[0], query)).status, 400);
  }
});

test('ZPL numbered fields use command order only on request', async () => {
  const job = '^XA^FO15,19^A0N,32,26^FN7^FS^FN7^FDEAST^FS^FN7^FDWEST^FS^XZ';
  const request = (body, query) => worker.fetch(new Request('https://example.com/convert?width=36&height=12&' + query, {
    method: 'POST', headers: {'content-type': 'application/zpl'}, body,
  }), {});
  const render = async (body, query) => {
    const response = await request(body, query);
    assert.equal(response.status, 200, query);
    return Buffer.from(await response.arrayBuffer());
  };
  for (const mode of ['mode=raster', 'mode=vector']) {
    const native = await render('^XA^FO15,19^A0N,32,26^FDWEST^FS^XZ', mode);
    const visible = await render('^XA^FO15,19^A0N,32,26^FDEAST^FS^FDWEST^FS^XZ', mode);
    assert.ok(!native.equals(visible));
    assert.ok(visible.equals(await render(job, mode + '&zpl_fields=labelary')));
    assert.ok(native.equals(await render(job, mode)));
    assert.ok(native.equals(await render(job, mode + '&zpl_fields=printer')));
  }
  for (const query of ['zpl_fields=', 'zpl_fields=guess', 'zpl_fields=printer&zpl_fields=labelary']) {
    assert.equal((await request(job, query)).status, 400, query);
  }
});

test('vector Worker respects declared sizes and raster Worker keeps its default canvas', async () => {
  const source = 'SIZE 40 mm,30 mm\nDIRECTION 1\nCLS\nTEXT 10,10,"1",0,1,1,"Sized"\nPRINT 1\n';
  for (const [query, contentType, width, height] of [
    ['mode=vector', 'application/tspl', 320, 240],
    ['mode=VECTOR', 'application/octet-stream', 320, 240],
    ['mode=vector&width=50&height=60', 'application/tspl', 400, 480],
    ['mode=raster', 'application/tspl', 816, 1216],
  ]) {
    const response = await worker.fetch(new Request(`https://example.com/convert?${query}`, {
      method: 'POST', headers: { 'content-type': contentType }, body: source,
    }), {});
    assert.equal(response.status, 200, query);
    const png = new DataView(await response.arrayBuffer());
    assert.equal(png.getUint32(16), width, query);
    assert.equal(png.getUint32(20), height, query);
  }
});
