import {loadBody, switchPreset, clearPack} from './pack.js';
import {bindExport} from './export.js';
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
  head: {height: 1.598, zoom: 6},
  torso: {height: 1.185, zoom: 2.7},
  legs: {height: .435, zoom: 2.1},
};
let session;
let current;
let request;
let activeSeed = null;
const defaultView = {yaw: 0, pitch: 0, zoom: 1, panX: 0, panY: 0, mask: all, focus: 'full'};
// The acknowledgement is local to this browser origin. No model data,
// measurements or age are stored. Private storage may be unavailable.
const ageKey = 'HumanGenProc.adult-confirmed.v1';
function rememberAge(accepted) {
  try {
    if (accepted) localStorage.setItem(ageKey, 'yes');
    else localStorage.removeItem(ageKey);
  } catch {
    // Storage disabled: the checkbox remains mandatory on every new visit.
  }
}
function rememberedAge() {
  try { return localStorage.getItem(ageKey) === 'yes'; }
  catch { return false; }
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
  request?.abort();
  request = null;
  dispose();
  releaseFrame();
  studio.removeAttribute('aria-busy');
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

async function enter() {
  if (request || top !== self) return;
  const preset = /^#preset=(1[2-9]|2[0-9]|3[0-2])$/.exec(location.hash);
  if (preset) openState(preset[1] === '12' ? '' : 'fat/' + preset[1], defaultView, null);
  else openState('', defaultView, initialSeed());
}

el('age').addEventListener('change', () => { el('continue').disabled = !el('age').checked; });
el('leave').addEventListener('click', () => {
  rememberAge(false);
  location.replace('about:blank');
});
el('lock').addEventListener('click', () => {
  rememberAge(false);
  lock();
  location.reload();
});
window.addEventListener('storage', event => {
  if ((event.key === ageKey || event.key === null) && !rememberedAge()) lock();
});
window.addEventListener('pagehide', () => lock());
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
el('entry').addEventListener('submit', event => {
  event.preventDefault();
  if (!event.isTrusted || !el('age').checked || request || top !== self) return;
  rememberAge(true);
  enter();
});
if (rememberedAge()) enter();

function dispose() {
  session?.abort();
  session = null;
  current?.body?.free();
  current = null;
}

// A motion capture or detail change can replace the entire GPU surface.
// Keep only the last privacy-filtered frame until the replacement is drawn.
function holdFrame() {
  current.draw();
  const still = document.createElement('canvas');
  still.id = 'retainedFrame';
  still.setAttribute('aria-hidden', 'true');
  still.width = canvas.width;
  still.height = canvas.height;
  Object.assign(still.style, {position: 'absolute', inset: '0', width: '100%', height: '100%',
    objectFit: 'contain', background: '#e6ece9'});
  still.getContext('2d').drawImage(canvas, 0, 0);
  canvas.after(still);
  for (const id of ['inspector', 'stage', 'exportMenu', 'reference']) el(id).inert = true;
}

function releaseFrame() {
  const still = el('retainedFrame');
  if (!still) return;
  still.width = 0;
  still.remove();
  for (const id of ['inspector', 'stage', 'exportMenu', 'reference']) el(id).inert = false;
}

function rest(key) { return !key || key.startsWith('fat/'); }

async function openState(key, view, seed) {
  const detail = el('detail').value;
  if (current && !current.body) return;
  const reuse = current && current.detail === detail && rest(current.state) && rest(key);
  request?.abort();
  request = new AbortController();
  const {signal} = request;
  if (studio.hidden) {
    gate.setAttribute('aria-busy', 'true');
    el('age').disabled = el('continue').disabled = true;
  } else {
    studio.setAttribute('aria-busy', 'true');
    el('poseName').textContent = 'Updating…';
  }
  // Retain the current frame while reading the next delta. Superseding
  // requests cancel reads without tearing down the active camera or device.
  let published = false;
  try {
    if (!reuse && current) {
      holdFrame();
      if (detail !== current.detail) dispose();
      el('state').disabled = true;
    }
    const {body, recipe} = reuse
      ? await switchPreset(current.body, signal, key, seed)
      : await loadBody(signal, key, seed, progress, detail, () => {
          if (!current) return undefined;
          // wasm-bindgen consumes the previous handle on entry. Delay the
          // transfer until the requested state has arrived in full.
          const previous = current.body;
          current.body = null;
          return previous;
        });
    if (signal.aborted) {
      if (!reuse) body.free();
      return;
    }
    published = true;
    if (seed !== undefined) {
      activeSeed = seed;
      const restLink = key.startsWith('fat/') ? '#preset=' + key.slice(4) : '#reference';
      history.replaceState(null, '', seed === null ? restLink : '#seed=' + seed);
    }
    const nextRecipe = seed === undefined ? undefined : recipe;
    if (current) {
      current.body = body;
      current.state = el('state').value;
      current.refresh(nextRecipe, view);
    } else {
      session = new AbortController();
      current = {body, detail, state: el('state').value};
      Object.assign(current, start(body, session.signal, view, nextRecipe));
    }
    releaseFrame();
    studio.removeAttribute('aria-busy');
  } catch (err) {
    if (signal.aborted) return;
    const message = String(err.message ?? err);
    // A rejected delta has not touched the resident GPU pages. Restore
    // the selector and let the user retry without losing their work.
    if (reuse && !published) {
      el('state').value = current.state;
      el('poseName').textContent = el('state').selectedOptions[0].text;
      el('notice').textContent = 'Composition unchanged. ' + message;
      studio.removeAttribute('aria-busy');
    } else {
      lock('Cannot open assembly. ' + message);
    }
  }
}

function start(body, signal, initial, recipe) {
  const inventory = JSON.parse(body.inventory());
  const {layers, strands} = inventory;
  const detail = el('detail').value;
  const viewport = detail === 'viewport';
  let state = el('state').value;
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
  const view = {...initial};
  el('state').disabled = false;
  on(el('state'), 'change', () => openState(el('state').value, view));
  let pending = 0;
  let drag;

  function draw() {
    pending = 0;
    if (signal.aborted || !current?.body) return;
    try {
      // A partially typed number must not invalidate the current WebGPU frame.
      const cm = el('heightCm').dataset.validCm;
      body.draw(view.yaw, view.pitch, view.zoom, view.mask, focusPresets[view.focus].height,
        view.panX, view.panY, cm === undefined ? undefined : Number(cm));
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
    Object.assign(view, next);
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
    container.append(row);
  }
  if (!el('layers').childElementCount) {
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
  }
  for (const input of el('layers').querySelectorAll('input')) {
    const mask = Number(input.value);
    inputs.push([input, mask]);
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
  }
  for (const [id, mask] of Object.entries(presets)) click(id, () => setView({...view, mask}));
  for (const [id, yaw] of Object.entries(angles)) click(id, () => setView({...view, yaw, pitch: 0}));
  on(el('focus'), 'change', () => {
    const focus = el('focus').value;
    setView({focus, zoom: focusPresets[focus].zoom, pitch: 0, panX: 0, panY: 0});
  });
  click('reset', () => setView({...defaultView, mask: view.mask}));
  const pan = el('pan');
  click('pan', () => pan.setAttribute('aria-pressed', String(pan.getAttribute('aria-pressed') !== 'true')));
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
    if (!event.isPrimary || event.button > 1) return;
    event.preventDefault();
    canvas.focus({preventScroll: true});
    canvas.setPointerCapture(event.pointerId);
    drag = {
      pointerId: event.pointerId, x: event.clientX, y: event.clientY,
      pan: event.shiftKey || event.button === 1 || pan.getAttribute('aria-pressed') === 'true',
    };
  });
  on(canvas, 'lostpointercapture', () => { drag = null; });
  on(canvas, 'pointermove', event => {
    if (drag?.pointerId !== event.pointerId) return;
    const dx = event.clientX - drag.x;
    const dy = event.clientY - drag.y;
    drag.x = event.clientX;
    drag.y = event.clientY;
    if (!drag.pan) return move(-dx * .008, dy * .008);
    // object-fit: contain adds gutters outside the WebGPU image.
    const scale = Math.min(canvas.clientWidth / canvas.width, canvas.clientHeight / canvas.height);
    if (scale <= 0) return;
    view.panX = clamp(view.panX + dx / (scale * canvas.width), -.5, .5);
    view.panY = clamp(view.panY + dy / (scale * canvas.height), -.5, .5);
    if (!pending) pending = requestAnimationFrame(draw);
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
  let simulation;
  let controls;
  const available = new Set(Array.from(el('state').options, option => option.value));
  on(el('detail'), 'change', () => openState(state, view));
  signal.addEventListener('abort', () => controls?.abort(), {once: true});

  // Only the recipe-dependent controls need a new snapshot. Keep the
  // viewport, tools, layer hierarchy and export menu alive across seeds.
  function refresh(nextRecipe, nextView) {
    body = current.body;
    Object.assign(view, nextView);
    el('state').disabled = false;
    controls?.abort();
    controls = new AbortController();
    const scoped = (node, type, fn, options = {}) =>
      node.addEventListener(type, fn, {...options, signal: controls.signal});
    state = el('state').value;
    Object.assign(inventory, JSON.parse(body.inventory()));
    for (const key of ['strands', 'points']) el(key).textContent = format(inventory[key]);
    bindSeed({on: scoped, regenerate: seed => openState('', view, seed), active: activeSeed});
    const changed = () => {
      el('seedStatus').textContent = activeSeed === null ? 'Custom settings' : 'Edited seed ' + activeSeed;
    };
    if (nextRecipe === undefined) changed();
    else if (activeSeed === null && state.startsWith('fat/')) {
      el('seedStatus').textContent = state.slice(4) + '% preset';
    }
    let ready = false;
    simulation = bindSimulation({body, inventory, on: scoped, signal: controls.signal,
      recipe: nextRecipe, changed, draw: () => { if (ready) draw(); },
      load: key => openState(key, view)});
    ready = true;
    el('poseName').textContent = el('state').selectedOptions[0].text;
    const gaze = activeSeed === null ? null : JSON.parse(body.constructor.recipe(activeSeed)).gaze;
    el('seedGaze').hidden = !gaze;
    if (gaze) {
      el('seedGaze').disabled = !available.has(gaze);
      el('seedGaze').textContent = 'View seeded gaze · ' + gaze.slice(5);
      scoped(el('seedGaze'), 'click', () => openState(gaze,
        {...defaultView, focus: 'head', zoom: focusPresets.head.zoom}));
    }
    cancelAnimationFrame(pending);
    draw();
  }
  bindExport({on, signal, inventory, render: () => {draw(); return canvas;}, recipe: () => {
    const {cuts, beard, step, beardDays, ...controls} = simulation.snapshot();
    return {version:1, seed:activeSeed, state, detail, view:{...view},
      groom:{cuts, beard, step, beardDays}, controls};
  }});
  gate.hidden = true;
  gate.removeAttribute('aria-busy');
  studio.hidden = false;
  refresh(recipe, initial);
  el('agent').textContent = 'WebMCP pending';
  import('./assembly-agent.js')
    .then(({registerAssemblyAgent}) => signal.aborted ? null : registerAssemblyAgent({
      signal, inventory, state: () => state || 'rest', getView: () => ({...view}), setView,
    }))
    .then(agent => {
      if (!signal.aborted) el('agent').textContent = agent.available ? 'WebMCP ready' : 'WebMCP unavailable';
    })
    .catch(() => { if (!signal.aborted) el('agent').textContent = 'WebMCP unavailable'; });
  return {refresh, draw};
}
