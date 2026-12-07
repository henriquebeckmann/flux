//! Embeds the bundled Lucide icons (`assets/lucide/icons/*.svg`) as `LUCIDE_ICONS`, sorted by name.

use std::{env, fs, path::PathBuf};

fn main() {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/lucide/icons");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".svg").map(String::from))
        .collect();
    names.sort();
    let body: String = names.iter().map(|n| format!("    ({n:?}, include_bytes!({:?})),\n", dir.join(format!("{n}.svg")).display().to_string())).collect();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("lucide_icons.rs");
    fs::write(out, format!("pub static LUCIDE_ICONS: &[(&str, &[u8])] = &[\n{body}];\n")).unwrap();
}
