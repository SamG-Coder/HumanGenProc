import {test} from 'node:test';
import assert from 'node:assert/strict';
import {bindSimulation} from '../apps/web/simulation.js';

class Control extends EventTarget {
  value = '';
  dataset = {};
  validity = {valid: true};
  get valueAsNumber() { return this.value === '' ? NaN : Number(this.value); }
  reportValidity() { return this.validity.valid; }
  replaceChildren(...nodes) { this.children = nodes; }
  append() {}
  emit(type) { this.dispatchEvent(new Event(type)); }
}

function editor() {
  const nodes = new Map();
  function field(id) {
    if (!nodes.has(id)) nodes.set(id, new Control());
    return nodes.get(id);
  }
  globalThis.document = {getElementById: field, querySelectorAll: () => [], createElement: () => new Control()};
  globalThis.Option = class {};
  field('state').options = ['', 'motion/18', 'fat/20'].map(value => ({value}));
  field('muscleFrame').options = [{value: '1'}, {value: '18'}];
  for (const [id, value] of Object.entries({dietDays: 1, dietProtein: 100, dietFat: 80, dietCarbs: 250})) {
    field(id).defaultValue = value;
  }
  const calls = [];
  const inventory = {};
  const loads = [];
  let controller;
  const body = {
    measurements: () => JSON.stringify({height: 180, beardMax: 8.2, regions: [
      {name: 'Brow L', max: 5.42, mean: 1, count: 2},
      {name: 'Chest', max: 10.01, mean: 5, count: 3},
    ]}),
    fat: value => JSON.stringify([value === 12 ? '' : 'fat/' + value, 1, 2, 3, 4, 5, 6]),
    muscle: () => '[1,2,3]',
    height: () => '[1,2,3,4,5]',
    diet: () => '[100,200]',
    groom(limits, enabled, trim, days) {
      calls.push([[...limits], enabled, trim, days]);
      if (this.fail) throw new Error('Rejected');
      return '[50,100,20,1.2]';
    },
  };
  function bind(recipe, state = '') {
    controller?.abort();
    controller = new AbortController();
    field('state').value = state;
    return bindSimulation({
      recipe, body, inventory, draw() {}, load(key) { loads.push(key); }, changed() { calls.push('changed'); },
      on: (node, event, fn) => node.addEventListener(event, fn, {signal: controller.signal}),
    });
  }
  return {calls, body, bind, field, inventory, loads};
}

const seed = {
  protein: 80, carbs: 200, dietFat: 50, days: 7, heightCm: 176.5,
  beard: true, beardDays: 2, step: 5, cuts: [['Chest', 4]], frame: 18,
};

test('seed, typed trim, pose replay and reference reset', () => {
  const {bind, calls, field} = editor();
  const first = bind(seed, 'fat/20');
  assert.deepEqual(calls, [[[5.5, 4], true, 2.5, 2]]);
  assert.deepEqual(first.snapshot(), {...seed, cuts: [['Brow L', 5.5], ['Chest', 4]], fat: 20});
  field('hairValue').value = '0';
  field('hairValue').emit('change');
  assert.equal(calls.at(-1), 'changed');
  const pose = bind(undefined, 'motion/18');
  assert.deepEqual(calls.at(-1), [[5.5, 0], true, 2.5, 2]);
  assert.equal(pose.snapshot().days, 7);
  assert.deepEqual(bind(null).snapshot(), {
    fat: 12, frame: 1, protein: 100, carbs: 250, dietFat: 80, days: 1,
    heightCm: 180, beard: false, step: 17, beardDays: 0, cuts: [['Brow L', 5.5], ['Chest', 10.1]],
  });
  assert.equal(field('beardValue').disabled, true);
});

test('failed edits restore committed controls, counts and next pose', () => {
  const {bind, calls, field, body, inventory} = editor();
  const session = bind(seed);
  const before = session.snapshot();
  body.fail = true;
  field('hairMm').value = '1';
  field('hairMm').emit('input');
  assert.equal(calls.length, 1);
  field('hairMm').emit('change');
  assert.equal(field('hairValue').valueAsNumber, 4);
  assert.match(field('hairResult').textContent, /Rejected/);
  field('groomReset').emit('click');
  assert.equal(field('beardEnable').checked, true);
  assert.deepEqual(session.snapshot(), before);
  assert.deepEqual(inventory, {strands: 50, points: 100});
  assert.ok(!calls.includes('changed'));
  body.fail = false;
  bind(undefined, 'motion/18');
  assert.deepEqual(calls.at(-1), [[5.5, 4], true, 2.5, 2]);
});

test('invalid input clears stale reports and prevents invalid exports or groom updates', () => {
  const {bind, field, calls, body} = editor();
  const session = bind(seed);
  field('dietDays').value = '4294967296';
  field('dietDays').emit('input');
  assert.match(field('dietResult').textContent, /out of range/);
  assert.throws(() => session.snapshot(), /out of range/);
  field('beardDays').value = '';
  field('beardDays').emit('change');
  assert.equal(field('beardDays').valueAsNumber, 2);
  assert.equal(calls.length, 1);
  body.muscle = () => { throw new Error('Unsupported frame'); };
  field('muscleFrame').emit('input');
  assert.equal(field('muscleApply').disabled, true);
  assert.deepEqual(field('movement').children, []);
});

test('disabled beard keeps seeded settings until re-enabled, with no automatic source edit', () => {
  const {bind, field, calls} = editor();
  bind({...seed, beard: false, cuts: []});
  const pose = bind(undefined, 'motion/18');
  assert.equal(field('beardDays').disabled, true);
  assert.equal(pose.snapshot().beardDays, 2);
  assert.equal(calls.length, 0);
  field('beardEnable').checked = true;
  field('beardEnable').emit('change');
  assert.deepEqual(calls[0], [[5.5, 10.1], true, 2.5, 2]);
  const oldSeed = bind({step: 4, beard: false, cuts: []});
  assert.equal(oldSeed.snapshot().protein, 100);
  assert.equal(oldSeed.snapshot().heightCm, 180);
});

test('release publishes the selected body state once and frame selection loads immediately', () => {
  const {bind, field, loads} = editor();
  bind(seed);
  field('fatPercent').value = '20';
  field('fatPercent').emit('input');
  assert.deepEqual(loads, []);
  field('fatPercent').emit('change');
  assert.deepEqual(loads, ['fat/20']);
  bind(undefined, 'fat/20');
  field('muscleFrame').value = '18';
  field('muscleFrame').emit('input');
  field('muscleFrame').emit('change');
  assert.deepEqual(loads, ['fat/20', 'motion/18']);
});

test('invalid height keeps the most recent valid scale and restores it on blur', () => {
  const {bind, field} = editor();
  bind(seed);
  const height = field('heightCm');
  height.value = '190';
  height.emit('input');
  height.value = '220';
  height.emit('input');
  assert.equal(height.dataset.validCm, '190');
  height.emit('blur');
  assert.equal(height.valueAsNumber, 190);
});
