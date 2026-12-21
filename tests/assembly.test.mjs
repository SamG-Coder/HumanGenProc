import assert from 'node:assert/strict';
import { copyFile, mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';

// Exercise real module resolution in an isolated package, even on a machine
// that has the private Studio installed in the checkout.
async function boot(t, bindings) {
  const dir = await mkdtemp(join(tmpdir(), 'studio shell '));
  t.after(() => rm(dir, { recursive: true, force: true }));
  await copyFile(new URL('../apps/web/assembly.js', import.meta.url), join(dir, 'assembly.js'));
  await writeFile(join(dir, 'package.json'), '{"type":"module"}');
  if (bindings) {
    await mkdir(join(dir, 'pkg'));
    await writeFile(join(dir, 'pkg', 'human_host.js'), bindings);
  }
  const elements = { studio: {hidden: true}, loading: {hidden: false}, progress: {}, entryStatus: {} };
  globalThis.document = { getElementById: id => elements[id] };
  t.after(() => { delete globalThis.document; });
  const errors = t.mock.method(console, 'error', () => {});
  await import(pathToFileURL(join(dir, 'assembly.js')));
  return { elements, count: errors.mock.callCount() };
}

test('the editor starts after the WASM loader resolves', async t => {
  const { elements, count } = await boot(t, [
    'let ready = false;',
    'export default async function init() { await Promise.resolve(); ready = true; }',
    'export function start_studio() { document.getElementById("studio").hidden = !ready; }',
  ].join('\n'));
  assert.equal(count, 0);
  assert.equal(elements.studio.hidden, false);
});

for (const [reason, bindings] of [
  ['missing generated module', null],
  ['failed WASM load', 'export default async function init() { throw Error("test"); }'],
  ['failed startup', 'export default function init() {} export function start_studio() {' +
    'document.getElementById("studio").hidden = false; throw Error("test"); }'],
]) {
  test(reason + ' shows recovery steps and hides the editor', async t => {
    const { elements, count } = await boot(t, bindings);
    assert.equal(count, 1);
    assert.equal(elements.studio.hidden, true);
    assert.equal(elements.loading.hidden, false);
    assert.equal(elements.progress.hidden, true);
    assert.equal(elements.entryStatus.className, 'error');
    assert.match(elements.entryStatus.textContent, /human-studio-server/);
  });
}
