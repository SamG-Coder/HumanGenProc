import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import { registerAssemblyAgent } from '../apps/web/assembly-agent.js';

const base = { v: 1, project: 'assembly' };
const all = { focus: 'full', yaw: 0, pitch: 0, zoom: 1, mask: 67108863 };
const command = { ...base, yaw: Math.PI, pitch: -1.5, zoom: 16, mask: 1, focus: 'head' };
let lock, tools, options, view, calls;

beforeEach(() => {
  lock = new AbortController();
  tools = new Map();
  calls = 0;
  view = { ...all };
  options = {
    signal: lock.signal,
    inventory: {
      regions: 22, strands: 204380, points: 1433542, path: 'private',
      layers: Array.from({ length: 25 }, (_, i) => ({
        name: 'layer ' + i, meshes: 2, vertices: 6, triangles: 2, buffer: new Float32Array(3),
      })),
    },
    getView: () => ({ ...view, private: true }),
    setView: next => { view = next; calls++; },
  };
  globalThis.top = globalThis;
  globalThis.isSecureContext = true;
  globalThis.document = { modelContext: {
    async registerTool(tool, { signal }) {
      tools.set(tool.name, tool);
      signal.addEventListener('abort', () => tools.delete(tool.name), { once: true });
    },
  } };
});

test('no registration before unlock, without a valid inventory, in frames or on insecure pages', async () => {
  assert.equal(tools.size, 0);
  assert.equal((await registerAssemblyAgent({ ...options, signal: AbortSignal.abort() })).available, false);
  assert.equal((await registerAssemblyAgent({ ...options, inventory: {} })).available, false);
  globalThis.top = {};
  assert.equal((await registerAssemblyAgent(options)).available, false);
  globalThis.top = globalThis;
  globalThis.isSecureContext = false;
  assert.equal((await registerAssemblyAgent(options)).available, false);
  globalThis.isSecureContext = true;
  delete document.modelContext;
  assert.equal((await registerAssemblyAgent(options)).available, false);
  assert.equal(tools.size, 0);
});

test('inspection exposes independent scalar snapshots, mask bits and no raw buffers', async () => {
  assert.ok((await registerAssemblyAgent(options)).available);
  assert.deepEqual([...tools.keys()], ['human_inspect', 'human_view_set']);
  const inspect = tools.get('human_inspect');
  assert.ok(inspect.annotations.readOnlyHint);
  const result = await inspect.execute(base);
  assert.deepEqual(result.view, all);
  assert.equal(result.hairBit, 25);
  assert.equal(result.state, 'rest');
  assert.equal(result.layers.length, 25);
  assert.deepEqual(result.layers[24], { bit: 24, name: 'layer 24', meshes: 2, vertices: 6, triangles: 2 });
  assert.equal(result.path, undefined);
  result.layers.length = 0;
  assert.equal((await inspect.execute(base)).layers.length, 25);
  assert.equal(calls, 0);
});

test('absolute view command updates the manual UI and echoes its state', async () => {
  await registerAssemblyAgent(options);
  const edit = tools.get('human_view_set');
  assert.deepEqual(await edit.execute(command), { ok: true, view: { yaw: Math.PI, pitch: -1.5, zoom: 16, mask: 1, focus: 'head' } });
  assert.deepEqual((await tools.get('human_inspect').execute(base)).view, view);
  const result = await edit.execute({ ...base, yaw: 0, pitch: 0, zoom: 1, mask: all.mask });
  assert.deepEqual(result.view, all);
  assert.equal(calls, 2);
});

test('invalid controls, hidden geometry requests and aborted requests never reach the UI', async () => {
  await registerAssemblyAgent(options);
  const edit = tools.get('human_view_set');
  for (const diff of [{ yaw: NaN }, { pitch: 1.51 }, { yaw: -4 }, { mask: 0 }, { mask: 67108864 },
    { mask: 1.1 }, { zoom: 0.49 }, { zoom: 16.1 }, { focus: 'legs' }, { focus: 'unknown' }, { zoom: Infinity }, { zoom: '1' }, { cover: false }, { project: 'chin' }]) {
    assert.equal((await edit.execute({ ...command, ...diff })).ok, false);
  }
  assert.equal((await edit.execute(command, { signal: AbortSignal.abort() })).error.code, 'CANCELLED');
  assert.equal((await tools.get('human_inspect').execute({ ...base, raw: true })).ok, false);
  assert.equal(calls, 0);
});

test('old callbacks stay revoked after lock and reopening', async () => {
  const handle = await registerAssemblyAgent(options);
  const edit = tools.get('human_view_set');
  lock.abort();
  assert.equal(tools.size, 0);
  assert.equal(handle.available, false);
  await registerAssemblyAgent({ ...options, signal: new AbortController().signal });
  assert.equal((await edit.execute(command)).error.code, 'CANCELLED');
  assert.equal(calls, 0);
});

test('abort during registration or a partial failure rolls back both tools', async () => {
  for (const fail of [true, false]) {
    const controller = new AbortController();
    document.modelContext.waitForToolsUntil = () => {
      if (fail) throw Error('Denied');
      controller.abort();
    };
    const handle = await registerAssemblyAgent({ ...options, signal: controller.signal });
    assert.equal(handle.available, false);
    assert.equal(tools.size, 0);
  }
});

test('renderer failures are sanitised and revocation cancels a running request', async () => {
  await registerAssemblyAgent({ ...options, setView() { throw Error('private path'); } });
  const error = await tools.get('human_view_set').execute(command);
  assert.equal(error.error.code, 'VIEW_FAILURE');
  assert.doesNotMatch(JSON.stringify(error), /private/);
  await registerAssemblyAgent({ ...options, setView() { lock.abort(); } });
  assert.equal((await tools.get('human_view_set').execute(command)).error.code, 'CANCELLED');
});
