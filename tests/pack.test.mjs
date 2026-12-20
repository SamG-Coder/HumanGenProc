import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { copyFile, mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

// Exercise the production module with a tiny stand-in for the generated WASM
// bindings. No local assembly files or graphics device are needed.
const dir = await mkdtemp(join(tmpdir(), 'studio-pack-'));
after(() => rm(dir, {recursive: true, force: true}));
await mkdir(join(dir, 'pkg'));
await writeFile(join(dir, 'package.json'), '{"type":"module"}');
await writeFile(join(dir, 'pkg/human_host.js'), `
  export default async function init() {}
  export const Body = {
    keys: () => '["fat/32","motion/18"]',
    recipe: fat => JSON.stringify({fat}),
    open: (...args) => globalThis.openBody(...args),
  };
`);
await copyFile(new URL('../apps/web/pack.js', import.meta.url), join(dir, 'pack.js'));
const {loadBody, clearPack, switchPreset} = await import(pathToFileURL(join(dir, 'pack.js')));

const state = {replaceChildren() {}};
const pose = 'render_states/fat/32.bin';
const extras = ['quality_mesh/render.json', 'quality_mesh/render.bin', 'skin/attributes.bin',
  'tissue/attributes.bin', 'tissue/render.bin', 'beard/guides.bin', pose];
let calls, respond, controller, installedExtras;
const load = (key = '', seed) => loadBody(controller.signal, key, seed, () => {});
const payload = (data = 'x', length = data.length) =>
  new Response(data, {headers: {'Content-Length': String(length)}});

beforeEach(() => {
  clearPack();
  controller = new AbortController();
  calls = [];
  installedExtras = extras;
  globalThis.location = {hostname: 'localhost'};
  Object.defineProperty(globalThis, 'navigator', {value: {gpu: {}}, configurable: true});
  globalThis.document = {getElementById: id => id === 'state' ? state : 'canvas'};
  globalThis.Option = class {};
  globalThis.requestAnimationFrame = callback => callback();
  globalThis.openBody = (...args) => args;
  respond = () => payload();
  globalThis.fetch = async (url, options) => {
    assert.equal(options.cache, 'no-store');
    assert.equal(options.redirect, 'error');
    assert.equal(options.headers['X-Assembly-Intent'], 'accepted');
    assert.equal(options.signal, controller.signal);
    assert.ok(url.startsWith('./local/'));
    const name = url.slice('./local/'.length);
    calls.push(name);
    if (name === 'manifest.json') return new Response('{}', {headers: {
      'X-Assembly-States': 'fat/32', 'X-Assembly-Extras': installedExtras.join(','),
    }});
    return respond(name);
  };
});

test('one unlocked snapshot, fresh state and pose, all channels passed to Rust on every open', async () => {
  const {body: base} = await load();
  assert.deepEqual([...calls].sort(), ['manifest.json', 'data.bin', ...extras.slice(0, -1)].sort());
  calls.length = 0;
  const {body, recipe} = await load('', 32);
  assert.equal(recipe.fat, 32);
  assert.equal(state.value, 'fat/32');
  assert.equal(body[3], 'fat/32');
  for (const i of [2, 6, 8, 9, 10, 11]) {
    assert.equal(body[i], base[i]);
    assert.equal(body[i][0], 120);
  }
  for (const i of [4, 7]) {
    assert.equal(base[i].length, 0);
    assert.equal(body[i].length, 1);
  }
  await load('fat/32');
  await load('', 12);
  assert.deepEqual(calls, ['fat/32.bin', pose, 'fat/32.bin', pose]);
  await assert.rejects(load('motion/18'), /Unknown Blender state/);
  location.hostname = 'example.com';
  await assert.rejects(load(), /loopback only/);
  location.hostname = 'localhost';
  clearPack();
  assert.notEqual((await load()).body[2], base[2]);
});

test('a transient fetch failure and dropped stream retry only the failed file', async () => {
  let attempts = 0;
  respond = name => {
    if (name !== 'quality_mesh/render.bin') return payload();
    if (++attempts === 1) throw new TypeError('Failed to fetch');
    if (attempts === 2) return payload(new ReadableStream({
      start(stream) { stream.error(new TypeError('connection lost')); },
    }), 1);
    return payload('z');
  };
  assert.equal((await load()).body[6][0], 122);
  assert.equal(attempts, 3);
  assert.equal(calls.filter(name => name === 'data.bin').length, 1);
});

test('retries are bounded, cancellation stops retry and invalid streams fail immediately', async () => {
  respond = () => new Response(null, {status: 503});
  await assert.rejects(load(), /temporarily unavailable/);
  assert.equal(calls.length, 4);
  for (const [response, reason] of [
    [new Response(null, {status: 403}), /Local assembly unavailable/],
    [payload('x', 512 * 1024 ** 2 + 1), /Invalid/],
    [payload('x', 2), /Incomplete/],
    [payload('xx', 1), /Oversized/],
  ]) {
    calls.length = 0;
    respond = () => response;
    await assert.rejects(load(), reason);
    assert.deepEqual(calls, ['manifest.json', 'data.bin']);
  }
  calls.length = 0;
  respond = () => { controller.abort(); throw new TypeError('Failed to fetch'); };
  await assert.rejects(load(), {name: 'AbortError'});
  assert.deepEqual(calls, ['manifest.json', 'data.bin']);
});

test('failed verification and lock during open never populate the snapshot', async () => {
  globalThis.openBody = () => { throw new Error('bad topology'); };
  await assert.rejects(load(), /bad topology/);
  globalThis.openBody = () => { controller.abort(); clearPack(); };
  await load();
  controller = new AbortController();
  globalThis.openBody = () => ({});
  await load();
  assert.equal(calls.filter(name => name === 'manifest.json').length, 3);
});

test('viewport omits full surfaces and poses even after upgrading the shared pack', async () => {
  const viewport = () => loadBody(controller.signal, '', 32, () => {}, 'viewport');
  const initial = (await viewport()).body;
  assert.deepEqual(calls, ['manifest.json', 'data.bin', 'skin/attributes.bin', 'tissue/attributes.bin',
    'beard/guides.bin', 'fat/32.bin']);
  calls.length = 0;
  const full = (await load('', 32)).body;
  assert.deepEqual(calls, ['quality_mesh/render.json', 'quality_mesh/render.bin',
    'tissue/render.bin', 'fat/32.bin', pose]);
  assert.equal(full[12], false);
  calls.length = 0;
  for (const body of [initial, (await viewport()).body]) {
    assert.equal(body[12], true);
    assert.equal(body[2], full[2]);
    assert.equal(body[5], '');
    for (const i of [6, 7, 10]) assert.equal(body[i].length, 0);
  }
  assert.equal((await load()).body[6], full[6]);
  assert.deepEqual(calls, ['fat/32.bin']);
  await assert.rejects(loadBody(controller.signal, '', 12, () => {}, 'auto'), /Unknown assembly detail/);
});

test('incomplete full detail never selects viewport automatically', async () => {
  installedExtras = extras.filter(name => name !== 'tissue/render.bin');
  await assert.rejects(load(), /Missing full render detail/);
  installedExtras = extras;
  assert.equal((await load()).body[12], false);
});

test('warm compositions fetch only the pinned delta and never recreate the host', async () => {
  await load();
  calls.length = 0;
  const updates = [];
  const host = {
    constructor: {recipe: fat => JSON.stringify({fat})},
    preset: (key, bytes) => updates.push([key, bytes.length]),
  };
  const swap = (key, seed) => switchPreset(host, controller.signal, key, seed);
  const result = await swap('', 32);
  assert.equal(result.body, host);
  assert.equal(state.value, 'fat/32');
  assert.equal(result.recipe.fat, 32);
  await swap('', null);
  assert.equal(state.value, '');
  await assert.rejects(swap('motion/18'), /Unknown composition/);
  await assert.rejects(swap('fat/31'), /Unknown composition/);
  assert.deepEqual(calls, ['fat/32.bin']);
  respond = () => {
    controller.abort();
    return payload();
  };
  await assert.rejects(swap('fat/32'), {name: 'AbortError'});
  assert.deepEqual(updates, [['fat/32', 1], ['', 0]]);
});
