// Browser transport for an already unlocked chin study. Rust owns the edit rules.
const inspect = 'human_inspect';
const trim = 'human_groom_edit';
const apply = 'human_preview_apply';
const project = { v: 1, project: 'chin' };

function record(properties) {
  return { type: 'object', properties, required: Object.keys(properties), additionalProperties: false };
}

const base = { v: { type: 'integer', const: 1 }, project: { type: 'string', const: 'chin' } };
const edit = {
  ...base,
  revision: { type: 'integer', minimum: 0, maximum: Number.MAX_SAFE_INTEGER },
  requestId: { type: 'string', minLength: 1, maxLength: 64, pattern: '^[a-zA-Z0-9._:-]+$' },
};

const tools = [
  {
    name: inspect,
    description: 'Read chin beard statistics, the current revision and the visible preview handle.',
    annotations: { readOnlyHint: true },
    inputSchema: record(base),
  },
  {
    name: trim,
    description: 'Preview one chin trim from the committed state. Replaces the visible preview. Use a fresh requestId.',
    inputSchema: record({
      ...edit,
      operations: {
        type: 'array', minItems: 1, maxItems: 1,
        items: record({
          op: { type: 'string', const: 'trim' },
          region: { type: 'string', const: 'beard.chin' },
          maxLengthMm: { type: 'number', minimum: 0, maximum: 50 },
        }),
      },
    }),
  },
  {
    name: apply,
    description: 'Ask the user to apply the exact visible trim. Supply its preview handle, revision and a fresh requestId.',
    inputSchema: record({ ...edit, preview: { type: 'string', minLength: 1, maxLength: 128 } }),
  },
];

function failure(code, message, field = '') {
  return { ok: false, error: { code, message, field, committed: false } };
}

const cancelled = () => failure('CANCELLED', 'The request or editor session has ended.');
const stale = () => failure('STALE_PREVIEW', 'Inspect the visible trim before applying.', '/preview');

export async function registerAgent({ dispatch, confirmApply, signal }) {
  const session = new AbortController();
  let active = false;
  let reviewing = false;

  function dispose() {
    active = false;
    session.abort();
    signal.removeEventListener('abort', dispose);
  }

  const handle = { get available() { return active; }, dispose };
  if (signal.aborted || !globalThis.isSecureContext || globalThis.top !== globalThis) return handle;

  function matches(state, input) {
    return state.ok && typeof input?.preview === 'string' && state.preview === input.preview
      && state.revision === input.revision;
  }

  async function execute(name, input, requestSignal) {
    if (!active || requestSignal?.aborted) return cancelled();
    if (reviewing && name !== inspect) {
      return failure('BUSY', 'Wait for the current trim review to finish.');
    }
    try {
      if (name !== apply) {
        const result = dispatch(name, input, false);
        return active && !requestSignal?.aborted ? result : cancelled();
      }

      // Never forward a tool-supplied approval flag or display agent-authored prompt text.
      const request = structuredClone(input);
      if (request?.v !== project.v || request.project !== project.project
          || typeof request.requestId !== 'string' || !/^[a-zA-Z0-9._:-]{1,64}$/.test(request.requestId)
          || Object.keys(request).length !== 5 || !Object.hasOwn(request, 'revision')
          || !Object.hasOwn(request, 'preview')) {
        return failure('INVALID_REQUEST', 'Use only the fields from the apply schema.');
      }
      const read = () => dispatch(inspect, project, false);
      const state = read();
      if (!matches(state, request)) return stale();
      const lifetime = requestSignal
        ? AbortSignal.any([session.signal, requestSignal]) : session.signal;
      if (!active || lifetime.aborted) return cancelled();
      reviewing = true;
      try {
        const decision = await confirmApply({ ...state, signal: lifetime });
        if (!active || lifetime.aborted) return cancelled();
        if (decision !== true) return failure('DECLINED', 'The trim was not approved.');
        // Manual edits may supersede the preview while the dialog is open.
        if (!matches(read(), request)) return stale();
        if (!active || lifetime.aborted) return cancelled();
        return dispatch(apply, request, true);
      } finally {
        reviewing = false;
      }
    } catch {
      if (!active || requestSignal?.aborted) return cancelled();
      return failure('TOOL_FAILURE', 'Inspect the editor state before retrying.');
    }
  }

  try {
    const context = globalThis.document?.modelContext;
    if (typeof context?.registerTool !== 'function') return handle;
    signal.addEventListener('abort', dispose, { once: true });
    const registered = Promise.all(tools.map(async tool => {
      if (session.signal.aborted) return;
      await context.registerTool({
        ...tool,
        execute: (input, options) => execute(tool.name, input, options?.signal),
      }, { signal: session.signal });
    }));
    try {
      context.waitForToolsUntil?.(registered);
    } finally {
      await registered;
    }
    active = !session.signal.aborted;
  } catch {
    // One rejected registration revokes the entire set. The manual editor stays usable.
    dispose();
  }
  return handle;
}
