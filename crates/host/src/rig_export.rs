//! GLB of the public PSN511 rest axes. No assembly buffers or active pose are used.
use serde::Serialize;
use serde_json::{Serializer, Value, json, ser::Formatter};
use std::{collections::BTreeMap, io};

const EXPORT_AXES: &str = include_str!(concat!(env!("OUT_DIR"), "/rig-export.csv"));
#[cfg(test)]
const ARCHIVE: &str = include_str!("../../../research/reference/PSN511-motion/checks/nodes.csv");
const AXES: usize = 486;

struct Axis<'a> {
    name: &'a str,
    kind: &'a str,
    parent: Option<usize>,
    children: Vec<usize>,
    head: [f64; 3],
    tail: [f64; 3],
}

// Retain double precision for parent-relative translations. Round only the
// binary attributes to f32. Blender Z-up millimetres become glTF Y-up metres.
fn point(x: &str, y: &str, z: &str) -> Result<[f64; 3], &'static str> {
    let metres = |s: &str| {
        s.parse::<f64>()
            .ok()
            .map(|v| v / 1000.)
            .filter(|&v| (v as f32).is_finite())
            .ok_or("Invalid archived coordinate")
    };
    Ok([metres(x)?, metres(z)?, -metres(y)?])
}

fn read_axes(archive: &str) -> Result<Vec<Axis<'_>>, &'static str> {
    let mut names = BTreeMap::<&str, usize>::new();
    let mut axes: Vec<Axis> = Vec::with_capacity(AXES);
    for (i, row) in archive.lines().skip(1).enumerate() {
        let fields: Vec<_> = row.split(',').collect();
        let [name, kind, parent, x, y, z, u, v, w] = fields[..] else {
            return Err("Invalid archived axis");
        };
        // The sole root comes first, and each parent precedes its children.
        let parent = if i == 0 && parent.is_empty() {
            None
        } else {
            let &index = names.get(parent).ok_or("Unknown archived parent")?;
            axes[index].children.push(i);
            Some(index)
        };
        if name.is_empty() || names.insert(name, i).is_some() {
            return Err("Missing or duplicate axis name");
        }
        axes.push(Axis {
            name,
            kind,
            parent,
            children: Vec::new(),
            head: point(x, y, z)?,
            tail: point(u, v, w)?,
        });
    }
    if axes.len() != AXES {
        return Err("Unexpected archived axis count");
    }
    Ok(axes)
}

pub(crate) fn glb() -> Result<Vec<u8>, &'static str> {
    let axes = read_axes(EXPORT_AXES)?;
    let mut nodes = Vec::with_capacity(AXES + 1);
    let mut positions = Vec::new();
    let mut joints = Vec::new();
    let mut weights = Vec::new();
    let mut inverse = Vec::new();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for (i, axis) in axes.iter().enumerate() {
        let origin = axis.parent.map_or([0.; 3], |p| axes[p].head);
        let translation = [0, 1, 2].map(|k| axis.head[k] - origin[k]);
        let mut node = json!({
            "name": axis.name, "translation": translation, "extras": {"kind": axis.kind}
        });
        if !axis.children.is_empty() {
            node["children"] = json!(axis.children);
        }
        nodes.push(node);

        // Each guide is a single edge, bound rigidly to its own joint.
        for endpoint in [axis.head, axis.tail] {
            for (k, v) in endpoint.map(|x| x as f32).into_iter().enumerate() {
                positions.extend(v.to_le_bytes());
                min[k] = min[k].min(v);
                max[k] = max[k].max(v);
            }
            joints.extend([i as u16, 0, 0, 0].into_iter().flat_map(u16::to_le_bytes));
            weights.extend([1., 0., 0., 0.].into_iter().flat_map(f32::to_le_bytes));
        }
        // The archive specifies no roll. The inverse bind is translation only.
        let [x, y, z] = axis.head.map(|v| -v as f32);
        let matrix = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x, y, z, 1.];
        inverse.extend(matrix.into_iter().flat_map(f32::to_le_bytes));
    }
    nodes.push(json!({"name": "Rest axes", "mesh": 0, "skin": 0}));

    let mut binary = Vec::new();
    let mut views = Vec::new();
    for bytes in [positions, joints, weights, inverse] {
        views.push(json!({"buffer": 0, "byteOffset": binary.len(), "byteLength": bytes.len()}));
        binary.extend(bytes);
    }
    let count = AXES * 2;
    let model = json!({
        "asset": {
            "version": "2.0", "generator": "HumanGenProc",
            "copyright": "PSN511 reconstruction after Cessford et al. https://doi.org/10.1080/00665983.2022.2090675 (https://creativecommons.org/licenses/by/4.0/)",
            "extras": {
                "source": "research/reference/PSN511-motion/checks/nodes.csv",
                "scope": "Archived rest axes only. Roll unspecified. No anatomy surfaces, body weights, controls or motion."
            }
        },
        "scene": 0, "scenes": [{"nodes": [0, AXES]}], "nodes": nodes,
        "skins": [{
            "name": "PSN511 rest hierarchy", "skeleton": 0, "joints": (0..AXES).collect::<Vec<_>>(),
            "inverseBindMatrices": 3
        }],
        "meshes": [{"primitives": [{
            "mode": 1, "attributes": {"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}
        }]}],
        "buffers": [{"byteLength": binary.len()}], "bufferViews": views,
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "type": "VEC3", "count": count,
                "min": min.map(f64::from), "max": max.map(f64::from)},
            {"bufferView": 1, "componentType": 5123, "type": "VEC4", "count": count},
            {"bufferView": 2, "componentType": 5126, "type": "VEC4", "count": count},
            {"bufferView": 3, "componentType": 5126, "type": "MAT4", "count": AXES}
        ]
    });
    encode(&model, &binary)
}

// Match the original export's decimal notation and unsigned JSON zero.
struct Decimal;
impl Formatter for Decimal {
    fn write_f64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        if value == 0. {
            writer.write_all(b"0")
        } else {
            write!(writer, "{value}")
        }
    }
}

fn encode(model: &Value, binary: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut json = Vec::new();
    model
        .serialize(&mut Serializer::with_formatter(&mut json, Decimal))
        .map_err(|_| "Cannot serialize archived rig")?;
    // A GLB chunk length includes padding. Binary views already align to 4 bytes.
    json.resize(json.len().next_multiple_of(4), b' ');
    let size = 28 + json.len() + binary.len();
    let mut file = Vec::with_capacity(size);
    file.extend(b"glTF");
    file.extend(2_u32.to_le_bytes());
    file.extend((size as u32).to_le_bytes());
    file.extend((json.len() as u32).to_le_bytes());
    file.extend(b"JSON");
    file.extend(json);
    file.extend((binary.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(binary);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn export_preserves_archived_hierarchy_and_coordinates_verbatim() {
        assert_eq!(EXPORT_AXES.lines().count(), AXES + 1);
        assert_eq!(ARCHIVE.lines().count(), AXES + 1);
        for (record, original) in EXPORT_AXES.lines().zip(ARCHIVE.lines()) {
            let fields: Vec<_> = original.splitn(11, ',').collect();
            let expected = [&fields[0..3], &fields[4..10]].concat();
            assert_eq!(record.split(',').collect::<Vec<_>>(), expected);
        }
    }

    #[test]
    fn matches_original_browser_glb_byte_for_byte() {
        // exportRig() from c93e9c4, including attribution, spaces and signed binary zeros.
        let bytes = glb().unwrap();
        assert_eq!(bytes.len(), 125_212);
        assert_eq!(
            format!("{:x}", Sha256::digest(bytes)),
            "5be3ff1e715b29890385f8a10bcb4477b59f13752ba2b674da574892c34cfa8c"
        );
    }

    #[test]
    fn every_archived_axis_reopens_with_its_parent_endpoints_and_bindings() {
        let bytes = glb().unwrap();
        let word = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        let end = 20 + word(12);
        assert_eq!(word(8), bytes.len());
        assert_eq!(&bytes[16..20], b"JSON");
        assert_eq!(&bytes[end + 4..end + 8], b"BIN\0");
        let model: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
        let binary = &bytes[end + 8..];
        assert_eq!(word(end), binary.len());
        assert!(model.get("animations").is_none());
        assert_eq!(model["scenes"][0]["nodes"], json!([0, 486]));
        assert_eq!(
            model["skins"][0]["joints"],
            json!((0..486).collect::<Vec<_>>())
        );
        let primitive = &model["meshes"][0]["primitives"][0];
        assert_eq!(primitive["mode"], 1);
        let view = |index: &Value| {
            let accessor = &model["accessors"][index.as_u64().unwrap() as usize];
            let view = &model["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
            let offset = view["byteOffset"].as_u64().unwrap() as usize;
            let size = view["byteLength"].as_u64().unwrap() as usize;
            &binary[offset..offset + size]
        };
        let attributes = &primitive["attributes"];
        let positions = view(&attributes["POSITION"]);
        let joints = view(&attributes["JOINTS_0"]);
        let weights = view(&attributes["WEIGHTS_0"]);
        let inverse = view(&model["skins"][0]["inverseBindMatrices"]);
        let float =
            |data: &[u8], i: usize| f32::from_le_bytes(data[i * 4..i * 4 + 4].try_into().unwrap());
        let mut parents = [None; AXES];
        let mut heads = [[0.; 3]; AXES];
        for (i, line) in ARCHIVE.lines().skip(1).enumerate() {
            let fields: Vec<_> = line.split(',').take(10).collect();
            let node = &model["nodes"][i];
            assert_eq!(node["name"], fields[0]);
            assert_eq!(node["extras"]["kind"], fields[1]);
            let parent = parents[i];
            assert_eq!(
                parent.map_or("", |p: usize| model["nodes"][p]["name"].as_str().unwrap()),
                fields[2]
            );
            for child in node["children"].as_array().into_iter().flatten() {
                let child = child.as_u64().unwrap() as usize;
                assert!(child > i && parents[child].replace(i).is_none());
            }
            for (k, column) in [4, 6, 5, 7, 9, 8].into_iter().enumerate() {
                let mm: f64 = fields[column].parse().unwrap();
                let metres = mm / if k % 3 == 2 { -1000. } else { 1000. };
                assert_eq!(float(positions, i * 6 + k), metres as f32);
                if k < 3 {
                    heads[i][k] = parent.map_or(0., |p| heads[p][k])
                        + node["translation"][k].as_f64().unwrap();
                    assert!((heads[i][k] - metres).abs() < 1e-10);
                    assert_eq!(float(inverse, i * 16 + 12 + k), -metres as f32);
                }
            }
            for k in 0..8 {
                let slot = i * 8 + k;
                let joint = u16::from_le_bytes(joints[slot * 2..slot * 2 + 2].try_into().unwrap());
                assert_eq!(joint as usize, if k % 4 == 0 { i } else { 0 });
                assert_eq!(float(weights, slot), if k % 4 == 0 { 1. } else { 0. });
            }
        }
    }

    #[test]
    fn rejects_bad_parents_and_invalid_coordinates() {
        assert!(read_axes(&EXPORT_AXES.replacen(",M | Pelvis,", ",unknown,", 1)).is_err());
        assert!(read_axes(&EXPORT_AXES.replacen("0.483818", "NaN", 1)).is_err());
    }
}
