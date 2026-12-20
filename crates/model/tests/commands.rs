use human_model::{Patch, Session};
use serde_json::{Value, json};

fn trim(id: &str, revision: u64, mm: f64) -> Value {
    json!({"v":1,"project":"chin","requestId":id,"revision":revision,
    "operations":[{"op":"trim","region":"beard.chin","maxLengthMm":mm}]})
}

fn request(id: &str, revision: u64) -> Value {
    json!({"v":1,"project":"chin","requestId":id,"revision":revision})
}

fn tiny() -> Patch {
    let mut p = Patch::synthetic();
    p.strands.truncate(3);
    p
}

#[test]
fn detached_invalid_or_ambiguous_anchors_fail() {
    let mut p = tiny();
    p.strands[0].points[0][1] += 0.0001;
    assert!(p.validate().is_err());
    let mut p = tiny();
    p.strands[0].weights[0] = f32::NAN;
    assert!(p.validate().is_err());
    let mut p = tiny();
    p.strands[0].id = p.strands[1].id;
    assert!(p.validate().is_err());
    let mut p = tiny();
    p.triangles[0] = [1, 1, 2];
    assert!(p.validate().is_err());
}

#[test]
fn real_arc_length_with_repeated_point() {
    let mut p = tiny();
    let [x, y, z] = p.strands[0].points[0];
    p.strands[0].points = vec![
        [x, y, z],
        [x, y, z],
        [x + 0.002, y, z],
        [x + 0.002, y, z + 0.004],
    ];
    let mut session = Session::new(p).unwrap();
    let result = session.dispatch("human_groom_edit", trim("a", 0, 3.), false);
    assert_eq!(result["ok"], true);
    let strand = &session.visible().strands[0];
    assert_eq!(strand.points.len(), 4);
    assert!((strand.points[3][2] - z - 0.001).abs() < 1e-7);
    assert!((strand.length_mm() - 3.).abs() < 0.0001);
}

#[test]
fn preview_apply_retry_undo_is_lossless() {
    let p = Patch::synthetic();
    let mut s = Session::new(p.clone()).unwrap();
    let preview = s.dispatch("human_groom_edit", trim("a", 0, 3.), false);
    assert_eq!(preview["changedCount"], 2636);
    for (before, after) in p.strands.iter().zip(&s.visible().strands) {
        assert_eq!(before.points[0], after.points[0]);
        assert!((after.length_mm() - 3.).abs() < 0.0001);
    }
    let mut apply = request("b", 0);
    apply["preview"] = preview["preview"].clone();
    let denied = s.dispatch("human_preview_apply", apply.clone(), false);
    assert_eq!(denied["error"]["code"], "APPROVAL_REQUIRED");
    let applied = s.dispatch("human_preview_apply", apply.clone(), true);
    assert_eq!(applied["revision"], 1);
    assert_eq!(s.dispatch("human_preview_apply", apply, true), applied);
    let stale = s.dispatch("human_undo", request("c", 0), true);
    assert_eq!(stale["error"]["code"], "STALE_REVISION");
    let undone = s.dispatch("human_undo", request("d", 1), true);
    assert_eq!(undone["revision"], 2);
    assert_eq!(s.visible(), &p);
}

#[test]
fn rejected_input_cannot_replace_preview() {
    let p = tiny();
    let mut s = Session::new(p.clone()).unwrap();
    let old = s.dispatch("human_groom_edit", trim("a", 0, 0.), false);
    assert!(s.visible().strands.iter().all(|s| s.length_mm() == 0.));
    let latest = s.dispatch("human_groom_edit", trim("b", 0, 3.), false);
    let snapshot = s.visible().clone();
    let mut apply = request("c", 0);
    apply["preview"] = old["preview"].clone();
    assert_eq!(
        s.dispatch("human_preview_apply", apply, true)["error"]["code"],
        "STALE_PREVIEW"
    );
    let mut forged = trim("d", 0, 1.);
    forged["operations"][0]["approved"] = json!(true);
    for invalid in [
        forged,
        trim("a", 0, 4.),
        trim("e", 0, -1.),
        trim("f", 0, 51.),
    ] {
        assert_eq!(s.dispatch("human_groom_edit", invalid, false)["ok"], false);
        assert_eq!(s.visible(), &snapshot);
    }
    let mut cancel = request("g", 0);
    cancel["preview"] = latest["preview"].clone();
    assert_eq!(
        s.dispatch("human_preview_cancel", cancel, false)["ok"],
        true
    );
    assert_eq!(s.visible(), &p);
}

#[test]
fn no_regrowth_or_spurious_undo() {
    let mut s = Session::new(tiny()).unwrap();
    let initial = s.dispatch("human_groom_edit", trim("a", 0, 1.), false);
    let mut apply = request("b", 0);
    apply["preview"] = initial["preview"].clone();
    assert_eq!(s.dispatch("human_preview_apply", apply, true)["ok"], true);
    let no_change = s.dispatch("human_groom_edit", trim("c", 1, 8.), false);
    assert_eq!(no_change["changedCount"], 0);
    let mut apply = request("d", 1);
    apply["preview"] = no_change["preview"].clone();
    assert_eq!(
        s.dispatch("human_preview_apply", apply, true)["error"]["code"],
        "NO_CHANGE"
    );
}

#[test]
#[ignore = "requires the local Blender patch and independent oracle"]
fn blender_oracle() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let p: Patch = serde_json::from_slice(&std::fs::read(dir.join("chin.json")).unwrap()).unwrap();
    let oracle: Value =
        serde_json::from_slice(&std::fs::read(dir.join("oracle.json")).unwrap()).unwrap();
    assert_eq!(oracle["cap_m"], 0.003);
    let mut s = Session::new(p.clone()).unwrap();
    let out = s.dispatch("human_groom_edit", trim("a", 0, 3.), false);
    assert_eq!(out["ok"], true);
    let references = oracle["strands"].as_array().unwrap();
    assert_eq!(references.len(), 2636);
    assert_eq!(p.strands.len(), references.len());
    let mut worst = 0_f64;
    for ((before, after), row) in p.strands.iter().zip(&s.visible().strands).zip(references) {
        assert_eq!(row["id"], after.id);
        assert_eq!(before.points[0], after.points[0]);
        for (strand, key) in [(before, "before_m"), (after, "after_m")] {
            let error = (strand.length_mm() - row[key].as_f64().unwrap() * 1000.).abs();
            worst = worst.max(error);
        }
        let tip = after.points.last().unwrap();
        let squared_error = tip
            .iter()
            .enumerate()
            .map(|(i, v)| (f64::from(*v) - row["tip"][i].as_f64().unwrap()).powi(2))
            .sum::<f64>();
        worst = worst.max(1000. * squared_error.sqrt());
    }
    println!(
        "{} changed, largest length or tip residual {worst} mm",
        out["changedCount"]
    );
    assert!(worst < 0.001);
    let mut apply = request("b", 0);
    apply["preview"] = out["preview"].clone();
    assert_eq!(s.dispatch("human_preview_apply", apply, true)["ok"], true);
    assert_eq!(s.dispatch("human_undo", request("c", 1), true)["ok"], true);
    assert_eq!(s.visible(), &p);
}
