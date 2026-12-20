//! Coordinates for the Blender study, which uses millimetres and Z up.
//! Only use this at the raw import boundary. Canonical patch JSON already uses metres.

use crate::Patch;

/// Convert a world-space study point to right-handed Y-up metres.
/// Anatomical left stays +X. Anterior changes from -Y to +Z.
pub fn study_to_metres([x, y, z]: [f64; 3]) -> Result<[f32; 3], String> {
    let point = [x, z, -y].map(|v| (v / 1000.) as f32);
    if !point.iter().all(|v| v.is_finite()) {
        return Err("Study coordinate outside finite f32 range".into());
    }
    Ok(point)
}

/// Return canonical points to the study frame for comparison against source landmarks.
pub fn metres_to_study([x, y, z]: [f32; 3]) -> [f64; 3] {
    [x, -z, y].map(|v| f64::from(v) * 1000.)
}

/// Convert an owned raw study patch. The basis rotation preserves triangle winding.
/// Validation runs in metres so absolute attachment tolerances have the correct scale.
pub fn import_study_patch(mut raw_mm: Patch) -> Result<Patch, String> {
    let points = raw_mm.strands.iter_mut().flat_map(|s| &mut s.points);
    for point in raw_mm.vertices.iter_mut().chain(points) {
        *point = study_to_metres(point.map(f64::from))?;
    }
    raw_mm.validate()?;
    Ok(raw_mm)
}
