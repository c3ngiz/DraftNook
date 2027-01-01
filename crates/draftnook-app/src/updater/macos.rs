//! Private Apple Silicon installations keep their ad-hoc signature. Always
//! exchange whole directories on one volume so executable inodes change.
use std::path::Path;
use std::process::Command;

use super::Result;

pub(super) fn bundle(exe: &Path) -> Result<&Path> {
    let root = exe.ancestors().nth(3).ok_or("Missing app bundle")?;
    if !exe.ends_with("Contents/MacOS/draftnook")
        || !root.extension().is_some_and(|ext| ext == "app")
    {
        return Err("Run DraftNook from an installed .app bundle".into());
    }
    Ok(root)
}

fn run(cmd: &mut Command) -> Result<String> {
    let output = cmd.output()?;
    if !output.status.success() {
        return Err(format!(
            "{} failed: {}",
            cmd.get_program().to_string_lossy(),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

pub(super) fn prepare(zip: &Path, dir: &Path, version: &str) -> Result<()> {
    run(Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(zip)
        .arg(dir))?;
    let app = dir.join("DraftNook.app");
    if !app.symlink_metadata()?.file_type().is_dir() {
        return Err("Missing DraftNook.app".into());
    }
    let plist = app.join("Contents/Info.plist");
    for (field, expected) in [
        ("CFBundleIdentifier", "com.draftnook.app"),
        ("CFBundleVersion", version),
        ("CFBundleShortVersionString", version),
        ("CFBundleExecutable", "draftnook"),
    ] {
        let value = run(Command::new("/usr/bin/plutil")
            .args(["-extract", field, "raw", "-o", "-"])
            .arg(&plist))?;
        if value != expected {
            return Err(format!("Unexpected {field} in the update").into());
        }
    }
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(&app))?;
    run(Command::new("/usr/bin/lipo")
        .arg(app.join("Contents/MacOS/draftnook"))
        .args(["-verify_arch", "arm64"]))?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn swap(exe: &Path, dir: &Path) -> Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(
        CWD,
        bundle(exe)?,
        CWD,
        dir.join("DraftNook.app"),
        RenameFlags::EXCHANGE,
    )?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(super) fn swap(_: &Path, _: &Path) -> Result<()> {
    Err("Only macOS supports app bundle updates".into())
}
