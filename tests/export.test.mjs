import test from 'node:test';
import assert from 'node:assert/strict';
import {exportBlob, layerCSV} from '../apps/web/export.js';

const inventory = {
  layers: [{name: 'T01 "A", B', meshes: 2, vertices: 10, triangles: 5, positions: [9]}],
  regions: 22, strands: 204380, points: 1433542,
};

test('CSV exports quoted labels, mesh and hair counts only', async () => {
  const blob = await exportBlob('csv', {inventory});
  assert.equal(await blob.text(), 'layer,meshes,vertices,triangles,regions,strands,points\r\n' +
    '"T01 ""A"", B",2,10,5,0,0,0\r\n"Hair",0,0,0,22,204380,1433542\r\n');
  assert.throws(() => layerCSV({...inventory, strands: [12]}), /Invalid inventory/);
  const layers = [{...inventory.layers[0], name: '=1+1'}];
  assert.match(layerCSV({...inventory, layers}), /"'=1\+1"/);
});

test('JSON preserves the current recipe, excluding unrelated source data', async () => {
  const snapshot = {version: 1, state: '', seed: 0, view: {yaw: 1}, detail: 2,
    groom: {cuts: [['Hair', 0]]}, controls: {speed: .5}};
  const blob = await exportBlob('json', {recipe: () => ({...snapshot, positions: [9]})});
  assert.deepEqual(JSON.parse(await blob.text()), snapshot);
});

for (const format of ['png', 'webp']) test(format + ' starts encoding synchronously on the protected canvas', async () => {
  const calls = [];
  const frame = new Blob(['image'], {type: 'image/' + format});
  const result = exportBlob(format, {render() {
    calls.push('draw');
    return {toBlob(done, type) { calls.push(type); queueMicrotask(() => done(frame)); }};
  }});
  assert.deepEqual(calls, ['draw', frame.type]);
  assert.equal(await result, frame);
});

test('capture errors prevent downloads, including WebP fallback to PNG', async () => {
  await assert.rejects(exportBlob('png', {render() { throw new Error('Lost device'); }}), /Lost device/);
  for (const blob of [null, new Blob(['x'], {type: 'image/png'})]) {
    await assert.rejects(exportBlob('webp', {render: () => ({toBlob: done => done(blob)})}), /Encoding failed/);
  }
  await assert.rejects(exportBlob('obj', {}), /Unknown format/);
});
