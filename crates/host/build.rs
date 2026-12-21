//! The fixed offline GLB requires the archived coordinates and hierarchy.
//! Keep those CSV fields verbatim. Region labels and notes are never exported.
use std::{env, fs, path::PathBuf};

fn main() {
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
