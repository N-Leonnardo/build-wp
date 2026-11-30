//! Embeds every file under `scaffold/` (the React + Node + MongoDB skeleton) so the binary can
//! write it without the source tree: `$OUT_DIR/scaffold_files.rs` lists `(relative path, bytes)`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("scaffold");
    println!("cargo:rerun-if-changed=scaffold");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files.sort();
    let mut out = String::from("/// Every skeleton file: path relative to the output folder, and its bytes.\npub const FILES: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in &files {
        println!("cargo:rerun-if-changed={}", abs.display());
        let _ = writeln!(out, "    ({rel:?}, include_bytes!({:?})),", abs.display().to_string());
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join("scaffold_files.rs");
    if let Err(e) = std::fs::write(&dest, out) {
        println!("cargo:warning=couldn't write {}: {e}", dest.display());
    }
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if matches!(entry.file_name().to_str(), Some("node_modules" | "dist" | "target" | ".git")) {
                continue;
            }
            println!("cargo:rerun-if-changed={}", path.display());
            walk(root, &path, files);
        } else if kind.is_file() {
            let Ok(rel) = path.strip_prefix(root) else { continue };
            let rel = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            // `dot-` keeps dotfiles visible to every tool that packages the crate.
            let rel = rel.split('/').map(|p| p.strip_prefix("dot-").map(|r| format!(".{r}")).unwrap_or_else(|| p.to_string())).collect::<Vec<_>>().join("/");
            files.push((rel, path));
        }
    }
}
