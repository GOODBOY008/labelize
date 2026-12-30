import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext, Script } from 'node:vm';
import test from 'node:test';

// Execute the shipped upload handler and parameter builder with browser APIs
// supplied by a small DOM harness. No copy of the conversion logic lives here.
const source = readFileSync(new URL('../src/playground.rs', import.meta.url), 'utf8')
  .replace(/"##,\s*((?:include_str!\("[^"]+"\),\s*)+)r##"/g, (_, includes) =>
    [...includes.matchAll(/include_str!\("([^"]+)"\)/g)].map(([, path]) => readFileSync(new URL('../src/' + path, import.meta.url), 'utf8')).join(''));
const upload = source.slice(source.indexOf('  /* ── Image → Code'), source.indexOf('  fileInput.addEventListener("change"'));
const params = source.slice(source.indexOf('  var SIZE_PRESETS ='), source.indexOf('  function buildUrl('));
const textSettings = source.slice(source.indexOf('  restoreTextSettings(store.get('), source.indexOf('  outputMode.addEventListener('));
const build = source.slice(source.indexOf('  function buildUrl('), source.indexOf('  /* ── Zoom '));

test('saved, system and manually selected themes stay synchronized with Tabler', () => {
  const prepaint = /<script>\s*\/\* Apply the saved[\s\S]*?<\/script>/.exec(source)[0]
    .replace(/^<script>|<\/script>$/g, '');
  const runtime = source.slice(source.indexOf('  /* ── Theme ── */'), source.indexOf('  /* ── Settings ── */'));
  for (const initial of [null, 'light', 'dark']) {
    let saved = initial, systemListener, click;
    const attributes = {};
    const root = { setAttribute: (name, value) => attributes[name] = value, getAttribute: name => attributes[name] };
    const media = { matches: true, addEventListener: (_, listener) => systemListener = listener };
    const context = {
      document: { documentElement: root }, window: { matchMedia: () => media },
      localStorage: { getItem: () => saved },
      store: { get: () => saved, set: (_, value) => saved = value },
      themeBtn: { addEventListener: (_, listener) => click = listener },
    };
    runInNewContext(prepaint + runtime, context);
    assert.equal(attributes['data-theme'], initial || 'light');
    assert.equal(attributes['data-bs-theme'], initial || 'light');
    media.matches = false;
    systemListener();
    assert.equal(attributes['data-theme'], initial || 'dark');
    assert.equal(attributes['data-bs-theme'], initial || 'dark');
    click();
    const manual = initial === 'light' ? 'dark' : 'light';
    assert.equal(saved, manual);
    systemListener();
    assert.equal(attributes['data-theme'], manual);
    assert.equal(attributes['data-bs-theme'], manual);
  }
});

function element(value = '') {
  return { value, style: {}, parentElement: {}, setAttribute(name, value) { this[name] = value; }, disabled: false, listeners: {}, addEventListener(name, fn) { this.listeners[name] = fn; }, click() {}, focus() {}, remove() {} };
}
function harness({ width = 813, height = 1626, lang = 'zpl', dpmm = 8, fetch, readError = false } = {}) {
  const button = element(), fileInput = element();
  const revoked = [], downloads = [], calls = [];
  const context = {
    fmtSel: element(lang), dpmmSel: element(String(dpmm)), widthInput: element('101.6'), heightInput: element('152.4'), sizeUnit: element('mm'),
    outputMode: element('raster'), outputScale: element('1'), allPdfPages: { checked: false },
    sizePreset: element('4x6'), input: element('existing code'), aaChk: { ...element(), checked: false },
    textMode: element('printer'), zplFields: element('printer'), textLocale: element(), customLocale: element(), localeError: element(),
    strictGlyphs: { ...element(), checked: false }, store: new Map(),
    fmtUserTouched: true, autoLoaded: null,
    document: { getElementById: id => id === 'img2code-btn' ? button : fileInput,
      body: { appendChild() {} }, createElement() { const a = element(); a.click = () => downloads.push(a); return a; } },
    URL: { createObjectURL: () => `blob:${calls.length}`, revokeObjectURL: url => revoked.push(url) },
    Image: class { naturalWidth = width; naturalHeight = height; set src(value) { queueMicrotask(() => readError ? this.onerror() : this.onload()); } },
    fetch: async (url, options) => { calls.push({ url, options }); return fetch ? fetch(url, options) : new Response('^XA^GFA^XZ'); },
    setTimeout: fn => fn(), setStatus() {}, showToast() {}, t: key => key, fmt: (text, values) => text + values.msg,
    updateCompareState() {}, updateCaret() {}, scheduleCheck() {}, scheduleAutoRender() {}, render() { context.rendered = true; },
  };
  runInNewContext(params + upload, context);
  fileInput.files = [Object.assign(new Blob(['image']), { name: 'image.png' })];
  return { context, button, calls, revoked, downloads, change: () => fileInput.listeners.change.call(fileInput) };
}

test('image uploads preserve exact dimensions, including small and large images', async () => {
  for (const [width, height, dpmm] of [[13, 7, 8], [813, 1626, 8], [3500, 800, 24]]) {
    const h = harness({ width, height, dpmm });
    await h.change();
    const p = h.context.getParams();
    assert.ok(Math.abs(p.w_mm * dpmm - width) < 1e-9);
    assert.ok(Math.abs(p.h_mm * dpmm - height) < 1e-9);
    assert.equal(h.context.sizePreset.value, 'custom');
    assert.equal(h.context.input.value, '^XA^GFA^XZ');
    assert.ok(h.context.rendered);
    assert.equal(h.button.disabled, false);
    assert.equal(h.revoked.length, 1);
  }
});

test('pending upload uses the captured resolution and prevents duplicate uploads', async () => {
  let finish;
  const h = harness({ fetch: () => new Promise(resolve => { finish = resolve; }) });
  const pending = h.change();
  while (!finish) await new Promise(resolve => queueMicrotask(resolve));
  h.context.dpmmSel.value = '24';
  await h.change();
  assert.equal(h.calls.length, 1);
  finish(new Response('^XA^GFA^XZ'));
  await pending;
  assert.equal(h.context.dpmmSel.value, '8');
  assert.equal(h.context.getParams().dpmm, 8);
});

test('failed image read or API response preserves the existing editor and unlocks upload', async () => {
  for (const options of [{ readError: true }, { fetch: () => new Response('bad image', { status: 400 }) }]) {
    const h = harness(options);
    await h.change();
    assert.equal(h.context.input.value, 'existing code');
    assert.equal(h.context.widthInput.value, '101.6');
    assert.equal(h.button.disabled, false);
    assert.equal(h.revoked.length, 1);
    assert.equal(h.context.rendered, undefined);
  }
});

test('TSPL downloads binary output without changing the editor', async () => {
  const h = harness({ lang: 'tspl', fetch: () => new Response(new Uint8Array([0, 255, 13, 10])) });
  await h.change();
  assert.equal(h.downloads.length, 1);
  assert.equal(h.downloads[0].download, 'image.tspl');
  assert.equal(h.context.input.value, 'existing code');
  assert.equal(h.button.disabled, false);
  assert.equal(h.revoked.length, 1);
});


test('switching display units after upload preserves exact pixel dimensions', async () => {
  const h = harness({ width: 205, height: 137, dpmm: 12 });
  await h.change();
  for (const unit of ['in', 'mm', 'in', 'mm']) {
    h.context.sizeUnit.value = unit;
    h.context.sizeUnit.listeners.change.call(h.context.sizeUnit);
    const p = h.context.getParams();
    assert.ok(Math.abs(p.w_mm * 12 - 205) < 1e-9);
    assert.ok(Math.abs(p.h_mm * 12 - 137) < 1e-9);
  }
});

test('merged playground markup has unique IDs and a visible upload entry point', () => {
  const html = source.slice(source.indexOf('<!DOCTYPE html>'), source.indexOf('</html>'));
  const ids = [...html.matchAll(/\bid="([^"]+)"/g)].map(match => match[1]);
  assert.equal(new Set(ids).size, ids.length, 'duplicate controls after merge');
  for (const id of ['img-input', 'img2code-btn', 'label-width', 'label-height', 'size-unit', 'text-mode', 'text-locale', 'custom-locale', 'strict-glyphs']) {
    assert.ok(ids.includes(id), `missing ${id}`);
  }
  for (const [, attributes, script] of html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/g)) {
    if (!attributes.includes('application/ld+json') && !attributes.includes('application/json')) new Script(script);
  }
});

test('Playground search and social metadata match the visible printer FAQs', () => {
  const title = /<title>([^<]+)<\/title>/.exec(source)[1];
  const description = /<meta name="description" content="([^"]+)">/.exec(source)[1];
  assert.match(title, /ZPL Viewer.*Zebra Printers/i);
  assert.match(description, /Zebra printer.*PNG.*PDF/);
  for (const [attribute, network] of [['property', 'og'], ['name', 'twitter']]) {
    assert.ok(source.includes(`<meta ${attribute}="${network}:title" content="${title}">`));
    assert.ok(source.includes(`<meta ${attribute}="${network}:description" content="${description}">`));
  }

  const graph = JSON.parse(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/.exec(source)[1])['@graph'];
  assert.equal(graph.find(node => node['@type'] === 'WebApplication').description, description);
  const faq = graph.find(node => node['@type'] === 'FAQPage').mainEntity;
  const visible = [...source.matchAll(/<d[td] data-i18n(?:-html)?="(about\.[qa]\d+)">(.*?)<\/d[td]>/g)];
  const plain = text => text.replaceAll('<br>', ' ').replace(/<[^>]+>/g, '');
  assert.deepEqual(faq.flatMap(q => [q.name, q.acceptedAnswer.text]), visible.map(([, , text]) => plain(text)));

  const messages = source.slice(source.indexOf('  var I18N ='), source.indexOf('  function fmt('));
  const apply = source.slice(source.indexOf('  function applyI18n()'), source.indexOf('  langSel.addEventListener("change"'));
  const context = { store: { get: () => 'en' } };
  runInNewContext(messages, context);
  for (const [, key, text] of visible) {
    assert.equal(context.I18N.en[key], text);
    assert.ok(context.I18N.zh[key], `missing Chinese FAQ translation for ${key}`);
  }
  for (const locale of ['en', 'zh']) {
    const answers = visible.map(([, key]) => context.I18N[locale][key]).join(' ');
    for (const term of ['Zebra', 'TSC', 'Eltron', "Datamax-O'Neil", 'ZPL', 'EPL', 'TSPL', 'CPCL', 'DPL',
      '^XA^CI28^FO20,20^AJN,36,36^FD商品：保温杯^FS^XZ']) assert.ok(answers.includes(term), term);
  }
  assert.match(context.I18N.zh['about.q3'], /斑马打印机.*ZPL/);
  assert.match(context.I18N.zh['about.q4'], /中文标签/);

  Object.assign(context, {
    document: { documentElement: {}, getElementById: () => null, querySelectorAll: () => [] },
    updateCompareState() {}, updateCaret() {}, applyZoom() {},
  });
  runInNewContext(apply, context);
  context.lang = 'zh';
  context.applyI18n();
  assert.match(context.document.title, /斑马打印机.*ZPL/);
  context.lang = 'en';
  context.applyI18n();
  assert.equal(context.document.title, title);
});

test('output controls keep source dpmm and omit PNG scaling from PDF requests', () => {
  const h = harness();
  runInNewContext(build, h.context);
  h.context.outputMode.value = 'vector';
  h.context.outputScale.value = '3';
  h.context.allPdfPages.checked = true;
  const p = h.context.getParams();
  assert.equal(p.dpmm, 8);
  assert.match(h.context.buildUrl(p, null), /mode=vector&scale=3/);
  assert.match(h.context.buildUrl(p, 'pdf'), /mode=vector&pages=all/);
  assert.doesNotMatch(h.context.buildUrl(p, 'pdf'), /scale=/);
  h.context.outputMode.value = 'raster';
  assert.equal(h.context.getParams().scale, 1);
  assert.equal(h.context.getParams().allPages, false);
});

test('PNG smoothing defaults on, persists when disabled and follows explicit share settings', () => {
  const { context } = harness();
  Object.assign(context, {
    TextEncoder, TextDecoder, btoa, atob, vectorEnabled: true,
    shareBtn: element(), location: {},
    history: { replaceState(_, __, hash) { context.location.hash = hash; } },
    navigator: { clipboard: { writeText: async () => {} } },
  });
  const quality = source.slice(source.indexOf('  aaChk.checked = store.get('), source.indexOf('  restoreTextSettings(store.get('));
  const share = source.slice(source.indexOf('  /* ── Share permalink'), source.indexOf('  /* ── Samples'));
  runInNewContext(quality + build + share, context);
  const query = output => new URL(context.buildUrl(context.getParams(), output), 'https://example.com').searchParams;
  assert.equal(context.aaChk.checked, true);
  assert.equal(query().get('antialias'), 'true');
  assert.equal(query('pdf').has('antialias'), false);
  context.shareBtn.listeners.click();
  const grayscale = context.location.hash;
  assert.match(grayscale, /&a=1&/);
  context.aaChk.checked = false;
  context.aaChk.listeners.change.call(context.aaChk);
  assert.equal(context.store.get('labelize-aa'), '0');
  assert.equal(context.rendered, true);
  context.shareBtn.listeners.click();
  const binary = context.location.hash;
  assert.match(binary, /&a=0&/);
  for (const mode of ['raster', 'vector']) {
    context.outputMode.value = mode;
    assert.equal(query().get('antialias'), 'false');
    assert.equal(query('pdf').has('antialias'), false);
  }
  context.location.hash = grayscale;
  assert.ok(context.loadFromHash());
  assert.equal(query().get('antialias'), 'true');
  runInNewContext(quality, context);
  assert.equal(context.aaChk.checked, false);
  context.location.hash = grayscale.replace('&a=1', '');
  assert.ok(context.loadFromHash());
  assert.equal(context.aaChk.checked, false);
  context.aaChk.checked = true;
  context.location.hash = binary;
  assert.ok(context.loadFromHash());
  assert.equal(context.aaChk.checked, false);
});

test('Unicode settings follow PNG/PDF requests and shared links, independently of UI language', () => {
  const { context } = harness();
  Object.assign(context, {
    TextEncoder, TextDecoder, btoa, atob, vectorEnabled: true,
    shareBtn: element(), location: {},
    history: { replaceState(_, __, hash) { context.location.hash = hash; } },
    navigator: { clipboard: { writeText: async () => {} } },
  });
  const share = source.slice(source.indexOf('  /* ── Share permalink'), source.indexOf('  /* ── Samples'));
  runInNewContext(textSettings + build + share, context);
  const { textMode, textLocale, customLocale, strictGlyphs, shareBtn } = context;
  const code = '^XA^FO10,10^A0,32,32^FD保温杯 電話 A12^FS^XZ';
  context.input.value = code;
  const query = output => new URL(context.buildUrl(context.getParams(), output), 'https://example.com').searchParams;
  assert.equal(textMode.value, 'printer');
  assert.equal(textLocale.parentElement.hidden, true);
  assert.equal(strictGlyphs.parentElement.hidden, true);
  shareBtn.listeners.click();
  const legacy = context.location.hash;
  assert.doesNotMatch(legacy, /text_mode|locale|strict_glyphs/);
  assert.doesNotMatch(legacy, /zpl_fields/);
  context.zplFields.value = 'labelary';
  context.zplFields.listeners.change();
  assert.equal(query().get('zpl_fields'), 'labelary');
  assert.equal(query('pdf').get('zpl_fields'), 'labelary');
  shareBtn.listeners.click();
  const comparison = context.location.hash;
  assert.match(comparison, /zpl_fields=labelary/);
  context.fmtSel.value = 'epl';
  assert.equal(query().has('zpl_fields'), false);
  context.location.hash = legacy;
  assert.equal(context.loadFromHash(), true);
  assert.equal(context.zplFields.value, 'printer');
  context.location.hash = comparison;
  assert.equal(context.loadFromHash(), true);
  assert.equal(context.zplFields.value, 'labelary');
  context.zplFields.value = 'printer';
  textMode.value = 'unicode';
  textMode.listeners.change();
  assert.equal(context.rendered, true);
  assert.equal(textLocale.parentElement.hidden, false);
  assert.equal(strictGlyphs.parentElement.hidden, false);
  assert.equal(customLocale.parentElement.hidden, true);
  assert.equal(query().get('text_mode'), 'unicode');
  assert.equal(query().has('locale'), false);
  for (const locale of ['zh-Hans', 'zh-Hant', 'zh-HK', 'ja', 'ko']) {
    textLocale.value = locale;
    textLocale.listeners.change();
    assert.equal(query().get('locale'), locale);
    context.restoreTextSettings('unicode', locale, false);
    assert.equal(textLocale.value, locale);
    assert.equal(customLocale.parentElement.hidden, true);
  }
  textLocale.value = 'custom';
  textLocale.listeners.change();
  assert.equal(customLocale.parentElement.hidden, false);
  customLocale.value = '   ';
  customLocale.listeners.input();
  assert.equal(context.localeError.hidden, false);
  assert.equal(context.getParams(), null);
  customLocale.value = 'ko-KR';
  customLocale.listeners.change();
  strictGlyphs.checked = true;
  strictGlyphs.listeners.change();
  assert.equal(context.localeError.hidden, true);
  for (const mode of ['raster', 'vector']) {
    context.outputMode.value = mode;
    for (const output of [null, 'pdf']) {
      assert.equal(query(output).get('text_mode'), 'unicode');
      assert.equal(query(output).get('locale'), 'ko-KR');
      assert.equal(query(output).get('strict_glyphs'), 'true');
    }
  }
  shareBtn.listeners.click();
  const shared = context.location.hash;
  context.location.hash = legacy;
  assert.equal(context.loadFromHash(), true);
  assert.equal(textMode.value, 'printer');
  assert.equal(strictGlyphs.checked, false);
  // A shared link must not overwrite stored settings.
  runInNewContext(textSettings, context);
  assert.equal(textMode.value, 'unicode');
  assert.equal(textLocale.value, 'custom');
  assert.equal(customLocale.value, 'ko-KR');
  assert.equal(strictGlyphs.checked, true);
  textMode.value = 'printer';
  textMode.listeners.change();
  for (const name of ['text_mode', 'locale', 'strict_glyphs']) assert.equal(query().has(name), false);
  context.location.hash = shared;
  context.input.value = '';
  assert.equal(context.loadFromHash(), true);
  assert.equal(query().get('locale'), 'ko-KR');
  assert.equal(strictGlyphs.checked, true);
  assert.equal(context.input.value, code);
});

function renderHarness(fetch) {
  const { context } = harness({ fetch });
  const view = () => ({ ...element(), classList: { add() {}, remove() {} } });
  Object.assign(context, {
    performance, AbortController, clearTimeout, autoTimer: null, browserPreview: null,
    renderController: null, pngBlobUrl: null, firstLine: text => text.split('\n')[0],
    compareSection: view(), fmt: (_, values) => values.body,
    btn: view(), loading: view(), loadingText: view(), statusSize: view(), statusTime: view(),
    dlPng: view(), previewImg: view(), emptyState: view(), errBanner: view(), dlBar: view(), zoomCtrl: view(),
  });
  const render = source.slice(source.indexOf('  function cancelPreview()'), source.indexOf('  /* ── Auto-render on typing'));
  runInNewContext(textSettings + build + render, context);
  return context;
}

const previewSource = readFileSync(new URL('../src/playground/preview.js', import.meta.url), 'utf8');
const flush = () => new Promise(resolve => setImmediate(resolve));

function previewHarness({ hosted = true, saveData = false } = {}) {
  const http = [], sent = [];
  const context = renderHarness((url, options) => {
    http.push(options.body);
    return new Response(options.body);
  });
  const worker = { postMessage: job => sent.push(job), terminate() { this.stopped = true; } };
  const Worker = class {
    constructor(url, options) {
      assert.equal(url, '/assets/preview/worker.js');
      assert.equal(options.type, 'module');
      worker.started = true;
      return worker;
    }
  };
  context.document.querySelector = () => hosted ? { content: '/assets/preview/worker.js' } : null;
  Object.assign(context, {
    Worker, window: { Worker, WebAssembly }, navigator: { connection: { saveData } },
    Response, setTimeout: fn => { worker.timeout = fn; },
  });
  runInNewContext(previewSource, context);
  context.startBrowserPreview();
  return { context, worker, sent, http, reply: data => worker.onmessage({ data }) };
}

test('native and data-saving sessions skip the download, cold renders never wait for WASM', async () => {
  for (const settings of [{ hosted: false }, { saveData: true }, {}]) {
    const { context, worker, http } = previewHarness(settings);
    assert.equal(!!worker.started, settings.hosted !== false && !settings.saveData);
    context.render();
    await flush();
    assert.deepEqual(http, ['existing code']);
    assert.equal(await context.lastPngBlob.text(), 'existing code');
  }
});

test('the local worker coalesces edits and only the newest PNG reaches the preview', async () => {
  const { context, sent, reply, http } = previewHarness();
  reply({ ready: true });
  context.textMode.value = 'unicode';
  context.textLocale.value = 'zh-CN';
  context.aaChk.checked = true;
  for (const code of ['a', 'b', 'c']) {
    context.input.value = code;
    context.render({ auto: true });
  }
  assert.deepEqual(sent.map(job => job.code), ['a']);
  assert.equal(sent[0].params.locale, 'zh-CN');
  assert.equal(sent[0].params.aa, true);
  reply({ status: 200, body: 'stale' });
  await flush();
  assert.equal(context.lastPngBlob, undefined);
  assert.deepEqual(sent.map(job => job.code), ['a', 'c']);
  reply({ status: 200, body: 'current' });
  await flush();
  assert.equal(await context.lastPngBlob.text(), 'current');
  assert.equal(context.lastPngBlob.type, 'image/png');
  context.strictGlyphs.checked = true;
  context.render({ auto: true });
  reply({ status: 400, body: 'missing glyph' });
  await flush();
  assert.equal(context.pngBlobUrl, null);
  assert.equal(context.errBanner.textContent, 'missing glyph');
  assert.deepEqual(http, []);
});

test('worker failure or timeout retries just the current edit and restores HTTP rendering', async () => {
  for (const event of ['onerror', 'timeout']) {
    const { context, worker, reply, http } = previewHarness();
    reply({ ready: true });
    context.render();
    context.input.value = 'newest';
    context.render({ auto: true });
    worker[event]();
    await flush();
    assert.deepEqual(http, ['newest']);
    assert.equal(worker.stopped, true);
    assert.equal(context.btn.disabled, false);
    assert.equal(await context.lastPngBlob.text(), 'newest');
    context.input.value = 'next';
    context.render();
    await flush();
    assert.deepEqual(http, ['newest', 'next']);
  }
});

test('IME preedit does not schedule work and a manual render cancels the pending preview', async () => {
  const { context, sent, reply } = previewHarness();
  reply({ ready: true });
  const timers = new Set();
  let checks = 0;
  Object.assign(context, {
    checkTimer: null, autoChk: { checked: true },
    setTimeout: fn => { timers.add(fn); return fn; },
    clearTimeout: fn => timers.delete(fn),
    scheduleCheck: () => { checks++; },
  });
  const auto = source.slice(source.indexOf('  var AUTO_DELAY'), source.indexOf('  autoChk.checked = store.get('));
  const edit = source.slice(source.indexOf('  function editorChanged('), source.indexOf('  input.addEventListener("keydown"'));
  runInNewContext(auto + edit, context);
  context.input.listeners.input({ isComposing: true });
  assert.equal(checks, 0);
  assert.equal(timers.size, 0);
  context.input.listeners.compositionend({});
  context.input.listeners.input({ isComposing: false });
  assert.equal(timers.size, 1);
  context.render();
  reply({ status: 200, body: 'png' });
  await flush();
  assert.equal(timers.size, 0);
  assert.equal(sent.length, 1);
});

test('changing text mode during a manual render replaces the preview and unlocks Render', async () => {
  let release;
  const pending = new Promise(resolve => { release = resolve; });
  const context = renderHarness(url => url.includes('text_mode=unicode') ? new Response('new') : pending);
  context.render();
  assert.equal(context.btn.disabled, true);
  context.textMode.value = 'unicode';
  context.textMode.listeners.change();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(context.btn.disabled, false);
  release(new Response('old'));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(await context.lastPngBlob.text(), 'new');
});

test('a strict glyph failure clears the live preview instead of leaving a stale download', async () => {
  const diagnostic = 'label 1: missing glyph for U+20000';
  const context = renderHarness(() => new Response(diagnostic, { status: 400 }));
  context.textMode.value = 'unicode';
  context.pngBlobUrl = 'blob:last-good';
  context.render({ auto: true });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(context.pngBlobUrl, 'blob:last-good');
  context.strictGlyphs.checked = true;
  context.strictGlyphs.listeners.change();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(context.pngBlobUrl, null);
  assert.equal(context.errBanner.textContent, diagnostic);
});

test('bundled documentation is self-contained, with resolvable routes and runnable examples', () => {
  const raw = /<script id="docs-data" type="application\/json">([\s\S]*?)<\/script>/.exec(source)[1];
  const pages = JSON.parse(raw);
  assert.ok(pages.length >= 20);
  assert.equal(new Set(pages.map(page => page.id)).size, pages.length);
  for (const page of pages) {
    assert.ok(page.title && page.file && page.html && page.search);
    for (const [, id, anchor] of page.html.matchAll(/href="#docs\/([^"/]+)(?:\/([^"]+))?"/g)) {
      const target = pages.find(page => page.id === id);
      assert.ok(target, `${page.id} links to missing page ${id}`);
      if (anchor) assert.ok(target.html.includes(`id="${anchor}"`), `missing ${id}/${anchor}`);
    }
  }
  const examples = pages.flatMap(page => [...page.html.matchAll(/class="doc-try" data-language="([^"]+)" data-width="([^"]+)" data-height="([^"]+)" data-dpmm="([^"]+)"/g)]);
  assert.deepEqual(examples.map(match => match[1]), ['zpl', 'epl', 'tspl', 'cpcl', 'cpcl', 'zpl']);
  const grouped = pages.find(page => page.html.includes('FONT-GROUP 0 0 0 0 3 0 6\nTEXT FG 0 32 30 Organic green tea'));
  assert.ok(grouped?.html.includes('data-language="cpcl" data-width="100" data-height="30" data-dpmm="8"'));
  const chinese = pages.find(page => page.html.includes('^XA\n^CI28\n^FO20,20^AJN,36,36\n^FD商品：保温杯^FS\n^XZ'));
  assert.ok(chinese?.html.includes('data-language="zpl" data-width="60" data-height="25" data-dpmm="8"'));
  for (const [, , width, height, dpmm] of examples) {
    assert.ok(Number(width) > 0 && Number(height) > 0);
    assert.ok([6, 8, 12, 24].includes(Number(dpmm)));
  }
  // The JSON container must not let HTML/code examples terminate its script.
  assert.ok(!raw.includes('<'));
});
