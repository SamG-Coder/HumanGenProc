//! Scene-linear fallback means and roughness from the pinned point sample.
//! Replace only RGB with per-slot sampled data when the pack is installed.
pub(super) fn surface(material: &str) -> Option<([u8; 4], [u8; 4])> {
    Some(match material {
        "Ivory" => ([181, 148, 107, 255], [173, 255, 0, 0]),
        "Tissue   |   Artery" => ([139, 12, 7, 255], [97, 255, 0, 0]),
        "Tissue   |   Bile" => ([49, 55, 13, 255], [97, 255, 0, 0]),
        "Tissue   |   Bowel" => ([165, 73, 49, 255], [82, 255, 0, 0]),
        "Tissue   |   Brain" => ([166, 97, 69, 255], [82, 255, 0, 0]),
        "Tissue   |   Cartilage" => ([128, 145, 128, 255], [82, 255, 0, 0]),
        "Tissue   |   Cord" => ([147, 117, 88, 255], [99, 255, 0, 0]),
        "Tissue   |   Cord.001" => ([99, 42, 33, 255], [99, 255, 0, 0]),
        "Tissue   |   Cord.002" => ([106, 53, 42, 255], [99, 255, 0, 0]),
        "Tissue   |   Cord.003" => ([99, 42, 33, 255], [99, 255, 0, 0]),
        "Tissue   |   Cord.004" => ([106, 53, 42, 255], [99, 255, 0, 0]),
        "Tissue   |   Fat" => ([195, 122, 34, 8], [97, 255, 0, 0]),
        "Tissue   |   Heart" => ([95, 11, 12, 255], [82, 255, 0, 0]),
        "Tissue   |   Liver" => ([35, 5, 6, 255], [82, 255, 0, 0]),
        "Tissue   |   Lung" => ([126, 39, 39, 255], [82, 255, 0, 0]),
        "Tissue   |   Lymph" => ([92, 109, 34, 255], [97, 255, 0, 0]),
        "Tissue   |   Muscle" => ([75, 10, 8, 255], [99, 255, 0, 0]),
        "Tissue   |   Muscle.001" => ([99, 42, 33, 255], [99, 255, 0, 0]),
        "Tissue   |   Muscle.002" => ([106, 53, 42, 255], [99, 255, 0, 0]),
        "Tissue   |   Muscle.003" => ([99, 42, 33, 255], [99, 255, 0, 0]),
        "Tissue   |   Muscle.004" => ([106, 53, 42, 255], [99, 255, 0, 0]),
        "Tissue   |   Nerve" => ([211, 129, 39, 255], [97, 255, 0, 0]),
        "Tissue   |   Organ" => ([140, 54, 37, 255], [82, 255, 0, 0]),
        "Tissue   |   Vein" => ([14, 30, 57, 255], [97, 255, 0, 0]),
        _ => return None,
    })
}

/// The loader verifies the entire packed field before upload. Every slot
/// occupies a full set of point samples, including slots shared across seams.
pub(super) fn rgb(
    attributes: &[u8],
    mesh_byte_base: usize,
    mesh_vertices: usize,
    slot: usize,
    index: usize,
) -> [u8; 3] {
    let pos = mesh_byte_base + 3 * (slot * mesh_vertices + index);
    [attributes[pos], attributes[pos + 1], attributes[pos + 2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layered_colour_lookup() {
        let bytes: Vec<_> = (0..30).collect();
        assert_eq!(rgb(&bytes, 6, 4, 1, 3), [27, 28, 29]);
        assert_eq!(rgb(&bytes, 6, 4, 0, 3), [15, 16, 17]);
    }

    #[test]
    fn material_classes_are_distinct() {
        assert_eq!(surface("Ivory").unwrap().0, [181, 148, 107, 255]);
        assert_ne!(surface("Tissue   |   Cord"), surface("Tissue   |   Muscle"));
        assert_eq!(surface("Tissue   |   Fat").unwrap().0[3], 8);
        assert!(surface("Sclera").is_none());
        assert!(surface("Privacy | opaque").is_none());
    }
}
