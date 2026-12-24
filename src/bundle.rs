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
    if already_bundled(&exe.to_string_lossy()) {
        return false; // already running as an app
    }
    let Some(base) = dirs::data_dir() else { return false };
    let app: PathBuf = base.join("kaleidocraft").join("KaleidoCraft.app");
    let inner = app.join("Contents/MacOS/kaleidocraft");
    let plist = app.join("Contents/Info.plist");

    let fresh = match (std::fs::metadata(&exe), std::fs::metadata(&inner)) {
        (Ok(a), Ok(b)) => fresh_copy(&a, &b),
        _ => false,
    };
    if !fresh || !plist.exists() {
        let _ = std::fs::remove_dir_all(&app);
        if !written_bundle(&app, &exe) {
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

/// Running from inside a real app already: the bundle path gives it away.
#[cfg(target_os = "macos")]
fn already_bundled(exe: &str) -> bool {
    exe.contains(".app/Contents/MacOS")
}

/// The copy inside the bundle is the same program: same size, and not older than the binary
/// that is running (a rebuilt binary copies over it again).
#[cfg(target_os = "macos")]
fn fresh_copy(exe: &std::fs::Metadata, inner: &std::fs::Metadata) -> bool {
    exe.len() == inner.len() && exe.modified().ok() <= inner.modified().ok()
}

/// A freshly written bundle, or nothing at all: a half-written one is worse than none,
/// because the next start would mistake it for a finished one — same size, description in
/// place — and keep reusing it, possibly unsigned, forever.
#[cfg(target_os = "macos")]
fn written_bundle(app: &std::path::Path, exe: &std::path::Path) -> bool {
    if write_bundle(app, exe) {
        return true;
    }
    let _ = std::fs::remove_dir_all(app);
    false
}

/// The identifier every bundle is signed under, here and in `make_app.sh`.
///
/// An ad-hoc signature with no requirement names one build by its hash (cdhash), so every
/// rebuild looks like another program to the privacy database and loses its Camera, Microphone
/// and Screen Recording grants. Naming the identifier in the designated requirement lets a later
/// build with the same identifier satisfy the grant.
///
/// Trade-off: nothing ties the identifier to a developer identity, so any ad-hoc program that
/// claims this identifier satisfies the same requirement. The test below checks the requirement
/// only; whether macOS keeps a grant across an upgrade is not tested here.
#[cfg(target_os = "macos")]
const SIGNING_IDENTIFIER: &str = "io.github.generald.kaleidocraft";

/// The bundle itself: the program copied in, its description and icon, ad-hoc signed under
/// `SIGNING_IDENTIFIER` so the system treats it as one application. Apart from
/// `relaunch_as_bundle` so a test can watch it happen in a temporary folder.
#[cfg(target_os = "macos")]
fn write_bundle(app: &std::path::Path, exe: &std::path::Path) -> bool {
    use std::process::Command;
    let inner = app.join("Contents/MacOS/kaleidocraft");
    let resources = app.join("Contents/Resources");
    if std::fs::create_dir_all(app.join("Contents/MacOS")).is_err() || std::fs::create_dir_all(&resources).is_err() {
        return false;
    }
    if std::fs::copy(exe, &inner).is_err()
        || std::fs::write(app.join("Contents/Info.plist"), INFO_PLIST).is_err()
        || std::fs::write(resources.join("KaleidoCraft.icns"), ICON).is_err()
    {
        return false;
    }
    Command::new("/usr/bin/codesign")
        .args([
            "--force",
            "--deep",
            "--sign",
            "-",
            "--identifier",
            SIGNING_IDENTIFIER,
        ])
        .arg(format!(
            "-r=designated => identifier \"{SIGNING_IDENTIFIER}\""
        ))
        .arg(app)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_path_is_recognized() {
        assert!(already_bundled("/Applications/KaleidoCraft.app/Contents/MacOS/kaleidocraft"));
        assert!(!already_bundled("/usr/local/bin/kaleidocraft"));
        assert!(!already_bundled("/Users/x/kaleidocraft.app"));
    }

    #[test]
    fn the_bundle_is_written_and_signed() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("kaleidocraft-write-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        let exe = dir.join("prog");
        std::fs::write(&exe, [1u8; 16])?;
        let app = dir.join("Test.app");
        assert!(write_bundle(&app, &exe), "the bundle writes cleanly");
        assert_eq!(std::fs::read(app.join("Contents/MacOS/kaleidocraft"))?, [1u8; 16], "the program is copied in");
        assert!(app.join("Contents/Info.plist").exists() && app.join("Contents/Resources/KaleidoCraft.icns").exists());
        // A bundle over a read-only home cannot be written, and says so.
        let ro = dir.join("ro");
        std::fs::create_dir_all(&ro)?;
        let mut perms = std::fs::metadata(&ro)?.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(0o555);
        }
        std::fs::set_permissions(&ro, perms)?;
        assert!(!write_bundle(&ro.join("Test.app"), &exe), "an unwritable home is a clean no");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&ro)?.permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&ro, perms)?;
        }
        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }

    #[test]
    fn two_different_programs_share_one_designated_requirement()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir =
            std::env::temp_dir().join(format!("kaleidocraft-requirement-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        let wanted = format!("designated => identifier \"{SIGNING_IDENTIFIER}\"");
        // Two different real programs have different hashes, but the requirement must be the same.
        for (name, program) in [("first", "/usr/bin/true"), ("second", "/bin/echo")] {
            let app = dir.join(format!("{name}.app"));
            assert!(
                write_bundle(&app, std::path::Path::new(program)),
                "the bundle writes and signs"
            );
            let out = std::process::Command::new("/usr/bin/codesign")
                .args(["-d", "-r-"])
                .arg(&app)
                .output()?;
            // codesign writes the requirement to stderr.
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                text.contains(&wanted),
                "{name}: the requirement names the identifier, not a build hash: {text}"
            );
            let verified = std::process::Command::new("/usr/bin/codesign")
                .args(["--verify", "--strict"])
                .arg(&app)
                .status()?;
            assert!(verified.success(), "{name}: the signed bundle verifies");
        }
        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("kaleidocraft-halfwrite-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        let exe = dir.join("not-a-program");
        std::fs::create_dir_all(&exe)?; // a directory cannot be copied in as the program
        let app = dir.join("Test.app");
        assert!(!write_bundle(&app, &exe), "a directory is not a program to copy");
        assert!(app.exists(), "the write failed half way: the folder was already made");
        assert!(!written_bundle(&app, &exe), "the answer is still no");
        assert!(!app.exists(), "and the half-made bundle is gone, so the next start writes it clean");
        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }

    #[test]
    fn a_copy_is_fresh_only_when_same_size_and_not_older() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("kaleidocraft-bundle-test-{}-{}", std::process::id(), line!()));
        std::fs::create_dir_all(&dir)?;
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::write(&a, [0u8; 8])?;
        std::fs::write(&b, [0u8; 8])?;
        let (ma, mb) = (std::fs::metadata(&a)?, std::fs::metadata(&b)?);
        assert!(fresh_copy(&ma, &mb), "same bytes written together");
        std::fs::write(&b, [0u8; 4])?;
        assert!(!fresh_copy(&ma, &std::fs::metadata(&b)?), "a different size is another program");
        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }
}
