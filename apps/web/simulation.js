// A new seed (or null for the Blender original) starts a fresh session.
// An undefined recipe moves the same edits to another evaluated pose.
const el = id => document.getElementById(id);
const count = value => value.toLocaleString('en-GB');
const errorText = error => String(error.message ?? error);
const sessions = new WeakMap();

function measurements(id, rows) {
  el(id).replaceChildren(...rows.flatMap(([label, value]) => {
    const name = document.createElement('dt');
    const amount = document.createElement('dd');
    name.textContent = label;
    amount.textContent = value;
    return [name, amount];
  }));
}

function number(field) {
  const value = field.valueAsNumber;
  if (!field.validity.valid || !Number.isFinite(value) || Math.abs(value) > Number.MAX_SAFE_INTEGER) {
    throw new Error('Enter a valid value.');
  }
  return value;
}

function report({on, changed}, ids, output, compute) {
  function update(event) {
    try {
      el(output).textContent = compute();
    } catch (error) {
      el(output).textContent = errorText(error);
      return;
    }
    if (event) changed();
  }
  for (const id of ids) on(el(id), 'input', update);
  update();
  return update;
}

// Let the range enforce the same step and bounds for pointer and typed edits.
function pair(on, range, input) {
  function sync() {
    input.max = range.max;
    input.value = range.value;
  }
  sync();
  on(range, 'input', sync);
  on(input, 'keydown', event => {
    if (event.key === 'Enter') {
      event.preventDefault();
      input.blur();
    }
  });
  on(input, 'change', () => {
    if (!input.value || !input.reportValidity()) return sync();
    range.value = input.value;
    range.dispatchEvent(new Event('input'));
    range.dispatchEvent(new Event('change'));
  });
  on(input, 'blur', sync);
  return sync;
}

function bindDiet(context) {
  const {body, fresh, recipe, changed} = context;
  const ids = ['dietProtein', 'dietCarbs', 'dietFat', 'dietDays'];
  function restore() {
    for (const id of ids) el(id).value = el(id).defaultValue;
  }
  if (fresh) {
    restore();
    if (recipe?.protein !== undefined) {
      el('dietProtein').value = recipe.protein;
      el('dietCarbs').value = recipe.carbs;
      el('dietFat').value = recipe.dietFat;
      el('dietDays').value = recipe.days;
    }
  }
  const update = report(context, ids, 'dietResult', () => {
    el('dietSummary').textContent = '';
    const [protein, carbs, fat, days] = ids.map(id => number(el(id)));
    if (!Number.isInteger(days) || days > 0xffffffff) throw new Error('Day count out of range.');
    const [daily, total] = JSON.parse(body.diet(protein, carbs, fat, days));
    el('dietSummary').textContent = count(daily) + ' kcal/day';
    return count(daily) + ' kcal/day · ' + count(total) + ' kcal total';
  });
  return () => { restore(); update(); changed(); };
}

function bindHeight(context) {
  const {body, data, on, fresh, recipe, changed} = context;
  const field = el('heightCm');
  const reference = data.height;
  const slider = el('heightRange');
  on(slider, 'input', () => set(slider.value));
  if (fresh || !field.dataset.validCm) {
    field.value = recipe?.heightCm ?? reference;
    field.dataset.validCm = String(field.value);
  } else {
    field.value = field.dataset.validCm;
  }
  const update = report(context, ['heightCm'], 'heightResult', () => {
    el('heightSummary').textContent = '';
    el('legLengths').replaceChildren();
    const cm = number(field);
    if (cm < 140 || cm > 200) throw new Error('Use 140 to 200 cm.');
    const [scale, l, r, a, b] = JSON.parse(body.height(cm));
    field.dataset.validCm = String(cm);
    slider.value = cm;
    el('heightSummary').textContent = count(cm) + ' cm';
    context.draw();
    const sides = (left, right) => left.toFixed(1) + ' / ' + right.toFixed(1) + ' mm';
    measurements('legLengths', [['Segment', 'Left / right'], ['Thigh', sides(l, r)], ['Shank', sides(a, b)]]);
    return 'Scale ' + scale.toFixed(4) + '× from ' + data.height.toFixed(2) + ' cm';
  });
  function set(cm) {
    field.value = cm;
    update();
    changed();
  }
  on(field, 'blur', () => {
    if (field.valueAsNumber !== Number(field.dataset.validCm)) set(field.dataset.validCm);
  });
  on(el('compareHeight'), 'click', () => set(data.england));
  return () => set(reference);
}

function bindTarget(context, field, prefix, metrics, compute) {
  const {on, state, available, load} = context;
  const button = el(prefix + 'Apply');
  const summary = el(prefix === 'fat' ? 'fatSummary' : 'motionSummary');
  let target;
  let loading = false;
  const update = report(context, [field], prefix + 'Result', () => {
    target = undefined;
    button.disabled = true;
    button.hidden = true;
    summary.textContent = '';
    for (const id of metrics) el(id).replaceChildren();
    const {key, title, label, description} = compute();
    summary.textContent = title;
    button.textContent = label;
    if (!available.has(key)) return 'This state is unavailable.';
    if (key === state && !loading) return '';
    target = key;
    button.disabled = false;
    button.hidden = prefix === 'fat' && !state.startsWith('motion/') && !state.startsWith('eyes/');
    return description;
  });
  // Dragging previews the measurement. Release, numeric confirmation or
  // selecting a frame publishes exactly one evaluated state.
  const apply = async () => {
    if (target === undefined) return;
    const pending = target;
    const request = {};
    loading = request;

    button.disabled = true;
    el(prefix + 'Result').textContent = 'Updating model…';
    await load(pending);
    if (context.signal?.aborted || request !== loading) return;
    loading = false;
    if (pending !== target) return;
    // A failed warm swap leaves this session alive. Restore the saved state.
    if (prefix === 'fat') {
      el(field).value = state.startsWith('fat/') ? state.slice(4) : 12;
      el('fatValue').value = el(field).value;
    }
    update();
  };
  on(el(field), 'change', apply);
  on(button, 'click', apply);
}

function bindFat(context) {
  const {body, state, on} = context;
  const field = el('fatPercent');
  field.value = state.startsWith('fat/') ? state.slice(4) : 12;
  pair(on, field, el('fatValue'));
  bindTarget(context, 'fatPercent', 'fat', ['shifts', 'gains'], () => {
    const value = number(field);
    const [key, skin, envelope, trunk, arms, legs, head] = JSON.parse(body.fat(value));
    measurements('shifts', [['Skin', skin.toFixed(2) + ' mm'], ['Fat layer', envelope.toFixed(2) + ' mm']]);
    measurements('gains', [['Trunk', trunk], ['Arms', arms], ['Legs', legs], ['Head and neck', head]]
      .map(([name, litres]) => [name, litres.toFixed(2) + ' L']));
    return {
      key, title: value + '%',
      label: value === 12 ? 'Return to rest' : 'Show ' + value + '% body fat',
      description: state.startsWith('motion/') || state.startsWith('eyes/') ? 'Changing body fat returns to rest.' : 'Release to update the rest pose.',
    };
  });
  return () => {
    field.value = 12;
    field.dispatchEvent(new Event('input'));
    field.dispatchEvent(new Event('change'));
  };
}

function bindMotion(context) {
  const {body, state, on} = context;
  const field = el('muscleFrame');
  if (state.startsWith('motion/')) field.value = state.slice(7);
  else if (context.fresh) field.value = context.recipe?.frame ?? field.options[0].value;
  bindTarget(context, 'muscleFrame', 'muscle', ['movement'], () => {
    const frame = field.value;
    const [motion, shape, meshes] = JSON.parse(body.muscle(Number(frame)));
    measurements('movement', [['Tissue meshes', count(meshes)], ['Movement', motion.toFixed(2) + ' mm'],
      ['Shape change', shape.toFixed(2) + ' mm']]);
    return {
      key: 'motion/' + frame, title: state.startsWith('motion/') ? 'Frame ' + state.slice(7) : 'Off',
      label: 'Show frame ' + frame,
      description: 'Walk poses use the 12% body fat model.',
    };
  });
  on(el('inspectMuscle'), 'click', () => el('muscles').click());
}

function populateRegions(field, regions, preferred) {
  field.replaceChildren();
  const groups = new Map();
  for (const {name} of regions) {
    const group = /lash|Brow|facial/.test(name) ? 'Face' :
      /arm|Hand|leg|Thigh|Foot/.test(name) ? 'Arms and legs' : 'Torso';
    if (!groups.has(group)) {
      const node = document.createElement('optgroup');
      node.label = group;
      field.append(node);
      groups.set(group, node);
    }
    groups.get(group).append(new Option(name, name));
  }
  field.value = regions.some(r => r.name === preferred) ? preferred : regions[0].name;
}

const original = region => Math.ceil(region.max * 10) / 10;

function applyGroom({data, body, inventory}, edit) {
  // Preserve the source order even though the selector groups by anatomy.
  const limits = Float64Array.from(data.regions, r => edit.cuts.get(r.name) ?? original(r));
  const [visible, points, guides, mean] = JSON.parse(
    body.groom(limits, edit.enabled, edit.trim, edit.enabled ? edit.days : 0)
  );
  inventory.strands = visible;
  inventory.points = points;
  el('points').textContent = count(points);
  el('strands').textContent = count(visible);
  return {guides, mean};
}

function bindGroom(context) {
  const {data, on, recipe, fresh, draw, changed} = context;
  const region = el('hairRegion');
  const hair = el('hairMm');
  const beard = el('beardEnable');
  const cut = el('beardMm');
  const days = el('beardDays');
  const label = el('beardResult');
  const max = Math.ceil(data.beardMax * 2) / 2;
  const defaults = {cuts: new Map(), enabled: false, trim: max, days: 0};
  const saved = fresh ? null : sessions.get(region);
  let current = defaults;
  let stats;
  populateRegions(region, data.regions, fresh ? 'Chest' : region.value);
  cut.max = max;
  beard.disabled = !max;
  const syncHair = pair(on, hair, el('hairValue'));
  const syncCut = pair(on, cut, el('beardValue'));
  const selected = () => data.regions.find(r => r.name === region.value);

  function hairLabel() {
    const r = selected();
    el('hairSummary').textContent = current.cuts.size ? count(current.cuts.size) +
      (current.cuts.size === 1 ? ' region trimmed' : ' regions trimmed') : 'Original';
    el('hairResult').textContent = (hair.value === hair.max ? 'Original' : hair.value + ' mm') +
      ' · ' + count(r.count) + ' guides · Mean at rest ' + r.mean.toFixed(2) + ' mm';
  }
  function selectRegion() {
    hair.max = original(selected());
    hair.value = current.cuts.get(region.value) ?? hair.max;
    syncHair();
    hairLabel();
  }
  function render() {
    selectRegion();
    beard.checked = current.enabled;
    cut.value = current.trim;
    days.value = current.days;
    cut.disabled = days.disabled = el('beardValue').disabled = !current.enabled;
    syncCut();
    el('beardSummary').textContent = !max ? 'Unavailable' : !current.enabled ? 'Off' :
      current.days ? 'Mean ' + stats.mean.toFixed(1) + ' mm' : cut.value + ' mm cut';
    label.textContent = !max ? 'Beard pack unavailable' : !current.enabled ? '' :
      cut.value + ' mm cut · ' + count(stats.guides) + ' guides · Mean ' +
      stats.mean.toFixed(2) + ' mm · Growth capped at original';
  }

  // WASM validates and builds a fresh groom before replacing the renderer's
  // buffers. Keep the previous controls and session until that call succeeds.
  function commit(makeEdit, output = label, initial = false) {
    try {
      const next = makeEdit();
      stats = applyGroom(context, next);
      current = next;
    } catch (error) {
      render();
      output.textContent = 'Edit not applied. ' + errorText(error);
      return;
    }
    sessions.set(region, current);
    render();
    draw();
    if (!initial) changed();
  }
  function trimHair(length) {
    const cuts = new Map(current.cuts);
    if (length === original(selected())) cuts.delete(region.value);
    else cuts.set(region.value, length);
    return {...current, cuts};
  }
  on(region, 'change', selectRegion);
  on(hair, 'input', hairLabel);
  on(hair, 'change', () => commit(() => trimHair(number(hair)), el('hairResult')));
  on(cut, 'input', () => { label.textContent = cut.value + ' mm cut'; });
  on(beard, 'change', () => commit(() => ({...current, enabled: beard.checked && !!max})));
  on(cut, 'change', () => commit(() => ({...current, trim: number(cut)})));
  on(days, 'change', () => commit(() => ({...current, days: number(days)})));
  on(el('groomReset'), 'click', () => commit(() => defaults));
  on(el('inspectBeard'), 'click', () => {
    el('all').click();
    el('front').click();
    el('focus').value = 'head';
    el('focus').dispatchEvent(new Event('change'));
  });

  const start = saved ?? {
    cuts: new Map(recipe?.cuts),
    enabled: Boolean(recipe?.beard),
    trim: recipe?.step === undefined ? max : recipe.step / 2,
    days: recipe?.beardDays ?? 0,
  };
  const next = {...start, enabled: !!max && start.enabled, trim: Math.min(max, start.trim)};
  sessions.set(region, defaults);
  if (next.cuts.size || next.enabled) {
    commit(() => next, next.enabled ? label : el('hairResult'), true);
  } else {
    current = next;
    sessions.set(region, current);
    render();
  }
  return {
    hair: () => commit(() => trimHair(original(selected())), el('hairResult')),
    beard: () => commit(() => ({...defaults, cuts: current.cuts})),
    snapshot: () => ({
      beard: current.enabled, step: current.trim * 2, beardDays: current.days,
      cuts: data.regions.map(r => [r.name, current.cuts.get(r.name) ?? original(r)]),
    }),
  };
}

function bindSections(on, resets) {
  const sections = Array.from(document.querySelectorAll('#simulation > details'));
  const fold = el('expandAll');
  function foldLabel() {
    fold.textContent = sections.every(s => s.open) ? 'Collapse all' : 'Expand all';
  }
  on(fold, 'click', () => {
    const open = !sections.every(s => s.open);
    for (const section of sections) section.open = open;
    foldLabel();
  });
  for (const section of sections) on(section, 'toggle', foldLabel);
  foldLabel();
  for (const button of document.querySelectorAll('[data-reset]')) {
    on(button, 'click', resets[button.dataset.reset]);
  }
}

export function bindSimulation(options) {
  const {body, on, recipe, changed = () => {}} = options;
  const data = JSON.parse(body.measurements());
  const state = el('state').value;
  const available = new Set(Array.from(el('state').options, option => option.value));
  const fresh = recipe !== undefined || !sessions.has(el('hairRegion'));
  const context = {...options, data, state, available, fresh, changed};
  const diet = bindDiet(context);
  const height = bindHeight(context);
  const fat = bindFat(context);
  bindMotion(context);
  const groom = bindGroom(context);
  bindSections(on, {diet, height, fat, hair: groom.hair, beard: groom.beard});
  return {
    snapshot() {
      if (number(el('dietDays')) > 0xffffffff) throw new Error('Day count out of range.');
      if (number(el('heightCm')) <= 0) throw new Error('Enter a positive height.');
      return {
        fat: number(el('fatPercent')), frame: Number(el('muscleFrame').value),
        protein: number(el('dietProtein')), carbs: number(el('dietCarbs')),
        dietFat: number(el('dietFat')), days: number(el('dietDays')),
        heightCm: number(el('heightCm')), ...groom.snapshot(),
      };
    },
  };
}
