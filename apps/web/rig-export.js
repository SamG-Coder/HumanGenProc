import { rigData } from './rig-data.js';

// Blender Z-up millimetres to glTF Y-up metres.
const point = (x, y, z) => [x / 1000, z / 1000, -y / 1000];

export function exportRig() {
  const heads = rigData.map(row => point(...row.slice(3, 6)));
  const nodes = rigData.map(([name, kind, parent], i) => ({
    name,
    translation: heads[i].map((x, k) => x - (heads[parent]?.[k] ?? 0)),
    extras: { kind },
  }));
  const root = rigData.findIndex(row => row[2] === -1);
  const positions = [], joints = [], weights = [], inverse = [];
  rigData.forEach((row, i) => {
    const parent = row[2];
    if (parent >= 0) (nodes[parent].children ??= []).push(i);
    const [x, y, z] = heads[i];
    // Translation-only joint frames. Each guide follows its own node rigidly.
    inverse.push(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -x, -y, -z, 1);
    positions.push(x, y, z, ...point(...row.slice(6)));
    joints.push(i, 0, 0, 0, i, 0, 0, 0);
    weights.push(1, 0, 0, 0, 1, 0, 0, 0);
  });

  const data = [], bufferViews = [], accessors = [];
  let byteLength = 0;
  function add(array, type, count, bounds = {}) {
    const index = data.length;
    data.push(array);
    bufferViews.push({ buffer: 0, byteOffset: byteLength, byteLength: array.byteLength });
    byteLength += array.byteLength;
    const componentType = array instanceof Uint16Array ? 5123 : 5126;
    accessors.push({ bufferView: index, componentType, type, count, ...bounds });
    return index;
  }
  const xyz = new Float32Array(positions);
  const axes = [0, 1, 2].map(k => xyz.filter((_, i) => i % 3 === k));
  const count = nodes.length * 2;
  const attributes = {
    POSITION: add(xyz, 'VEC3', count, {
      min: axes.map(a => Math.min(...a)), max: axes.map(a => Math.max(...a)),
    }),
    JOINTS_0: add(new Uint16Array(joints), 'VEC4', count),
    WEIGHTS_0: add(new Float32Array(weights), 'VEC4', count),
  };
  const skin = {
    name: 'PSN511 rest hierarchy', skeleton: root, joints: nodes.map((_, i) => i),
    inverseBindMatrices: add(new Float32Array(inverse), 'MAT4', nodes.length),
  };
  const guides = nodes.length;
  nodes.push({ name: 'Rest axes', mesh: 0, skin: 0 });
  const model = {
    asset: {
      version: '2.0', generator: 'HumanGenProc',
      copyright: 'PSN511 reconstruction after Cessford et al. https://doi.org/10.1080/00665983.2022.2090675 (https://creativecommons.org/licenses/by/4.0/)',
      extras: {
        source: 'research/reference/PSN511-motion/checks/nodes.csv',
        scope: 'Archived rest axes only. Roll unspecified. No anatomy surfaces, body weights, controls or motion.',
      },
    },
    scene: 0, scenes: [{ nodes: [root, guides] }], nodes, skins: [skin],
    meshes: [{ primitives: [{ mode: 1, attributes }] }],
    buffers: [{ byteLength }], bufferViews, accessors,
  };
  // GLB chunk lengths include padding. All binary arrays already align to 4 bytes.
  const json = new TextEncoder().encode(JSON.stringify(model));
  const padded = new Uint8Array(Math.ceil(json.length / 4) * 4).fill(32);
  padded.set(json);
  const header = new Uint32Array([0x46546c67, 2, 28 + padded.length + byteLength,
    padded.length, 0x4e4f534a]);
  const binary = new Uint32Array([byteLength, 0x004e4942]);
  return new Blob([header, padded, binary, ...data], { type: 'model/gltf-binary' });
}
