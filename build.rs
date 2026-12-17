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
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        captions_bridge(&manifest)?;
    }
    builtin_filters(&manifest)?;
    scenes(&manifest)
}

/// Live captions use SpeechAnalyzer (macOS 26), which only Swift can call. Build the small Swift
/// file into a static library and link it. With an SDK that lacks SpeechAnalyzer the file is built
/// as a stub that reports "not available", so the program still builds everywhere.
fn captions_bridge(manifest: &str) -> Result<(), Box<dyn std::error::Error>> {
    use std::process::Command;
    // What decides whether the bridge is the real one or the stub.
    ["KC_REQUIRE_CAPTIONS", "DEVELOPER_DIR", "SDKROOT"].iter().for_each(|name| println!("cargo:rerun-if-env-changed={name}"));
    let source = format!("{manifest}/src/captions/Captions.swift");
    println!("cargo:rerun-if-changed={source}");
    let out = std::env::var("OUT_DIR")?;
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH")?.as_str() {
        "aarch64" => "arm64",
        other => other,
    }
    .to_string();
    let library = format!("{out}/libkccaptions.a");
    let build = |stub: bool| {
        let mut cmd = Command::new("xcrun");
        cmd.args([
            "swiftc",
            "-emit-library",
            "-static",
            "-parse-as-library",
            "-O",
            "-swift-version",
            "5",
            "-module-name",
            "KCCaptions",
            "-target",
        ]);
        cmd.arg(format!("{arch}-apple-macos12.0"));
        if stub {
            cmd.args(["-D", "KC_STUB"]);
        }
        cmd.arg(&source).arg("-o").arg(&library);
        cmd.output()
    };
    let full = build(false)?;
    if !full.status.success() {
        // A release must not quietly leave the captions out.
        if std::env::var("KC_REQUIRE_CAPTIONS").is_ok() {
            return Err(format!(
                "KC_REQUIRE_CAPTIONS is set but the captions bridge did not build: {}",
                String::from_utf8_lossy(&full.stderr)
            )
            .into());
        }
        println!(
            "cargo:warning=live captions are left out: the macOS SDK has no SpeechAnalyzer ({})",
            String::from_utf8_lossy(&full.stderr)
                .lines()
                .find(|l| l.contains("error:"))
                .unwrap_or("compile failed")
                .trim()
        );
        let stub = build(true)?;
        if !stub.status.success() {
            return Err(format!(
                "the captions bridge did not build: {}",
                String::from_utf8_lossy(&stub.stderr)
            )
            .into());
        }
    }
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=kccaptions");
    // The Swift runtime ships with macOS; the toolchain folder holds the small compatibility libraries.
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    let swiftc = Command::new("xcrun").args(["--find", "swiftc"]).output()?;
    let swiftc = String::from_utf8_lossy(&swiftc.stdout).trim().to_string();
    if let Some(toolchain) = std::path::Path::new(&swiftc)
        .parent()
        .and_then(|bin| bin.parent())
    {
        println!(
            "cargo:rustc-link-search=native={}/lib/swift/macosx",
            toolchain.display()
        );
    }
    Ok(())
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
