//! Lists the bundled Lucide icons (`assets/lucide/icons/*.svg`) as `LUCIDE_NAMES`, sorted, for `is_builtin_icon`.

use std::{env, fs, path::PathBuf};

fn main() {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/lucide/icons");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".svg").map(String::from))
        .collect();
    names.sort();
    let body: String = names.iter().map(|n| format!("    {n:?},\n")).collect();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("lucide_names.rs");
    fs::write(out, format!("/// Every bundled Lucide icon name, sorted.\npub const LUCIDE_NAMES: &[&str] = &[\n{body}];\n")).unwrap();
}
