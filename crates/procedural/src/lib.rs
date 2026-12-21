//! Procedural anatomy, grooming and registration. Geometry inputs are explicit.
//! Reference assembly loading is confined to the native comparison tests.
//! Geometry uses the same metre units and right-handed axes as human-assembly.

pub mod adipose;
pub mod atlas;
pub mod axis;
pub mod band;
pub mod bone;
pub mod brows;
pub mod bulbar;
pub mod clavicle;
pub mod coccyx;
pub mod cranial;
pub mod decimate;
pub mod dental;
pub mod dermis;
pub mod femur;
pub mod fibula;
pub mod field_math;
pub mod forefoot;
pub mod groom;
pub mod hair;
pub mod humerus;
pub mod hyoid;
pub mod isosurface;
pub mod lining;
pub mod ossicles;
pub mod patella;
pub mod radius;
pub mod ribs;
pub mod sampling;
pub mod scalp;
pub mod scapula;
pub mod sternum;
pub mod sweep;
pub mod tarsals;
pub mod tibia;
mod transverse;
pub mod ulna;
pub mod vertebrae;
pub mod voxel;

#[derive(Clone, Debug)]
pub struct Surface {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn reference() -> human_assembly::Assembly {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
    human_assembly::load_reader(
        &std::fs::read_to_string(dir.join("manifest.json")).unwrap(),
        std::fs::File::open(dir.join("data.bin")).unwrap(),
    )
    .unwrap()
}
