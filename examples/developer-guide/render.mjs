import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { lz_template_fill, lz_render_lang } from '@goodboy008/labelize-wasm/init';

const language = process.argv[2] ?? 'zpl';
if (!['zpl', 'tspl', 'epl', 'cpcl', 'dpl'].includes(language)) {
  throw new Error('Unknown printer language');
}
const input = language === 'zpl' ? '.' : 'templates';
const dir = 'out/wasm/' + language;
mkdirSync(dir, { recursive: true });
const template = readFileSync(input + '/shipping.tpl.' + language);
const template_base64 = template.toString('base64');

for (const name of ['order', 'next']) {
  const values = JSON.parse(readFileSync(name + '.json', 'utf8'));
  const request = { language, template_base64, values };
  const bytes = new TextEncoder().encode(JSON.stringify(request));
  const job = lz_template_fill(bytes);
  const png = lz_render_lang(job, 100, 50, 8, true, false, language);
  writeFileSync(dir + '/' + name + '.' + language, job);
  writeFileSync(dir + '/' + name + '.png', png);
  console.log(name, job.length, 'bytes', png.length, 'PNG bytes');
}
