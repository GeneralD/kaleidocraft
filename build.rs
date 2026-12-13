use std::fmt::Write as _;
use std::path::Path;

/// Folders under `assets/builtin/`, in the order the app shows them.
const CATEGORIES: [&str; 6] = ["color", "film", "glitch", "art", "warp", "mood"];
/// Folders under `assets/backgrounds/`, in the order the app shows them.
const SCENE_KINDS: [&str; 4] = ["nature", "city", "room", "fantasy"];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = std::env::var("CARGO_MANIFEST_DIR")?;
    // On macOS a bare program has no Info.plist, so the system cannot ask for camera access.
    // Embedding one in the program lets the permission question appear.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-sectcreate,__TEXT,__info_plist,{manifest}/Info.plist");
        println!("cargo:rerun-if-changed=Info.plist");
    }
    builtin_filters(&manifest)?;
    scenes(&manifest)
}

/// The files with this extension in a folder, by name, as (name without extension, path).
fn files(dir: &Path, extension: &str) -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut paths: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == extension)).collect();
    paths.sort();
    paths.iter().map(|p| Ok((p.file_stem().and_then(|s| s.to_str()).ok_or("a file name is not text")?.to_string(), p.display().to_string()))).collect()
}

/// Write `const NAME` with one (folder, name, contents) entry per file.
fn embed(manifest: &str, root: &str, folders: &[&str], extension: &str, head: &str, include: &str, to: &str) -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(manifest).join(root);
    println!("cargo:rerun-if-changed={}", root.display());
    let mut list = format!("{head} = &[\n");
    for folder in folders {
        for (id, path) in files(&root.join(folder), extension)? {
            writeln!(list, "    ({folder:?}, {id:?}, {include}!({path:?})),")?;
        }
    }
    list.push_str("];\n");
    std::fs::write(Path::new(&std::env::var("OUT_DIR")?).join(to), list)?;
    Ok(())
}

/// Put every `assets/builtin/<category>/<id>.glsl` into the program, so adding a filter is
/// just adding a file.
fn builtin_filters(manifest: &str) -> Result<(), Box<dyn std::error::Error>> {
    embed(manifest, "assets/builtin", &CATEGORIES, "glsl", "pub const BUILTINS: &[(&str, &str, &str)]", "include_str", "builtins.rs")
}

/// The same for `assets/backgrounds/<kind>/<id>.jpg`.
fn scenes(manifest: &str) -> Result<(), Box<dyn std::error::Error>> {
    embed(manifest, "assets/backgrounds", &SCENE_KINDS, "jpg", "pub const SCENES: &[(&str, &str, &[u8])]", "include_bytes", "scenes.rs")
}
