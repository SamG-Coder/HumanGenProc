import {initialSeed, bindSeed} from './seed.js';
import {bindSimulation} from './simulation.js';
const el = id => document.getElementById(id);
const canvas = el('viewport');
const gate = el('gate');
const studio = el('studio');
const all = (1 << 26) - 1;
const format = value => value.toLocaleString('en-US');
const clamp = (value, min, max) => Math.max(min, Math.min(max, value));
// Rest-pose framing anchors in metres. The pinned right cornea spans
// 1.592–1.604 m and the tibia spans 0.061–0.455 m in the source.
const focusPresets = {
  full: {height: undefined, zoom: 1},
  head: {height: 1.598, zoom: 7},
  torso: {height: 1.185, zoom: 2.7},
  legs: {height: .435, zoom: 2.1},
};
let session;
let activeSeed = null;
const defaultView = {yaw: 0, pitch: 0, zoom: 1, mask: all, focus: 'full'};
function regenerate(seed) {
  openState('', defaultView, seed);
}

for (let i = 0; i < 32; i++) {
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', 'M-4 ' + (10 + 2*i) + ' C150 ' + (240 - 6*i) +
    ' 230 ' + (-192 + 9*i) + ' 444 ' + (44 + 2*i));
  path.setAttribute('opacity', String(.38 + .017*i));
  el('contours').append(path);
}

function lock(reason = '') {
  studio.hidden = true;
  session?.abort();
  session = null;
  gate.hidden = false;
  el('entry').reset();
  el('layers').replaceChildren();
  el('age').disabled = false;
  el('continue').disabled = true;
  el('progress').hidden = true;
  el('entryStatus').textContent = reason;
  el('entryStatus').classList.toggle('error', Boolean(reason));
}

function progress(label, fraction) {
  el('entryStatus').textContent = label;
  el('entryStatus').classList.remove('error');
  el('progress').hidden = false;
  el('progress').value = fraction;
}

async function fetchLocal(name, signal) {
  const response = await fetch('./local/' + name, {
    signal, cache: 'no-store', redirect: 'error', headers: {'X-Assembly-Intent': 'accepted'},
  });
  if (!response.ok) throw new Error('Local assembly unavailable. Build the full pack and serve it with assembly access.');
  return response;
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

async function loadBody(signal, key, seed) {
  if (!['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
    throw new Error('The Blender assembly is available on loopback only.');
  }
  if (!navigator.gpu) throw new Error('WebGPU is unavailable in this browser.');
  progress('Starting the Rust engine…', .04);
  const wasm = await import('./pkg/human_host.js');
  await wasm.default();
  signal.throwIfAborted();
  const recipe = seed == null ? null : JSON.parse(wasm.Body.recipe(seed));
  if (recipe) key = recipe.fat === 12 ? '' : 'fat/' + recipe.fat;
  const responseInfo = await fetchLocal('manifest.json', signal);
  const installed = new Set((responseInfo.headers.get('X-Assembly-States') || '').split(','));
  const keys = JSON.parse(wasm.Body.keys()).filter(k => installed.has(k));
  if (!Array.isArray(keys) || !keys.every(k => /^[a-zA-Z0-9_-]+\/[a-zA-Z0-9_-]+$/.test(k)) ||
      (key && !keys.includes(key))) throw new Error('Unknown Blender state.');
  el('state').replaceChildren(...['', ...keys].map(k => new Option(stateLabel(k), k)));
  el('state').value = key;
  progress('Reading the assembly manifest…', .12);
  const manifest = await responseInfo.text();
  const response = await fetchLocal('data.bin', signal);
  const size = Number(response.headers.get('Content-Length'));
  if (!Number.isSafeInteger(size) || size < 1 || size > 512 * 1024 * 1024) {
    throw new Error('Invalid assembly size.');
  }
  const bytes = new Uint8Array(size);
  const reader = response.body.getReader();
  let cursor = 0;
  for (;;) {
    const {value, done} = await reader.read();
    if (done) break;
    bytes.set(value, cursor);
    cursor += value.length;
    const amount = Math.floor(cursor / 1048576);
    progress('Loading geometry · ' + amount + ' / ' + Math.ceil(size / 1048576) + ' MiB', .16 + .58 * cursor / size);
  }
  if (cursor !== size) throw new Error('Incomplete assembly. Verify the local pack.');
  let override = new Uint8Array(0);
  if (key) {
    progress('Loading ' + stateLabel(key) + '…', .76);
    const state = await fetchLocal(key + '.bin', signal);
    const length = Number(state.headers.get('Content-Length'));
    if (!Number.isSafeInteger(length) || length < 1 || length > 512 * 1024 * 1024) {
      throw new Error('Invalid state size.');
    }
    override = new Uint8Array(await state.arrayBuffer());
    if (override.byteLength !== length) throw new Error('Incomplete Blender state.');
  }
  progress('Verifying all layers and building GPU buffers…', .8);
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  signal.throwIfAborted();
  const extras = new Set((responseInfo.headers.get('X-Assembly-Extras') || '').split(','));
  async function readExtra(name) {
    if (!extras.has(name)) return new Uint8Array(0);
    const r = await fetchLocal(name, signal);
    const n = Number(r.headers.get('Content-Length'));
    if (!Number.isSafeInteger(n) || n <= 0 || n > 512 * 1024 * 1024) throw new Error('Invalid detail stream.');
    const payload = new Uint8Array(await r.arrayBuffer());
    if (payload.length !== n) throw new Error('Truncated detail stream.');
    return payload;
  }
  progress('Loading Blender render surfaces and materials…', .84);
  const renderInfo = new TextDecoder().decode(await readExtra('quality_mesh/render.json'));
  const geometry = await readExtra('quality_mesh/render.bin');
  if (Boolean(renderInfo) !== Boolean(geometry.length)) throw new Error('Missing render detail pair.');
  const pose = key && renderInfo ? await readExtra('render_states/' + key + '.bin') : new Uint8Array(0);
  const skin = await readExtra('skin/attributes.bin');
  const tissues = await readExtra('tissue/attributes.bin');
  const high = await readExtra('tissue/render.bin');
  const beard = await readExtra('beard/guides.bin');
  signal.throwIfAborted();
  progress('Checking topology, shading and coverage…', .94);
  const body = await wasm.Body.open(canvas, manifest, bytes, key, override, renderInfo, geometry, pose, skin, tissues, high, beard);
  return {body, recipe};
}

el('age').addEventListener('change', () => { el('continue').disabled = !el('age').checked; });
el('leave').addEventListener('click', () => location.replace('about:blank'));
el('lock').addEventListener('click', () => { lock(); location.reload(); });
window.addEventListener('pagehide', () => lock());
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
el('entry').addEventListener('submit', async event => {
  event.preventDefault();
  if (!event.isTrusted || !el('age').checked || session || top !== self) return;
  regenerate(initialSeed());
});

async function openState(key, view, seed) {
  // Dispose the previous controller and GPU surface before allocating a new pack.
  studio.hidden = true;
  gate.hidden = false;
  session?.abort();
  el('layers').replaceChildren();
  el('state').disabled = true;
  session = new AbortController();
  const {signal} = session;
  el('age').disabled = el('continue').disabled = true;
  try {
    const {body, recipe} = await loadBody(signal, key, seed);
    if (signal.aborted) return body.free();
    signal.addEventListener('abort', () => body.free(), {once: true});
    if (seed !== undefined) {
      activeSeed = seed;
      history.replaceState(null, '', seed === null ? '#reference' : '#seed=' + seed);
    }
    start(body, signal, view, seed === undefined ? undefined : recipe);
  } catch (err) {
    if (!signal.aborted) lock('Cannot open assembly. ' + String(err.message ?? err));
  }
}

function start(body, signal, initial, recipe) {
  const inventory = JSON.parse(body.inventory());
  const {layers, strands} = inventory;
  const total = key => layers.reduce((sum, row) => sum + row[key], 0);
  if (layers.length !== 25 || total('meshes') !== 2164 || total('vertices') < 6730790 ||
      total('triangles') < 13408377 || (inventory.upgraded === 457 &&
      (total('vertices') !== 12471853 || total('triangles') !== 24886457)) || inventory.regions !== 22 || strands !== 204380 ||
      inventory.points !== 1433542) throw new Error('The loaded assembly differs from the pinned Blender inventory.');
  for (const key of ['meshes', 'vertices', 'triangles']) el(key).textContent = format(total(key));
  for (const key of ['regions', 'strands', 'points']) el(key).textContent = format(inventory[key]);
  el('resolution').textContent = inventory.upgraded + ' / 457';
  el('materials').textContent = (inventory.sampledSkin && inventory.sampledTissues
    ? 'Sampled skin and tissue colours. Approximate real-time shading.'
    : 'Diagnostic materials in use. Some local samples are missing.');

  const entries = layers.map(({name, meshes}, i) => ({
    name: name.replace(/\s+/g, ' ').replace(/^T\d\d /, ''),
    type: name.match(/^T\d\d/)?.[0] ?? 'bone',
    count: meshes, bit: 1 << i,
  }));
  entries.push({name: 'Hair', count: inventory.regions, bit: 1 << 25, type: 'hair'});
  const group = (...codes) => entries.filter(e => codes.includes(e.type)).reduce((m, row) => m | row.bit, 0);
  const presets = {
    all, skeleton: group('bone'), muscles: group('bone', 'T01', 'T03', 'T04'),
    organs: group('T05', 'T06', 'T07', 'T08'), skin: group('T09', 'hair'),
  };
  const groups = {
    Skeleton: presets.skeleton,
    'Support & movement': group('T01', 'T02', 'T03', 'T04', 'T10'),
    'Internal systems': presets.organs,
    'Surface & eyes': group('T09', 'T11', 'T12', 'hair'),
  };
  if (Object.values(groups).reduce((a, b) => a | b) !== all) throw new Error('Unmapped layer.');
  const on = (node, type, fn, options = {}) => node.addEventListener(type, fn, {...options, signal});
  const click = (id, fn) => on(el(id), 'click', fn);
  const angles = {front: 0, side: Math.PI / 2, back: Math.PI};
  const inputs = [];
  let view = {...initial};
  el('state').disabled = false;
  on(el('state'), 'change', () => openState(el('state').value, view));
  let pending = 0;
  let drag;

  function draw() {
    pending = 0;
    if (signal.aborted) return;
    try {
      body.draw(view.yaw, view.pitch, view.zoom, view.mask, focusPresets[view.focus].height);
    } catch (error) {
      lock('WebGPU stopped. Reopen the assembly to continue.');
      throw error;
    }
    el('focus').value = view.focus;
    el('zoom').value = Math.round(view.zoom * 100) + '%';
    el('visible').textContent = entries.filter(e => view.mask & e.bit).length + ' / 26 visible';
    el('notice').textContent = '';
    for (const [input, mask] of inputs) {
      input.checked = (view.mask & mask) === mask;
      input.indeterminate = !input.checked && Boolean(view.mask & mask);
    }
    for (const [key, mask] of Object.entries(presets)) el(key).setAttribute('aria-pressed', String(view.mask === mask));
    for (const [key, yaw] of Object.entries(angles)) {
      el(key).setAttribute('aria-pressed', String(view.yaw === yaw && view.pitch === 0));
    }
  }
  function setView(next) {
    cancelAnimationFrame(pending);
    view = {...view, ...next};
    draw();
  }
  function toggle(container, label, mask, count) {
    const row = document.createElement('label');
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.value = mask;
    row.append(input, label);
    if (count) {
      const note = document.createElement('small');
      note.textContent = format(count);
      note.title = label === 'Hair' ? 'Hair regions' : 'Meshes';
      row.append(note);
    }
    on(input, 'change', () => {
      const next = input.checked ? view.mask | mask : view.mask & ~mask;
      if (!next) {
        input.checked = (view.mask & mask) === mask;
        input.indeterminate = !input.checked && Boolean(view.mask & mask);
        el('notice').textContent = 'Keep at least one layer visible.';
        return;
      }
      setView({...view, mask: next});
    });
    inputs.push([input, mask]);
    container.append(row);
  }
  for (const [label, mask] of Object.entries(groups)) {
    const container = document.createElement('details');
    container.open = label !== 'Skeleton';
    const summary = document.createElement('summary');
    summary.textContent = label;
    container.append(summary);
    toggle(container, 'Entire group', mask);
    for (const e of entries) if (e.bit & mask) toggle(container, e.name, e.bit, e.count);
    el('layers').append(container);
  }
  for (const [id, mask] of Object.entries(presets)) click(id, () => setView({...view, mask}));
  for (const [id, yaw] of Object.entries(angles)) click(id, () => setView({...view, yaw, pitch: 0}));
  on(el('focus'), 'change', () => {
    const focus = el('focus').value;
    setView({focus, zoom: focusPresets[focus].zoom, pitch: 0});
  });
  click('reset', () => setView({focus: 'full', yaw: 0, pitch: 0, zoom: 1}));
  function move(dx, dy, factor = 1) {
    const angle = view.yaw + dx;
    view.yaw = Math.atan2(Math.sin(angle), Math.cos(angle));
    view.pitch = clamp(view.pitch + dy, -1.5, 1.5);
    view.zoom = clamp(view.zoom * factor, .5, view.focus === 'head' ? 16 : 6);
    if (!pending) pending = requestAnimationFrame(draw);
  }
  on(signal, 'abort', () => cancelAnimationFrame(pending));
  click('plus', () => move(0, 0, 1.2));
  click('minus', () => move(0, 0, 1 / 1.2));
  on(canvas, 'pointerdown', event => {
    if (!event.isPrimary || event.button !== 0) return;
    canvas.setPointerCapture(event.pointerId);
    drag = event;
  });
  on(canvas, 'lostpointercapture', () => { drag = null; });
  on(canvas, 'pointermove', event => {
    if (drag?.pointerId !== event.pointerId) return;
    move((event.clientX - drag.clientX) * .008, (event.clientY - drag.clientY) * .008);
    drag = event;
  });
  on(canvas, 'wheel', event => {
    if (event.ctrlKey) return;
    event.preventDefault();
    move(0, 0, Math.exp(-event.deltaY * .001));
  }, {passive: false});
  on(canvas, 'keydown', event => {
    if (event.key === 'ArrowLeft') move(-.1, 0);
    else if (event.key === 'ArrowRight') move(.1, 0);
    else if (event.key === 'ArrowUp') move(0, -.1);
    else if (event.key === 'ArrowDown') move(0, .1);
    else if (event.key === 'Home') el('reset').click();
    else if (event.key === '+' || event.key === '=') el('plus').click();
    else if (event.key === '-') el('minus').click();
    else return;
    event.preventDefault();
  });
  bindSeed({on, regenerate, active: activeSeed});
  bindSimulation({body, inventory, on, recipe, draw, load: key => openState(key, view)});
  // Capture only the protected WebGPU output in the same frame as the draw.
  // The library does not need a second device, model or geometry export.
  const thumb = document.createElement('canvas');
  thumb.width = 180;
  thumb.height = 180;
  const context = thumb.getContext('2d');
  for (const image of document.querySelectorAll('img[data-thumb]')) {
    body.draw(0, 0, 1, presets[image.dataset.thumb], undefined);
    context.drawImage(canvas, 50, 100, 1000, 1000, 0, 0, 180, 180);
    image.src = thumb.toDataURL();
  }
  gate.hidden = true;
  studio.hidden = false;
  draw();
  el('agent').textContent = 'WebMCP pending';
  import('./assembly-agent.js')
    .then(({registerAssemblyAgent}) => signal.aborted ? null : registerAssemblyAgent({
      signal, inventory, state: el('state').value || 'rest', getView: () => ({...view}), setView,
    }))
    .then(agent => {
      if (!signal.aborted) el('agent').textContent = agent.available ? 'WebMCP ready' : 'WebMCP unavailable';
    })
    .catch(() => { if (!signal.aborted) el('agent').textContent = 'WebMCP unavailable'; });
}
