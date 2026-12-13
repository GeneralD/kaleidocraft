//! macOS only asks for camera access (and lists an app under Privacy & Security > Camera)
//! for a real app bundle that is started through the system. When the program is started
//! some other way (from a terminal, or by another program), it wraps itself in a small
//! app bundle, starts that through the system and waits for it.

#[cfg(target_os = "macos")]
pub fn relaunch_as_bundle(args: &[String]) -> bool {
    use std::path::PathBuf;
    use std::process::Command;

    if std::env::var("KALEIDOCRAFT_NO_RELAUNCH").is_ok() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    if exe.to_string_lossy().contains(".app/Contents/MacOS") {
        return false; // already running as an app
    }
    let Some(base) = dirs::data_dir() else { return false };
    let app: PathBuf = base.join("kaleidocraft").join("KaleidoCraft.app");
    let inner = app.join("Contents/MacOS/kaleidocraft");
    let plist = app.join("Contents/Info.plist");

    let fresh = match (std::fs::metadata(&exe), std::fs::metadata(&inner)) {
        (Ok(a), Ok(b)) => a.len() == b.len() && a.modified().ok() <= b.modified().ok(),
        _ => false,
    };
    if !fresh || !plist.exists() {
        let _ = std::fs::remove_dir_all(&app);
        let resources = app.join("Contents/Resources");
        if std::fs::create_dir_all(app.join("Contents/MacOS")).is_err() || std::fs::create_dir_all(&resources).is_err() {
            return false;
        }
        if std::fs::copy(&exe, &inner).is_err()
            || std::fs::write(&plist, INFO_PLIST).is_err()
            || std::fs::write(resources.join("KaleidoCraft.icns"), ICON).is_err()
        {
            return false;
        }
        let signed = Command::new("/usr/bin/codesign")
            .args(["--force", "--deep", "--sign", "-"])
            .arg(&app)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !signed {
            return false;
        }
    }
    // -n: new instance, -W: wait until the app quits (so the caller still sees a running program)
    let mut cmd = Command::new("/usr/bin/open");
    cmd.args(["-n", "-W"]).arg(&app);
    if args.len() > 1 {
        cmd.arg("--args").args(&args[1..]);
    }
    matches!(cmd.status(), Ok(s) if s.success())
}

#[cfg(not(target_os = "macos"))]
pub fn relaunch_as_bundle(_args: &[String]) -> bool {
    false
}

/// The same description `make_app.sh` copies into the app it builds.
#[cfg(target_os = "macos")]
const INFO_PLIST: &str = include_str!("../Info.plist");

#[cfg(target_os = "macos")]
const ICON: &[u8] = include_bytes!("../assets/icon/KaleidoCraft.icns");
