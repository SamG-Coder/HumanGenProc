const formats = [
  ['png', 'Viewport image', 'PNG'],
  ['webp', 'Viewport image', 'WebP'],
  ['json', 'Editable character', 'JSON'],
  ['csv', 'Layer counts', 'CSV'],
  ['glb', 'Reference rig', 'GLB'],
];

export function layerCSV({layers, regions, strands, points}) {
  const rows = ['layer,meshes,vertices,triangles,regions,strands,points'];
  function add(name, ...counts) {
    if (typeof name !== 'string' || !counts.every(n => Number.isSafeInteger(n) && n >= 0)) {
      throw new Error('Invalid inventory');
    }
    const label = /^\s*[=+@-]/.test(name) ? "'" + name : name;
    rows.push(['"' + label.replaceAll('"', '""') + '"', ...counts].join(','));
  }
  for (const {name, meshes, vertices, triangles} of layers) add(name, meshes, vertices, triangles, 0, 0, 0);
  add('Hair', 0, 0, 0, regions, strands, points);
  return rows.join('\r\n') + '\r\n';
}

export async function exportBlob(format, {inventory, render, recipe}) {
  if (format === 'csv') return new Blob([layerCSV(inventory)], {type: 'text/csv;charset=utf-8'});
  if (format === 'json') {
    const {version, seed, state, view, detail, groom, controls} = recipe();
    const snapshot = {version, seed, state, view, detail, groom, controls};
    return new Blob([JSON.stringify(snapshot, null, 2) + '\n'], {type: 'application/json'});
  }
  if (format === 'glb') {
    const {exportRig} = await import('./rig-export.js');
    return exportRig();
  }
  if (format !== 'png' && format !== 'webp') throw new Error('Unknown format');
  const type = 'image/' + format;
  // Begin encoding the protected WebGPU frame before the browser presents it.
  return new Promise((resolve, reject) => {
    render().toBlob(blob => {
      if (blob?.size && blob.type === type) resolve(blob);
      else reject(new Error('Encoding failed'));
    }, type, .95);
  });
}

function download(blob, name) {
  const link = document.createElement('a');
  link.download = name;
  link.href = URL.createObjectURL(blob);
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
  link.click();
}

export function bindExport(options) {
  const {on, signal} = options;
  const root = document.getElementById('exportMenu');
  root.innerHTML = `
    <button type="button" aria-expanded="false" aria-controls="exportFiles">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5"/></svg>
      Export
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>
    </button>
    <div id="exportFiles" hidden>
      ${formats.map(([ext, title, label]) =>
        `<button type="button" data-format="${ext}">${title}<small>${label}</small></button>`).join('')}
      <p role="status"></p>
    </div>`;
  const toggle = root.firstElementChild;
  const panel = root.lastElementChild;
  const status = panel.querySelector('p');
  const actions = panel.querySelectorAll('button');
  function show(open) {
    panel.hidden = !open;
    toggle.setAttribute('aria-expanded', String(open));
    if (open) {
      panel.style.right = '0px';
      panel.style.right = Math.min(0, panel.getBoundingClientRect().left - 8) + 'px';
    }
  }
  on(toggle, 'click', () => show(panel.hidden));
  on(document, 'pointerdown', event => {
    if (!root.contains(event.target)) show(false);
  });
  on(document, 'focusin', event => {
    if (!root.contains(event.target)) show(false);
  });
  on(root, 'keydown', event => {
    if (event.key === 'Escape' && !panel.hidden) {
      show(false);
      toggle.focus();
    }
  });
  for (const action of actions) on(action, 'click', async () => {
    const format = action.dataset.format;
    status.textContent = 'Preparing download…';
    for (const button of actions) button.disabled = true;
    try {
      const blob = await exportBlob(format, options);
      if (signal?.aborted || !root.contains(panel)) return;
      const subject = {json: 'character', csv: 'layers', glb: 'reference-rig'}[format] ?? 'viewport';
      download(blob, 'HumanGenProc-' + subject + '.' + format);
      status.textContent = '';
      if (!panel.hidden) {
        show(false);
        toggle.focus();
      }
    } catch {
      status.textContent = format === 'webp' ? 'WebP failed. Try PNG.' : 'Export failed. Please retry.';
    } finally {
      for (const button of actions) button.disabled = false;
    }
  });
}
