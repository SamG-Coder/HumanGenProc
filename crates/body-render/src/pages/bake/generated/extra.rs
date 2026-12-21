//! More expensive source constructions. Keep these behind a separate
//! build feature while measuring their cold browser cost.
use super::Bone;
use human_procedural::{clavicle, dental, humerus, hyoid, radius, scapula, ulna};

#[cfg(feature = "generated-spine")]
use human_procedural::{atlas, axis, coccyx, vertebrae};

pub(super) const ARM: usize = 0;
pub(super) const DENTITION: usize = 2;
pub(super) const HYOID: usize = 6;
pub(super) const SHOULDER: usize = 9;
#[cfg(feature = "generated-spine")]
pub(super) const SPINE: usize = 10;

#[cfg(test)]
pub(super) const GPU_BYTES: usize = 9_710_840
    + 13_016_708
    + 792_156
    + 12_988_860
    + if cfg!(feature = "generated-spine") {
        27_841_788
    } else {
        0
    };

pub(super) fn label(layer: usize) -> Option<&'static str> {
    match layer {
        ARM => Some("Arm and forearm"),
        DENTITION => Some("Dentition"),
        HYOID => Some("Hyoid bone"),
        SHOULDER => Some("Shoulder girdle"),
        #[cfg(feature = "generated-spine")]
        SPINE => Some("Spine"),
        _ => None,
    }
}

pub(super) fn generate(layer: usize) -> Result<Vec<Bone>, String> {
    let mut meshes = match layer {
        ARM => {
            let mut bones = humerus::generate_with_polygons();
            bones.extend(radius::generate().into_iter().map(|(name, surface)| {
                let ids = radius::polygon_ids(&name, &surface);
                (name, surface, ids)
            }));
            bones.extend(ulna::generate().into_iter().map(|(name, surface)| {
                let ids = ulna::polygon_ids(&name, &surface);
                (name, surface, ids)
            }));
            bones
        }
        DENTITION => dental::generate_with_polygons_and_axes(human_assembly::EXPORT_AXES)?,
        HYOID => hyoid::generate_with_polygons(),
        SHOULDER => {
            let mut pair = scapula::generate_with_polygons();
            pair.extend(clavicle::generate().into_iter().map(|(name, surface)| {
                let ids = clavicle::polygon_ids(&name, &surface);
                (name, surface, ids)
            }));
            pair
        }
        #[cfg(feature = "generated-spine")]
        SPINE => {
            let mut column = vertebrae::generate_with_polygons();
            column.extend(atlas::generate_with_polygons());
            column.extend(axis::generate_with_polygons());
            column.extend(coccyx::generate_with_polygons());
            column
        }
        _ => return Err("Unsupported generated layer".into()),
    };
    meshes.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(meshes
        .into_iter()
        .map(|(name, surface, ids)| Bone {
            name,
            surface,
            polygons: Some(ids),
        })
        .collect())
}
