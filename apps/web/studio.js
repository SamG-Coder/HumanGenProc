const el = id => document.getElementById(id);
const gate = el('gate');
const entry = el('entry');
const editor = el('studio');
const canvas = el('viewport');
const project = {v: 1, project: 'chin'};
const reference = new URLSearchParams(location.search).has('reference');
let session;

function svgPath(d) {
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', d);
  return path;
}

for (let i = 0; i < 36; i++) {
  el('filaments').append(svgPath(
    'M-2 ' + (45 + i) + ' C160 ' + (200 - 4 * i) + ' 240 ' + (-74 + i * 5) + ' 422 ' + (32 + i)
  ));
}

function notice(id, text, error = false) {
  el(id).textContent = text;
  el(id).classList.toggle('error', error);
}

function lock(reason = '') {
  editor.hidden = true;
  session?.abort();
  session = null;
  gate.hidden = false;
  entry.reset();
  el('age').disabled = false;
  el('continue').disabled = true;
  notice('entryStatus', reason, !!reason);
}

async function readPatch(signal) {
  if (!reference) return '';
  if (!['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
    throw new Error('The Blender reference is available on loopback only.');
  }
  const response = await fetch('./local/chin.json', {cache: 'no-store', redirect: 'error', signal});
  if (!response.ok) throw new Error('Local Blender chin patch unavailable.');
  const raw = await response.text();
  // Empty input selects the synthetic fixture in Rust. Never substitute it for a failed extraction.
  if (!raw.trim()) throw new Error('Empty Blender reference.');
  return raw;
}

el('age').addEventListener('change', () => { el('continue').disabled = !el('age').checked; });
el('leave').addEventListener('click', () => location.replace('about:blank'));
el('lock').addEventListener('click', () => {
  lock();
  location.reload();
});
window.addEventListener('pagehide', () => lock());
window.addEventListener('pageshow', event => {
  if (event.persisted) location.reload();
  else lock();
});
entry.addEventListener('submit', async event => {
  event.preventDefault();
  if (!event.isTrusted || !el('age').checked || session || self !== top) return;
  session = new AbortController();
  const {signal} = session;
  el('age').disabled = el('continue').disabled = true;
  notice('entryStatus', 'Opening the WebGPU workspace…');
  try {
    if (!navigator.gpu) throw new Error('WebGPU unavailable. Use a supported browser on HTTPS or localhost.');
    const wasm = await import('./pkg/human_host.js');
    await wasm.default();
    signal.throwIfAborted();
    const raw = await readPatch(signal);
    signal.throwIfAborted();
    const studio = await wasm.Studio.open(canvas, raw);
    if (signal.aborted) return studio.free();
    signal.addEventListener('abort', () => studio.free(), {once: true});
    start(studio, signal);
  } catch (error) {
    if (!signal.aborted) lock('Cannot open workspace. ' + String(error.message ?? error));
  }
});

function start(studio, signal) {
  const on = (target, type, fn, options = {}) => target.addEventListener(type, fn, {...options, signal});
  const cap = el('length');
  const trim = el('trim');
  const compare = el('compare');
  const home = {yaw: 0, pitch: 0, zoom: 1};
  let camera = {...home};
  let original = false;
  let frame = 0;
  let state;
  let previewCap;
  let drag;

  function draw() {
    frame = 0;
    if (signal.aborted) return;
    try {
      studio.draw(camera.yaw, camera.pitch, camera.zoom, original);
    } catch {
      lock('Rendering stopped. Check the WebGPU device and reopen the workspace.');
    }
  }
  function schedule() {
    if (!frame) frame = requestAnimationFrame(draw);
  }
  on(signal, 'abort', () => cancelAnimationFrame(frame));

  function refresh() {
    const preview = state.preview !== null;
    el('viewState').textContent = original ? 'Original' : preview ? 'Preview' : 'Current';
    compare.setAttribute('aria-pressed', String(original));
    el('undo').disabled = !state.canUndo;
    el('cancel').disabled = !preview;
    el('apply').disabled = !preview || original || !state.changedCount || cap.valueAsNumber !== previewCap;
    el('metricsLabel').textContent = preview ? 'Preview statistics' : 'Current groom';
    el('count').textContent = state.strandCount.toLocaleString();
    el('mean').textContent = state.meanLengthMm.toFixed(2) + ' mm';
    el('longest').textContent = state.maxLengthMm.toFixed(2) + ' mm';
    el('changed').textContent = state.changedCount.toLocaleString();
    el('revision').textContent = 'Rev ' + state.revision;
    for (const button of document.querySelectorAll('[data-mm]')) {
      button.setAttribute('aria-pressed', String(preview && Number(button.dataset.mm) === previewCap));
    }
  }

  function setCap(value) {
    cap.value = String(value);
    trim.max = String(Math.max(10, Math.ceil(value)));
    el('rangeMax').textContent = trim.max + ' mm';
    trim.value = cap.value;
  }
  const request = (name, args, approved = false) =>
    JSON.parse(studio.dispatch(name, JSON.stringify(args), approved));

  function dispatch(name, args, approved = false) {
    const result = request(name, args, approved);
    if (name === 'human_inspect' || !result.ok) return result;
    // A retry may return an older receipt. Only the current snapshot can drive the inspector.
    const current = request('human_inspect', project);
    if (current.revision === state.revision && current.preview === state.preview) return result;
    state = current;
    original = false;
    previewCap = state.preview ? args.operations[0].maxLengthMm : undefined;
    if (state.preview) setCap(previewCap);
    notice('message', state.preview && !state.changedCount ? 'No strands exceed this cap.' : '');
    refresh();
    draw();
    return result;
  }
  function edit(name, fields = {}) {
    const result = dispatch(name, {
      ...project, revision: state.revision, requestId: crypto.randomUUID(), ...fields,
    }, true);
    if (!result.ok) notice('message', result.error.message, true);
  }
  function preview(value) {
    edit('human_groom_edit', {operations: [{op: 'trim', region: 'beard.chin', maxLengthMm: value}]});
  }
  on(trim, 'input', () => preview(trim.valueAsNumber));
  on(cap, 'input', refresh);
  on(cap, 'keydown', event => {
    if (event.key === 'Enter') el('preview').click();
  });
  on(el('preview'), 'click', () => {
    if (cap.reportValidity()) preview(cap.valueAsNumber);
  });
  for (const button of document.querySelectorAll('[data-mm]')) {
    on(button, 'click', () => preview(Number(button.dataset.mm)));
  }
  on(el('apply'), 'click', () => edit('human_preview_apply', {preview: state.preview}));
  on(el('cancel'), 'click', () => edit('human_preview_cancel', {preview: state.preview}));
  on(el('undo'), 'click', () => edit('human_undo'));
  on(compare, 'click', () => {
    original = !original;
    refresh();
    draw();
  });

  function move(x, y, factor = 1) {
    camera.yaw = Math.max(-1.45, Math.min(1.45, camera.yaw + x));
    camera.pitch = Math.max(-1.2, Math.min(1.2, camera.pitch + y));
    camera.zoom = Math.max(.5, Math.min(3, camera.zoom * factor));
    el('zoom').textContent = Math.round(camera.zoom * 100) + '%';
    schedule();
  }
  on(el('home'), 'click', () => { camera = {...home}; move(0, 0); });
  on(el('plus'), 'click', () => move(0, 0, 1.2));
  on(el('minus'), 'click', () => move(0, 0, 1 / 1.2));
  on(canvas, 'pointerdown', event => {
    if (!event.isPrimary || event.button !== 0) return;
    canvas.setPointerCapture(event.pointerId);
    drag = event;
  });
  on(canvas, 'lostpointercapture', () => { drag = null; });
  on(canvas, 'pointermove', event => {
    if (drag?.pointerId !== event.pointerId) return;
    move((drag.clientX - event.clientX) * .008, (event.clientY - drag.clientY) * .008);
    drag = event;
  });
  on(canvas, 'wheel', event => {
    if (event.ctrlKey) return;
    event.preventDefault();
    move(0, 0, Math.exp(-event.deltaY * .001));
  }, {passive: false});
  on(window, 'keydown', event => {
    if (el('approval').open || event.target === cap || event.altKey) return;
    if (event.key === 'Escape') el('cancel').click();
    else if (event.ctrlKey || event.metaKey) {
      if (event.key.toLowerCase() !== 'z' || event.shiftKey) return;
      el('undo').click();
    } else if (event.key.toLowerCase() === 'h') canvas.focus();
    else if (event.target !== canvas) return;
    else if (event.key === 'ArrowLeft') move(-.1, 0);
    else if (event.key === 'ArrowRight') move(.1, 0);
    else if (event.key === 'ArrowUp') move(0, -.1);
    else if (event.key === 'ArrowDown') move(0, .1);
    else if (event.key === 'Home') el('home').click();
    else if (event.key === '+' || event.key === '=') el('plus').click();
    else if (event.key === '-') el('minus').click();
    else return;
    event.preventDefault();
  });

  function confirmApply(proposal) {
    if (proposal.signal.aborted || !proposal.changedCount) return false;
    original = false;
    refresh();
    draw();
    if (signal.aborted) return false;
    const dialog = el('approval');
    el('details').textContent = 'Shorten ' + proposal.changedCount.toLocaleString() +
      ' strands with a ' + previewCap + ' mm cap. Mean length after trim is ' +
      proposal.meanLengthMm.toFixed(2) + ' mm. Revision ' + proposal.revision + '.';
    return new Promise(resolve => {
      const abort = () => dialog.close('decline');
      proposal.signal.addEventListener('abort', abort, {once: true});
      dialog.addEventListener('close', () => {
        proposal.signal.removeEventListener('abort', abort);
        resolve(dialog.returnValue === 'apply' && !proposal.signal.aborted);
      }, {once: true});
      dialog.returnValue = 'decline';
      dialog.showModal();
    });
  }

  state = request('human_inspect', project);
  if (!state.ok) throw new Error('Cannot inspect the selected chin patch.');
  el('asset').textContent = reference ? 'Blender · Groom.blend' : 'Synthetic patch';
  el('assetNote').textContent = reference
    ? 'Frame 240 · Jaw and chin enabled at 100% for this study. Reconstructed geometry.'
    : 'Procedural test geometry for strand attachment and trim checks.';
  setCap(3);
  notice('message', '');
  refresh();
  gate.hidden = true;
  editor.hidden = false;
  draw();
  if (signal.aborted) return;
  canvas.focus({preventScroll: true});
  import('./agent.js')
    .then(({registerAgent}) => registerAgent({dispatch, confirmApply, signal}))
    .then(agent => {
      if (!signal.aborted) el('agent').textContent = agent.available ? 'WebMCP ready' : 'WebMCP unavailable';
    })
    .catch(() => { el('agent').textContent = 'WebMCP unavailable'; });
}
