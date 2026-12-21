//! Local interchange only. Existing exports are never overwritten.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        env,
        fs::File,
        io::{BufWriter, Write},
        path::Path,
    };
    // Declare the writer last so it closes before removing an incomplete
    // export, including on unwinding from a device or shader error.
    struct Partial<'a>(&'a Path, bool);
    impl Drop for Partial<'_> {
        fn drop(&mut self) {
            if !self.1
                && let Err(error) = std::fs::remove_file(self.0)
            {
                eprintln!("Could not remove incomplete output: {error}");
            }
        }
    }
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    let short = args.last().is_some_and(|a| a == "--short-cover");
    if short {
        args.pop();
    }
    let [source, preset, out] = args.as_slice() else {
        return Err(
            "Usage: export-exterior <assets/bake> <English 1..10> <new.hge> [--short-cover]".into(),
        );
    };
    let preset = preset.to_str().ok_or("Invalid preset")?.parse()?;
    let file = File::create_new(out)?;
    let mut partial = Partial(Path::new(out), false);
    let mut writer = BufWriter::new(file);
    human_host::exterior::write_english(Path::new(source), preset, short, &mut writer)?;
    writer.flush()?;
    partial.1 = true;
    Ok(())
}
#[cfg(target_arch = "wasm32")]
fn main() {}
