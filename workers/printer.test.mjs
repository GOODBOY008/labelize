import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

// Exercise the actual network printer page without starting its polling loop.
function render(label) {
  const html = readFileSync(new URL('../src/printer.html', import.meta.url), 'utf8');
  const script = /<script>([\s\S]+?)<\/script>/.exec(html)[1];
  const createElement = (tag) => ({
    tag, children: [],
    append(...nodes) { this.children.push(...nodes); },
    addEventListener() {},
  });
  const document = { hidden: true, getElementById: createElement, createElement };
  return runInNewContext(script + '\ncard(label)', {
    label: { id: 1, job: 1, received_at: 0, language: 'epl', ...label },
    document, setTimeout() {},
  });
}

test('print quality stays visible beside layout details, even for an informational page', () => {
  for (const warning of [0, 1]) {
    const message = warning ? 'Clipped graphic' : 'Media size difference';
    const risk = 'Artwork changed a printed barcode. It may not scan.';
    const node = render({
      analysis: {
        version: 2, number: 1, summary: { affected_pages: 1, warnings: warning, info: 1 - warning },
        findings: [{ message }],
      },
      warnings: warning ? [message, risk] : [risk],
      quality: { version: 1, damaged_barcodes: 1 },
    });
    const visible = node.children.filter(n => n.tag === 'div').map(n => n.textContent).join(' ');
    assert.ok(visible.includes(risk));
    assert.ok(!visible.includes(message));
    const details = node.children.find(n => n.tag === 'details');
    assert.equal(details.children[1].textContent, message);
  }
});

test('other-page warnings and earlier printer responses stay readable', () => {
  for (const message of ['Another page contains a damaged barcode.', 'Media setting approximated.']) {
    const node = render({ warnings: [message] });
    assert.ok(node.children.some(n => n.tag === 'div' && n.textContent.includes(message)));
  }
});
