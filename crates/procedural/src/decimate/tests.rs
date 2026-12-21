use super::*;

// The checksums below are over ordered, 32-bit words from Blender 5.4's
// collapse modifier on these synthetic shapes. They cover winding, polygon
// grouping and rounding without requiring Blender or any study assets.
fn checksum(words: impl IntoIterator<Item = u32>) -> u32 {
    words
        .into_iter()
        .fold(2_166_136_261, |h, x| (h ^ x).wrapping_mul(16_777_619))
}

fn check_surface(mesh: &Surface, vertices: u32, triangles: u32) {
    assert_eq!(
        checksum(mesh.vertices.iter().flatten().map(|x| x.to_bits())),
        vertices
    );
    assert_eq!(
        checksum(mesh.triangles.iter().flatten().copied()),
        triangles
    );
}

fn grid(flat: bool) -> (Vec<[f32; 3]>, Vec<[u32; 4]>) {
    let mut points = Vec::new();
    let mut faces = Vec::new();
    for y in 0..7 {
        for x in 0..8 {
            let z = (x * 5 + y * 11 + x * x + 2 * y * y + 3 * x * y) % 23;
            points.push(if flat {
                [x as f32, y as f32, 0.]
            } else {
                [
                    x as f32 + (y * y) as f32 / 512.,
                    y as f32 + (x * x) as f32 / 256.,
                    z as f32 / 64.,
                ]
            });
            if x < 7 && y < 6 {
                let i = y * 8 + x;
                faces.push([i, i + 1, i + 9, i + 8]);
            }
        }
    }
    (points, faces)
}

#[test]
fn preserve_boundary_and_rejoin_only_surviving_pairs() {
    let (points, faces) = grid(false);
    let edges = voxel::edges(&faces);
    let (joined, ids, edges) =
        collapse_quads_retain_edges(points.clone(), faces.clone(), edges, 0.57);
    assert_eq!(checksum(edges.into_iter().flatten()), 0xa99a_55a5);
    assert_eq!(joined.vertices.len(), 35);
    assert_eq!(joined.triangles.len(), 47);
    assert_eq!(ids.last(), Some(&32));
    check_surface(&joined, 0xea2b_7ed1, 0x3080_70d6);
    assert_eq!(checksum(ids), 0xdad5_e01c);

    let edges = voxel::edges(&faces);
    let (retained, edges) = collapse_quads_triangulated(points.clone(), faces.clone(), edges, 0.57);
    assert_eq!(checksum(edges.into_iter().flatten()), 0xd1ab_4fd1);
    let (triangles, ids) = collapse_quads(points, faces, 0.57, true);
    assert_eq!(retained.vertices, triangles.vertices);
    assert_eq!(retained.triangles, triangles.triangles);
    assert_eq!(triangles.vertices, joined.vertices);
    assert!(ids.into_iter().eq(0..47));
    check_surface(&triangles, 0xea2b_7ed1, 0x9ae7_82ee);
}

#[test]
fn explicit_triangulation_keeps_edge_order_for_later_modifiers() {
    let (vertices, faces) = grid(false);
    let mut edges = voxel::edges(&faces);
    let triangles = triangulate(&vertices, &faces, &mut edges);
    assert_eq!(checksum(edges.iter().flatten().copied()), 0xa92b_3fb0);
    assert_eq!(checksum(triangles.iter().flatten().copied()), 0x70c6_0709);
    let (mesh, edges) = collapse_with_edges(
        Surface {
            vertices,
            triangles,
        },
        edges,
        0.57,
    );
    check_surface(&mesh, 0xe91b_dade, 0x4900_f794);
    assert_eq!(checksum(edges.into_iter().flatten()), 0x801f_965f);
}

#[test]
fn coplanar_ties_have_deterministic_priority() {
    let (points, faces) = grid(true);
    let (mesh, ids) = collapse_quads(points, faces, 0.38, false);
    assert_eq!(mesh.triangles.len(), 31);
    assert!(mesh.vertices.iter().all(|p| p[2] == 0.));
    check_surface(&mesh, 0xf052_f70f, 0x1cd5_2aea);
    assert_eq!(checksum(ids), 0xd715_1695);
}

#[test]
fn closed_torus_stops_before_pinching_the_hole() {
    let mut points = Vec::new();
    let mut faces = Vec::new();
    // Integer points on two radius-five circles, with a 3:1 major/minor ratio.
    let ring = [
        (5, 0),
        (4, 3),
        (0, 5),
        (-4, 3),
        (-5, 0),
        (-4, -3),
        (0, -5),
        (4, -3),
    ];
    let section = [(5, 0), (3, 4), (-3, 4), (-5, 0), (-3, -4), (3, -4)];
    for (i, (x, y)) in ring.into_iter().enumerate() {
        for (j, (r, z)) in section.into_iter().enumerate() {
            let scale = (15 + r) as f32 / 32.;
            points.push([x as f32 * scale, y as f32 * scale, z as f32 / 8.]);
            let vertex = |u: usize, v: usize| ((u % 8) * 6 + v % 6) as u32;
            faces.push([
                vertex(i, j),
                vertex(i + 1, j),
                vertex(i + 1, j + 1),
                vertex(i, j + 1),
            ]);
        }
    }
    let (mesh, _) = collapse_quads(points, faces, 0.125, false);
    assert_eq!((mesh.vertices.len(), mesh.triangles.len()), (9, 18));
    assert_eq!(voxel::edges(&mesh.triangles).len(), 27);
    check_surface(&mesh, 0x467f_0175, 0xecf0_3a33);
}

#[test]
fn non_manifold_edge_pins_its_endpoints() {
    let vertices = vec![
        [0., 0., 1.],
        [0., 0., -1.],
        [1., 0., 0.],
        [0., 1., 0.],
        [-1., 0., 0.],
        [0., -1., 0.],
    ];
    let triangles = vec![[0, 1, 2], [1, 0, 3], [0, 1, 4], [1, 0, 5]];
    let mesh = collapse(
        Surface {
            vertices: vertices.clone(),
            triangles: triangles.clone(),
        },
        0.,
    );
    assert_eq!(mesh.vertices, vertices);
    assert_eq!(mesh.triangles, triangles);
}

#[test]
fn full_ratio_keeps_original_quads_and_corner_order() {
    let (points, faces) = grid(false);
    let (mesh, ids) = collapse_quads(points.clone(), faces, 1., true);
    assert_eq!(mesh.vertices, points);
    assert!(ids.into_iter().eq((0..42).flat_map(|i| [i, i])));
    check_surface(&mesh, 0xbf22_81e5, 0xc86d_3acd);
}
