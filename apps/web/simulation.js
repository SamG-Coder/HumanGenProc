// State selection loads a fresh evaluated assembly. Trims are always replayed
// from its attached source guides, never from the previous clipped result.
const el = id => document.getElementById(id);
const count = value => value.toLocaleString('en-GB');
const lengths = new Map();

function number(id) {
  const field = el(id);
  const value = field.valueAsNumber;
  if (!field.validity.valid || !Number.isFinite(value) || value > Number.MAX_SAFE_INTEGER) {
    throw new Error('Enter a valid value.');
  }
  return value;
}

export function bindSimulation({body, inventory, on, recipe, draw, load}) {
  const data = JSON.parse(body.measurements());
  const state = el('state').value;
  const available = new Set(Array.from(el('state').options, option => option.value));
  el('fatPercent').value = state.startsWith('fat/') ? state.slice(4) : 12;
  if (state.startsWith('motion/')) el('muscleFrame').value = state.slice(7);
  if (!el('heightCm').value) el('heightCm').value = data.height;

  function report(ids, output, compute) {
    function update() {
      try {
        el(output).textContent = compute();
      } catch (error) {
        el(output).textContent = String(error.message ?? error);
      }
    }
    ids.forEach(id => on(el(id), 'input', update));
    update();
  }
  report(['dietProtein','dietCarbs','dietFat','dietDays'], 'dietResult', () => {
    const days = number('dietDays');
    if (days > 4294967295) throw new Error('Day count out of range.');
    const [daily, total] = JSON.parse(body.diet(number('dietProtein'),number('dietCarbs'),number('dietFat'),days));
    return count(daily) + ' kcal/day · ' + count(total) + ' kcal total';
  });
  report(['heightCm'], 'heightResult', () => {
    const [scale, l, r, a, b] = JSON.parse(body.height(number('heightCm')));
    return 'Scale ' + scale.toFixed(4) + '× · Left / right in mm · Thigh ' +
      l.toFixed(1) + ' / ' + r.toFixed(1) + ' · Shank ' + a.toFixed(1) + ' / ' + b.toFixed(1);
  });
  function target(button, key) {
    el(button).disabled = key === state || !available.has(key);
    return !available.has(key) ? 'Unavailable · ' : key === state ? 'Loaded · ' : '';
  }
  report(['fatPercent'], 'fatResult', () => {
    const value = number('fatPercent');
    const [key, skin, envelope, trunk, arms, legs, head] = JSON.parse(body.fat(value));
    return target('fatApply', key) + value + '% rest · Maximum change from 12% · Skin ' +
      skin.toFixed(2) + ' mm · Fat ' + envelope.toFixed(2) + ' mm' +
      (value === 12 ? '' : ' · Earlier study volume gain (L) · Trunk ' + trunk.toFixed(2) +
       ' · Arms ' + arms.toFixed(2) + ' · Legs ' + legs.toFixed(2) + ' · Head & neck ' + head.toFixed(2));
  });
  on(el('fatApply'), 'click', () => load(JSON.parse(body.fat(number('fatPercent')))[0]));
  report(['muscleFrame'], 'muscleResult', () => {
    const frame = el('muscleFrame').value;
    const [motion, shape, meshes] = JSON.parse(body.muscle(Number(frame)));
    return target('muscleApply','motion/' + frame) + '12% fat · ' + meshes + ' meshes · RMS movement ' +
      motion.toFixed(2) + ' mm · RMS shape change ' + shape.toFixed(2) + ' mm';
  });
  on(el('muscleApply'), 'click', () => load('motion/' + el('muscleFrame').value));

  const region = el('hairRegion');
  const slider = el('hairMm');
  const beard = el('beardEnable');
  const cut = el('beardMm');
  const days = el('beardDays');
  const previous = region.value || 'Chest';
  region.replaceChildren();
  const categories = new Map();
  for (const {name} of data.regions) {
    const group = /lash|Brow|facial/.test(name) ? 'Face' :
      /arm|Hand|leg|Thigh|Foot/.test(name) ? 'Arms and legs' : 'Torso';
    if (!categories.has(group)) {
      const node = document.createElement('optgroup');
      node.label = group;
      region.append(node);
      categories.set(group, node);
    }
    categories.get(group).append(new Option(name, name));
  }
  region.value = previous;
  const original = r => Math.ceil(r.max * 10) / 10;
  const selected = () => data.regions.find(r => r.name === region.value);
  function hairLabel() {
    const r = selected();
    el('hairResult').textContent = (slider.value === slider.max ? 'Original' : slider.value + ' mm') +
      ' · ' + count(r.count) + ' guides · Mean at rest ' + r.mean.toFixed(2) + ' mm';
  }
  function selectRegion() {
    slider.max = original(selected());
    slider.value = lengths.get(region.value) ?? slider.max;
    el('hairValue').max = slider.max;
    el('hairValue').value = slider.value;
    hairLabel();
  }
  selectRegion();
  on(region,'change',selectRegion);
  on(slider,'input',hairLabel);
  if (recipe !== undefined || !cut.dataset.ready) {
    cut.max = Math.ceil(data.beardMax * 2) / 2;
    cut.value = cut.max;
    cut.dataset.ready = 'true';
  }
  if (recipe !== undefined) {
    lengths.clear();
    for (const [name, length] of recipe?.cuts ?? []) lengths.set(name, length);
    beard.checked = Boolean(recipe?.beard && data.beardMax);
    if (beard.checked) cut.value = Math.min(Number(cut.max), recipe.step / 2);
    days.value = 0;
    selectRegion();
  }
  beard.disabled = !data.beardMax;
  const sync = () => {cut.disabled = days.disabled = el('beardValue').disabled = !beard.checked;
    el('beardValue').value = cut.value;};
  sync();
  const label = el('beardResult');
  function update() {
    sync();
    try {
      const limits = Float64Array.from(data.regions, r => lengths.get(r.name) ?? original(r));
      const [visible, points, guides, mean] = JSON.parse(body.groom(limits, beard.checked,
        Number(cut.value), beard.checked ? number('beardDays') : 0));
      inventory.strands = visible;
      inventory.points = points;
      el('points').textContent = count(points);
      el('strands').textContent = count(visible);
      label.textContent = !data.beardMax ? 'Beard pack unavailable' : !beard.checked ? 'Off in Blender source' :
        cut.value + ' mm cut · ' + count(guides) + ' guides · Mean ' + mean.toFixed(2) + ' mm · Growth capped at original';
      draw();
    } catch (error) {
      label.textContent = 'Edit not applied. ' + String(error.message ?? error);
    }
  }
  on(slider,'change',() => {
    if (slider.value === slider.max) lengths.delete(region.value);
    else lengths.set(region.value, Number(slider.value));
    update();
  });
  on(cut, 'input', () => {label.textContent = cut.value + ' mm cut';});
  for (const node of [beard,cut,days]) on(node,'change',update);
  on(el('groomReset'),'click',() => {
    lengths.clear();
    beard.checked = false;
    days.value = 0;
    cut.value = cut.max;
    selectRegion();
    update();
  });
  // Typed values commit on Enter or blur. Keep dragging lightweight.
  for (const [range, input] of [[slider,el('hairValue')],[cut,el('beardValue')],[el('fatPercent'),el('fatValue')]]) {
    input.value = range.value;
    input.max = range.max;
    on(range,'input',() => { input.value = range.value; });
    on(input,'keydown', event => { if (event.key === 'Enter') input.blur(); });
    on(input,'change',() => {
      if (!input.value || !input.reportValidity()) { input.value = range.value; return; }
      range.value = input.value;
      range.dispatchEvent(new Event('input'));
      range.dispatchEvent(new Event('change'));
    });
  }
  const sections = Array.from(document.querySelectorAll('#simulation details'));
  const fold = el('expandAll');
  function foldLabel() {
    fold.textContent = sections.every(s => s.open) ? 'Collapse all' : 'Expand all';
  }
  on(fold,'click',() => {
    const open = !sections.every(s => s.open);
    for (const section of sections) section.open = open;
    foldLabel();
  });
  sections.forEach(section => on(section,'toggle',foldLabel));
  foldLabel();

  function set(id, value) {
    el(id).value = value;
    el(id).dispatchEvent(new Event('input'));
  }
  const reset = {
    fat() {
      set('fatPercent',12);
      if (state) load('');
    },
    hair() { lengths.delete(region.value); selectRegion(); update(); },
    beard() { beard.checked = false; cut.value = cut.max; days.value = 0; update(); },
    height() { set('heightCm',data.height); },
    diet() {
      for (const id of ['dietProtein','dietCarbs','dietFat','dietDays']) set(id,el(id).defaultValue);
    },
  };
  for (const button of document.querySelectorAll('[data-reset]')) on(button,'click',reset[button.dataset.reset]);
  if (el('inspectMuscle')) on(el('inspectMuscle'),'click',() => el('muscles').click());
  if (el('compareHeight')) on(el('compareHeight'),'click',() => set('heightCm',data.england));
  if (lengths.size || beard.checked) update();
  else label.textContent = data.beardMax ? 'Off in Blender source' : 'Beard pack unavailable';
}
