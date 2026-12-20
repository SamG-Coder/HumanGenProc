import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { exportRig } from '../apps/web/rig-export.js';

test('GLB preserves archived parentage, guide endpoints and rigid bindings', async () => {
  const file = new URL('../research/reference/PSN511-motion/checks/nodes.csv', import.meta.url);
  // Only the trailing note field contains quoted commas in this archive.
  const rows = readFileSync(file, 'utf8').trim().split(/\r?\n/).slice(1)
    .map(line => line.split(',', 10));
  assert.equal(rows.length, 486);
  const blob = exportRig();
  assert.equal(blob.type, 'model/gltf-binary');
  const bytes = await blob.arrayBuffer();
  const [magic, version, size, length, tag] = new Uint32Array(bytes, 0, 5);
  assert.deepEqual([magic, version, size, tag], [0x46546c67, 2, bytes.byteLength, 0x4e4f534a]);
  const model = JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 20, length)));
  assert.deepEqual([...new Uint32Array(bytes, 20 + length, 2)],
    [model.buffers[0].byteLength, 0x004e4942]);
  assert.equal(size, 28 + length + model.buffers[0].byteLength);
  assert.equal(model.asset.version, '2.0');
  assert.equal(model.animations, undefined);
  assert.equal(model.meshes.length, 1);
  const [primitive] = model.meshes[0].primitives;
  assert.equal(primitive.mode, 1);
  const [skin] = model.skins;
  assert.equal(skin.joints.length, rows.length);
  const [root, guides] = model.scenes[model.scene].nodes;
  assert.equal(root, skin.skeleton);
  assert.equal(model.nodes[guides].skin, 0);
  assert.equal(model.nodes[guides].mesh, 0);
  function values(index, Type, count, width) {
    const a = model.accessors[index];
    assert.equal(a.count, count);
    assert.equal(a.componentType, Type === Uint16Array ? 5123 : 5126);
    const view = model.bufferViews[a.bufferView];
    assert.equal(view.byteLength, count * width * Type.BYTES_PER_ELEMENT);
    return new Type(bytes, 28 + length + view.byteOffset, count * width);
  }
  const { POSITION, JOINTS_0, WEIGHTS_0 } = primitive.attributes;
  const xyz = values(POSITION, Float32Array, 972, 3);
  const ids = values(JOINTS_0, Uint16Array, 972, 4);
  const weights = values(WEIGHTS_0, Float32Array, 972, 4);
  const inverse = values(skin.inverseBindMatrices, Float32Array, 486, 16);
  const seen = new Set();
  function visit(index, parent, origin) {
    assert.ok(!seen.has(index));
    seen.add(index);
    const node = model.nodes[index];
    const i = skin.joints.indexOf(index);
    const [name, kind, expectedParent, , ...coords] = rows[i];
    assert.deepEqual([node.name, node.extras.kind, parent], [name, kind, expectedParent]);
    const world = node.translation.map((v, k) => v + origin[k]);
    const [x, y, z, u, v, w] = coords.map(Number);
    const expected = [x, z, -y, u, w, -v].map(n => n / 1000);
    expected.forEach((value, k) => {
      assert.ok(Math.abs(xyz[i * 6 + k] - value) < 2e-7);
      if (k < 3) {
        assert.ok(Math.abs(world[k] - value) < 1e-10);
        assert.equal(inverse[i * 16 + 12 + k], -xyz[i * 6 + k]);
      }
    });
    assert.deepEqual([...ids.slice(i * 8, i * 8 + 8)], [i, 0, 0, 0, i, 0, 0, 0]);
    assert.deepEqual([...weights.slice(i * 8, i * 8 + 8)], [1, 0, 0, 0, 1, 0, 0, 0]);
    for (const child of node.children ?? []) visit(child, name, world);
  }
  visit(root, '', [0, 0, 0]);
  assert.equal(seen.size, rows.length);
});
