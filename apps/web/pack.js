const MiB = 1024 * 1024;
const empty = new Uint8Array(0);
let cached;

export function clearPack() {
  cached = undefined;
}

function stateLabel(key) {
  if (!key) return 'Rest · 12% fat';
  const [group, value] = key.split('/');
  if (group === 'fat') return 'Rest · ' + value + '% fat';
  if (group === 'motion') return 'Walk · frame ' + value;
  if (key === 'eyes/blink') return 'Blink';
  if (key === 'eyes/rest') return 'Eyes · rest';
  if (group === 'eyes') return 'Gaze · ' + value;
  return key;
}

// Include body reads in the retry boundary. Fetch may succeed at headers
// and then reject a stream read if the local connection drops.
async function fetchLocal(name, signal, consume) {
  for (let attempt = 0; ; attempt++) {
    signal.throwIfAborted();
    try {
      const response = await fetch('./local/' + name, {
        signal, cache: 'no-store', redirect: 'error', headers: {'X-Assembly-Intent': 'accepted'},
      });
      if (!response.ok) {
        await response.body?.cancel();
        if (![408, 502, 503, 504].includes(response.status)) {
          throw new Error('Local assembly unavailable. Build the full pack and serve it with assembly access.');
        }
        throw new TypeError('Local assembly temporarily unavailable.');
      }
      return await consume(response);
    } catch (error) {
      signal.throwIfAborted();
      if (!(error instanceof TypeError) || attempt >= 2) throw error;
      await new Promise(resolve => setTimeout(resolve, 100 * (attempt + 1)));
    }
  }
}

function binary(name, signal, progress) {
  // Stream directly into one allocation, including on retry. arrayBuffer()
  // can temporarily double the footprint of the full render surface.
  let bytes;
  return fetchLocal(name, signal, async response => {
    const size = Number(response.headers.get('Content-Length'));
    const reader = response.body?.getReader();
    if (!reader || !Number.isSafeInteger(size) || size < 1 || size > 512 * MiB) {
      await reader?.cancel();
      throw new Error('Invalid assembly stream size.');
    }
    if (bytes?.length !== size) bytes = new Uint8Array(size);
    let cursor = 0;
    for (;;) {
      const {value, done} = await reader.read();
      if (done) break;
      if (cursor + value.length > size) {
        await reader.cancel();
        throw new Error('Oversized assembly stream.');
      }
      bytes.set(value, cursor);
      cursor += value.length;
      if (progress) {
        progress('Loading geometry · ' + Math.floor(cursor / MiB) + ' / ' +
          Math.ceil(size / MiB) + ' MiB', .16 + .58 * cursor / size);
      }
    }
    if (cursor !== size) throw new Error('Incomplete assembly. Verify the local pack.');
    return bytes;
  });
}

async function readManifest(signal) {
  return fetchLocal('manifest.json', signal, async response => ({
    manifest: await response.text(),
    installed: new Set((response.headers.get('X-Assembly-States') || '').split(',')),
    extras: new Set((response.headers.get('X-Assembly-Extras') || '').split(',')),
  }));
}

async function readShared(info, signal, progress) {
  const bytes = await binary('data.bin', signal, progress);
  const extra = name => info.extras.has(name) ? binary(name, signal) : empty;
  progress('Loading sampled materials…', .75);
  const skin = await extra('skin/attributes.bin');
  const tissues = await extra('tissue/attributes.bin');
  const beard = await extra('beard/guides.bin');
  return {...info, bytes, skin, tissues, beard};
}

const noRender = {renderInfo: '', geometry: empty, high: empty};

async function readRender(info, signal, progress) {
  progress('Loading Blender render surfaces…', .79);
  const names = ['quality_mesh/render.json', 'quality_mesh/render.bin', 'tissue/render.bin'];
  if (!names.every(name => info.extras.has(name))) throw new Error('Missing full render detail.');
  const renderInfo = new TextDecoder().decode(await binary(names[0], signal));
  if (!renderInfo) throw new Error('Missing render manifest.');
  const geometry = await binary(names[1], signal);
  const high = await binary(names[2], signal);
  return {renderInfo, geometry, high};
}

export async function loadBody(signal, key, seed, progress, detail = 'full', takeBody) {
  const viewport = detail === 'viewport';
  if (!viewport && detail !== 'full') throw new Error('Unknown assembly detail.');
  if (!['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
    throw new Error('The Blender assembly is available on loopback only.');
  }
  if (!navigator.gpu) throw new Error('WebGPU is unavailable in this browser.');
  signal.throwIfAborted();
  progress('Starting the Rust engine…', .04);
  const wasm = await import('./pkg/human_host.js');
  await wasm.default();
  signal.throwIfAborted();
  const recipe = seed == null ? null : JSON.parse(wasm.Body.recipe(seed));
  if (recipe) key = recipe.fat === 12 ? '' : 'fat/' + recipe.fat;
  progress('Reading the assembly manifest…', .12);
  const info = cached ?? await readManifest(signal);
  signal.throwIfAborted();
  const keys = JSON.parse(wasm.Body.keys()).filter(k => info.installed.has(k));
  if (!keys.every(k => /^[a-zA-Z0-9_-]+\/[a-zA-Z0-9_-]+$/.test(k)) ||
      (key && !keys.includes(key))) throw new Error('Unknown Blender state.');
  const state = document.getElementById('state');
  state.replaceChildren(...['', ...keys].map(k => new Option(stateLabel(k), k)));
  state.value = key;

  let pack = cached ?? await readShared(info, signal, progress);
  if (!viewport && !pack.render) pack = {...pack, render: await readRender(info, signal, progress)};
  signal.throwIfAborted();
  const {manifest, bytes, skin, tissues, beard} = pack;
  const {renderInfo, geometry, high} = viewport ? noRender : pack.render;
  if (key) progress('Loading ' + stateLabel(key) + '…', .84);
  const override = key ? await binary(key + '.bin', signal) : empty;
  const poseName = 'render_states/' + key + '.bin';
  const pose = key && renderInfo && info.extras.has(poseName) ? await binary(poseName, signal) : empty;
  progress('Checking topology, shading and coverage…', .94);
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  signal.throwIfAborted();
  const body = await wasm.Body.open(document.getElementById('viewport'), manifest, bytes,
    key, override, renderInfo, geometry, pose, skin, tissues, high, beard, viewport, takeBody?.());

  // The current full pack is ~816 MiB. Keep a single verified snapshot
  // until lock, never state-specific buffers, and skip caching larger packs.
  const retained = bytes.length + geometry.length + skin.length + tissues.length +
    high.length + beard.length + 2 * (manifest.length + renderInfo.length);
  if (cached !== pack && !signal.aborted && retained <= 896 * MiB) cached = pack;
  return {body, recipe};
}

// The rest family shares immutable interior geometry and topology. Fetch only
// its absolute position stream, then publish the validated update synchronously.
export async function switchPreset(body, signal, key, seed) {
  signal.throwIfAborted();
  if (!['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
    throw new Error('The Blender assembly is available on loopback only.');
  }
  const recipe = seed == null ? null : JSON.parse(body.constructor.recipe(seed));
  if (recipe) key = recipe.fat === 12 ? '' : 'fat/' + recipe.fat;
  const info = cached ?? await readManifest(signal);
  if (key !== '' && (!/^fat\/(1[3-9]|2\d|3[0-2])$/.test(key) || !info.installed.has(key))) {
    throw new Error('Unknown composition preset.');
  }
  const changes = key ? await binary(key + '.bin', signal) : empty;
  signal.throwIfAborted();
  body.preset(key, changes);
  document.getElementById('state').value = key;
  return {body, recipe, key};
}
