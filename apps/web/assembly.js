import {loadBody, clearPack} from './pack.js';
import {bindExport} from './export.js';
import {bindPresets} from './presets.js';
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
  gate.removeAttribute('aria-busy');
  session?.abort();
  session = null;
  clearPack();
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

el('age').addEventListener('change', () => { el('continue').disabled = !el('age').checked; });
el('leave').addEventListener('click', () => location.replace('about:blank'));
el('lock').addEventListener('click', () => { lock(); location.reload(); });
window.addEventListener('pagehide', () => lock());
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
el('entry').addEventListener('submit', async event => {
  event.preventDefault();
  if (!event.isTrusted || !el('age').checked || session || top !== self) return;
  const preset = /^#preset=(1[2-9]|2[0-9]|3[0-2])$/.exec(location.hash);
  if (preset) openState(preset[1] === '12' ? '' : 'fat/' + preset[1], defaultView, null);
  else regenerate(initialSeed());
});

async function openState(key, view, seed) {
  // Dispose the previous controller and GPU surface before allocating a new pack.
  studio.hidden = true;
  gate.hidden = false;
  gate.setAttribute('aria-busy','true');
  session?.abort();
  el('layers').replaceChildren();
  el('state').disabled = true;
  session = new AbortController();
  const {signal} = session;
  el('age').disabled = el('continue').disabled = true;
  try {
    const {body, recipe} = await loadBody(signal, key, seed, progress, el('detail').value);
    if (signal.aborted) return body.free();
    signal.addEventListener('abort', () => body.free(), {once: true});
    if (seed !== undefined) {
      activeSeed = seed;
      const restLink = key.startsWith('fat/') ? '#preset=' + key.slice(4) : '#reference';
      history.replaceState(null, '', seed === null ? restLink : '#seed=' + seed);
    }
    start(body, signal, view, seed === undefined ? undefined : recipe);
  } catch (err) {
    if (!signal.aborted) lock('Cannot open assembly. ' + String(err.message ?? err));
  }
}

function start(body, signal, initial, recipe) {
  const inventory = JSON.parse(body.inventory());
  const {layers, strands} = inventory;
  const detail = el('detail').value;
  const viewport = detail === 'viewport';
  const state = el('state').value;
  const total = key => layers.reduce((sum, row) => sum + row[key], 0);
  if (layers.length !== 25 || total('meshes') !== 2164 ||
      total('vertices') !== (viewport ? 6730790 : 12471853) ||
      total('triangles') !== (viewport ? 13408377 : 24886457) ||
      inventory.upgraded !== (viewport ? 0 : 457) || inventory.regions !== 22 || strands !== 204380 ||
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
  if (activeSeed === null && state.startsWith('fat/')) {
    el('seedStatus').textContent = state.slice(4) + '% preset';
  }
  const changed = () => {
    for (const card of document.querySelectorAll('#malePresets button[aria-pressed=true]')) {
      card.setAttribute('aria-pressed','false');
    }
    el('seedStatus').textContent = activeSeed === null ? 'Custom settings' : 'Edited seed ' + activeSeed;
  };
  const simulation = bindSimulation({body, inventory, on, signal, recipe, changed, draw,
    load: key => openState(key, view)});
  const available = new Set(Array.from(el('state').options, option => option.value));
  bindPresets({on, state, available, original: activeSeed === null,
    load: key => openState(key, defaultView, null)});
  on(el('detail'), 'change', () => openState(state, view));
  el('poseName').textContent = el('state').selectedOptions[0].text;
  const gaze = activeSeed === null ? null : JSON.parse(body.constructor.recipe(activeSeed)).gaze;
  el('seedGaze').hidden = !gaze;
  if (gaze) {
    el('seedGaze').disabled = !available.has(gaze);
    el('seedGaze').textContent = 'View seeded gaze · ' + gaze.slice(5);
    click('seedGaze', () => openState(gaze, {...defaultView, focus:'head',zoom:7}));
  }
  bindExport({on, signal, inventory, render: () => {draw(); return canvas;}, recipe: () => {
    const {cuts, beard, step, beardDays, ...controls} = simulation.snapshot();
    return {version:1, seed:activeSeed, state, detail, view:{...view},
      groom:{cuts, beard, step, beardDays}, controls};
  }});
  gate.hidden = true;
  gate.removeAttribute('aria-busy');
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
