//! The studio only loads composition states. Keep their integrity pins without
//! linking the unrelated motion and gaze mesh lists into the viewer.
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};

fn main() {
    generate_axes();
    println!("cargo:rerun-if-changed=src/states.json");
    let registry: Value = serde_json::from_str(include_str!("src/states.json")).unwrap();
    let mut pins = Vec::new();
    for percent in 13..=32 {
        let key = format!("fat/{percent}");
        let entry = &registry[&key];
        let sha = entry["sha256"].as_str().expect("Missing composition pin");
        assert!(sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(
            entry,
            &json!({"meshes":[57, 1000, 1001, 1652], "bytes":22_092_012, "sha256":sha}),
            "Unexpected archived layout for {key}"
        );
        pins.push((key, sha));
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("composition_pins.rs"), format!("{pins:?}")).unwrap();
}

// Share the source coordinates and hierarchy between the GLB and neutral pose.
fn generate_axes() {
    println!("cargo:rerun-if-changed=../../research/reference/PSN511-motion/checks/nodes.csv");
    let archive = include_str!("../../research/reference/PSN511-motion/checks/nodes.csv");
    let mut output = String::new();
    for row in archive.lines() {
        // The reviewed source contains quoted commas only in the trailing note.
        let fields: Vec<_> = row.splitn(11, ',').collect();
        assert_eq!(fields.len(), 11);
        assert!(fields[..10].iter().all(|s| !s.contains('"')));
        output.push_str(&fields[..3].join(","));
        output.push(',');
        output.push_str(&fields[4..10].join(","));
        output.push('\n');
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("rig-export.csv"), output).unwrap();
}
