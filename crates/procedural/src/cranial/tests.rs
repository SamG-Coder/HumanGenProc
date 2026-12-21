use super::*;

#[test]
fn directional_basis_preserves_constraints() {
    for direction in [
        DVec3::X,
        DVec3::NEG_Y,
        DVec3::Z,
        DVec3::new(2., -3., 5.).normalize(),
    ] {
        let mut sum = 0.;
        let mut moment = 0.;
        Field::cells(direction, |i, w, d| {
            assert!(i < WIDTH.pow(3));
            assert!(w >= 0.);
            sum += w;
            moment += w * d;
        });
        assert!((sum - 1.).abs() < 1e-12);
        assert!((moment - 1.).abs() < 1e-12);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private rest assembly"]
fn rest_fit_respects_rigid_parts_nerve_roots_and_inner_table() {
    let mut body = crate::reference();
    let before = body.meshes.clone();
    let origin = centre(&body).unwrap();
    fit(&mut body).unwrap();
    let vault = Vault::new(before.iter().find(|m| m.name == "Cranium").unwrap(), origin).unwrap();
    let mut changed = 0;
    let mut constrained = 0;
    let mut anchored = 0;
    let mut original_outside = 0;
    for (a, b) in before.iter().zip(&body.meshes) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.triangles, b.triangles);
        assert_eq!(a.material_slots, b.material_slots);
        assert_eq!(a.vertices.len(), b.vertices.len());
        if !selected(a) || a.name.starts_with("Optic") || !a.layer.starts_with("T07") {
            assert_eq!(a.vertices, b.vertices, "{}", a.name);
            continue;
        }
        changed += usize::from(a.vertices != b.vertices);
        for (&v, &new) in a.vertices.iter().zip(&b.vertices) {
            let starting = point(v);
            let delta = point(new) - origin;
            assert!(delta.is_finite());
            let w = weight(a, starting.y);
            if w == 0. {
                assert_eq!(v, new);
                anchored += usize::from(a.name.starts_with("Meningeal"));
            }
            if w == 1. {
                let wall = vault.distance(delta.normalize());
                if wall.is_finite() {
                    constrained += 1;
                    original_outside += usize::from((starting - origin).length() > wall);
                    assert!(
                        delta.length() + CLEARANCE - 1e-5 <= wall,
                        "{} with clearance {}",
                        a.name,
                        wall - delta.length()
                    );
                }
            }
        }
    }
    assert_eq!(changed, 253);
    assert!(
        constrained > 315_000 && original_outside > 40_000,
        "{constrained} constrained, {original_outside} originally outside"
    );
    assert!(anchored > 0);
}
