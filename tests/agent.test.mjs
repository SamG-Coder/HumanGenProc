import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import { registerAgent } from '../apps/web/agent.js';

const read = { v: 1, project: 'chin' };
const trim = {
  ...read, revision: 0, requestId: 'cut_1',
  operations: [{ op: 'trim', region: 'beard.chin', maxLengthMm: 3 }],
};
const apply = { ...read, revision: 0, requestId: 'apply:1', preview: 'p1' };

let tools, lock, state, changes, args;

beforeEach(() => {
  tools = new Map();
  lock = new AbortController();
  state = { ok: true, preview: null, revision: 0, changedCount: 0 };
  changes = [];
  args = {
    signal: lock.signal,
    confirmApply: () => assert.fail('Unexpected confirmation'),
    dispatch(name, input, approved) {
      if (name !== 'human_inspect') changes.push({ name, input, approved });
      if (name === 'human_groom_edit') state = { ...state, preview: 'p1', changedCount: 4 };
      if (name === 'human_preview_apply') state = { ...state, revision: 1, preview: null };
      return state;
    },
  };
  globalThis.top = globalThis;
  globalThis.isSecureContext = true;
  globalThis.document = {
    modelContext: {
      async registerTool(tool, { signal }) {
        tools.set(tool.name, tool);
        signal.addEventListener('abort', () => tools.delete(tool.name), { once: true });
      },
    },
  };
});

test('secure top-level unlocked session required, browser support optional', async () => {
  globalThis.top = {};
  assert.equal((await registerAgent(args)).available, false);
  globalThis.top = globalThis;
  globalThis.isSecureContext = false;
  assert.equal((await registerAgent(args)).available, false);
  globalThis.isSecureContext = true;
  assert.equal((await registerAgent({ ...args, signal: AbortSignal.abort() })).available, false);
  delete document.modelContext;
  assert.equal((await registerAgent(args)).available, false);
  assert.equal(tools.size, 0);
});

test('registers closed schemas, trims, reviews and applies a single exact diff', async () => {
  let reviewed;
  args.confirmApply = state => { reviewed = state; return true; };
  const session = await registerAgent(args);
  assert.equal(session.available, true);
  assert.equal(tools.size, 3);
  for (const tool of tools.values()) assert.equal(tool.inputSchema.additionalProperties, false);
  assert.equal((await tools.get('human_inspect').execute(read)).revision, 0);
  assert.equal((await tools.get('human_groom_edit').execute(trim)).preview, 'p1');
  const command = tools.get('human_preview_apply');
  assert.equal((await command.execute(apply)).revision, 1);
  assert.equal(reviewed.changedCount, 4);
  assert.equal(reviewed.preview, 'p1');
  assert.deepEqual(changes, [
    { name: 'human_groom_edit', input: trim, approved: false },
    { name: 'human_preview_apply', input: apply, approved: true },
  ]);
  assert.equal((await command.execute(apply)).error.code, 'STALE_PREVIEW');
  session.dispose();
  assert.equal(tools.size, 0);
  assert.equal((await command.execute(apply)).error.code, 'CANCELLED');
});

test('no tool-supplied approval, denial and stale handles never apply', async () => {
  let prompts = 0;
  args.confirmApply = () => { prompts++; return false; };
  await registerAgent(args);
  state.preview = 'p1';
  const { execute } = tools.get('human_preview_apply');
  assert.equal((await execute({ ...apply, approved: true })).error.code, 'INVALID_REQUEST');
  assert.equal((await execute({ ...apply, revision: 4 })).error.code, 'STALE_PREVIEW');
  assert.equal((await execute(apply)).error.code, 'DECLINED');
  assert.equal(prompts, 1);
  assert.deepEqual(changes, []);
});

for (const interruption of ['manual edit', 'lock', 'abort']) {
  test('review interrupted by ' + interruption, async () => {
    let approve, signal;
    args.confirmApply = info => new Promise(resolve => { approve = resolve; signal = info.signal; });
    const session = await registerAgent(args);
    state.preview = 'p1';
    const request = new AbortController();
    const review = tools.get('human_preview_apply').execute(apply, { signal: request.signal });
    assert.equal((await tools.get('human_groom_edit').execute(trim)).error.code, 'BUSY');
    if (interruption === 'manual edit') state.preview = 'p2';
    if (interruption === 'lock') lock.abort();
    if (interruption === 'abort') request.abort();
    approve(true);
    const stale = interruption === 'manual edit';
    assert.equal((await review).error.code, stale ? 'STALE_PREVIEW' : 'CANCELLED');
    assert.equal(signal.aborted, !stale);
    assert.equal(session.available, interruption !== 'lock');
    assert.deepEqual(changes, []);
  });
}

test('rolling back a partially rejected registration leaves no tools', async () => {
  const register = document.modelContext.registerTool;
  document.modelContext.registerTool = async (tool, options) => {
    if (tool.name === 'human_preview_apply') throw new Error('Unavailable');
    await register(tool, options);
  };
  assert.equal((await registerAgent(args)).available, false);
  assert.equal(tools.size, 0);
});

test('lock during registration prevents execution before or after readiness', async () => {
  const pending = registerAgent(args);
  const command = tools.get('human_groom_edit');
  assert.equal((await command.execute(trim)).error.code, 'CANCELLED');
  lock.abort();
  assert.equal((await pending).available, false);
  assert.equal((await command.execute(trim)).error.code, 'CANCELLED');
  assert.deepEqual(changes, []);
});

test('dispatch exceptions never expose backend details', async () => {
  args.dispatch = () => { throw new Error('private details'); };
  await registerAgent(args);
  const response = await tools.get('human_inspect').execute(read);
  assert.equal(response.error.code, 'TOOL_FAILURE');
  assert.ok(!JSON.stringify(response).includes('private details'));
});
