// Imported by the unlocked assembly studio only after its first successful draw.
// Camera and layer selection are transient presentation state. No model edits.
const base = {
  v: { type: 'integer', const: 1 },
  project: { type: 'string', const: 'assembly' },
};
const hairBit = 25;
const fields = {
  focus: { type: 'string', enum: ['full', 'head', 'torso', 'legs'] },
  yaw: { type: 'number', minimum: -Math.PI, maximum: Math.PI },
  pitch: { type: 'number', minimum: -1.5, maximum: 1.5 },
  zoom: { type: 'number', minimum: 0.5, maximum: 16 },
  mask: { type: 'integer', minimum: 1, maximum: 2 ** (hairBit + 1) - 1 },
};

function schema(properties) {
  return { type: 'object', properties, required: Object.keys(properties).filter(key => key !== 'focus'), additionalProperties: false };
}

function failure(code, message, field = '') {
  return { ok: false, error: { code, message, field, committed: false } };
}

function validate(input, properties) {
  if (!input || typeof input !== 'object' || Array.isArray(input) ||
      Object.keys(input).some(key => !Object.hasOwn(properties, key))) {
    return failure('INVALID_INPUT', 'Use the advertised fields only.');
  }
  for (const [name, spec] of Object.entries(properties)) {
    const field = '/' + name;
    if (name === 'focus' && !Object.hasOwn(input, name)) continue;
    if (!Object.hasOwn(input, name)) return failure('INVALID_INPUT', 'Required field missing.', field);
    const value = input[name];
    if (spec.enum) {
      if (!spec.enum.includes(value)) return failure('INVALID_INPUT', 'Unknown focus preset.', field);
    } else if (name === 'zoom' && input.focus !== 'head' && value > 6) {
      return failure('CONTROL_OUT_OF_RANGE', 'Use head focus for zoom above 6.', field);
    } else if ('const' in spec) {
      if (value !== spec.const) return failure('INVALID_INPUT', 'Check the project and version.', field);
    } else if (!Number.isFinite(value) || (spec.type === 'integer' && !Number.isInteger(value))
        || value < spec.minimum || value > spec.maximum) {
      return failure('CONTROL_OUT_OF_RANGE',
        'Expected ' + spec.type + ' from ' + spec.minimum + ' to ' + spec.maximum + '.', field);
    }
  }
}

function viewOf({ yaw, pitch, zoom, mask, focus = 'full' }) {
  return { yaw, pitch, zoom, mask, focus };
}

// Explicit scalar projection so a later inventory extension cannot expose buffers.
function publicInventory({ layers, regions, strands, points }) {
  const count = n => Number.isSafeInteger(n) && n >= 0;
  if (!Array.isArray(layers) || layers.length !== hairBit || ![regions, strands, points].every(count)) {
    throw new Error('Incomplete inventory');
  }
  return {
    regions, strands, points, hairBit,
    layers: layers.map(({ name, meshes, vertices, triangles }, bit) => {
      if (typeof name !== 'string' || ![meshes, vertices, triangles].every(count)) {
        throw new Error('Invalid layer');
      }
      return { bit, name, meshes, vertices, triangles };
    }),
  };
}

export async function registerAssemblyAgent({ signal, inventory, state = 'rest', getView, setView }) {
  const life = new AbortController();
  let active = false;
  function dispose() {
    active = false;
    life.abort();
    signal?.removeEventListener('abort', dispose);
  }
  const handle = { get available() { return active; }, dispose };
  if (!signal || signal.aborted || !globalThis.isSecureContext || globalThis.top !== globalThis) return handle;

  try {
    const api = globalThis.document?.modelContext;
    if (typeof api?.registerTool !== 'function') return handle;
    publicInventory(inventory);
    if (validate(viewOf(getView()), fields)) return handle;
    signal.throwIfAborted();
    signal.addEventListener('abort', dispose, { once: true });

    async function execute(input, options, inspect) {
      const revoked = () => !active || signal.aborted || options?.signal?.aborted;
      const stopped = () => failure('CANCELLED', 'The request or studio session ended.');
      if (revoked()) return stopped();
      try {
        const request = structuredClone(input);
        const invalid = validate(request, inspect ? base : { ...base, ...fields });
        if (invalid) return invalid;
        if (revoked()) return stopped();
        if (!inspect) setView(viewOf(request));
        if (revoked()) return stopped();
        const view = viewOf(getView());
        if (validate(view, fields)) throw new Error('Invalid camera');
        if (revoked()) return stopped();
        return { ok: true, view, ...(inspect ? { ...publicInventory(inventory), state: typeof state === 'function' ? state() : state } : {}) };
      } catch {
        return revoked() ? stopped() : failure('VIEW_FAILURE', 'Check the assembly workspace.');
      }
    }

    const tools = [
      {
        name: 'human_inspect',
        description: 'Read layer counts, zero-based visibility bits and camera state for the loaded assembly.',
        annotations: { readOnlyHint: true },
        inputSchema: schema(base),
        execute: (input, options) => execute(input, options, true),
      },
      {
        name: 'human_view_set',
        description: 'Set absolute camera yaw and pitch in radians, zoom multiplier and visibility bitmask. Focus defaults to full. Zoom above 6 requires head focus. Use human_inspect for bit assignments. Only the view changes.',
        inputSchema: schema({ ...base, ...fields }),
        execute: (input, options) => execute(input, options, false),
      },
    ];
    const ready = Promise.all(tools.map(async tool => {
      life.signal.throwIfAborted();
      await api.registerTool(tool, { signal: life.signal });
    }));
    try {
      api.waitForToolsUntil?.(ready);
    } finally {
      await ready;
    }
    active = !life.signal.aborted;
  } catch {
    dispose();
  }
  return handle;
}
