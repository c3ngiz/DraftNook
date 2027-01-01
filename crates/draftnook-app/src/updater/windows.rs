//! Work only on the current user's installation. A renamed standalone binary
//! must never run the installer or change the registered copy.
use std::fs;
use std::path::Path;
use std::process::Command;

use super::{Package, Result, quiet};

const FILES: &[&str] = &[
    "draftnook.exe",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "THIRD_PARTY.md",
    "setup.ps1",
];

fn powershell() -> Command {
    let mut cmd = quiet(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive"]);
    cmd
}

pub(super) fn detect(exe: &Path) -> Result<Package> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return Err("Missing LOCALAPPDATA".into());
    };
    let installed = Path::new(&local).join("Programs/DraftNook/draftnook.exe");
    if installed.canonicalize().ok().as_deref() != Some(exe) {
        return Ok(Package::Portable);
    }
    let status = powershell().env("DRAFTNOOK_INSTALLED",installed)
        .args(["-Command",r#"$dir = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DraftNook' -ErrorAction Stop).InstallLocation
if (!$dir -or (Join-Path $dir 'draftnook.exe') -ne $env:DRAFTNOOK_INSTALLED) { exit 1 }"#]).status()?;
    if !status.success() {
        return Err("Windows registration is missing. Run DraftNook Setup again".into());
    }
    Ok(Package::Installed)
}

fn copy_files(from: &Path, to: &Path) -> Result<()> {
    for name in FILES {
        fs::copy(from.join(name), to.join(name))?;
    }
    Ok(())
}

pub(super) fn backup(exe: &Path, dir: &Path) -> Result<()> {
    copy_files(exe.parent().ok_or("Missing application folder")?, dir)
}

pub(super) fn install(setup: &Path) -> Result<()> {
    if !Command::new(setup).arg("/Q").status()?.success() {
        return Err("DraftNook Setup could not install this version".into());
    }
    Ok(())
}

pub(super) fn restore(exe: &Path, backup: &Path) -> Result<()> {
    copy_files(backup, exe.parent().ok_or("Missing application folder")?)?;
    // The setup script derives DisplayVersion from the executable resource.
    let status = powershell().env("DRAFTNOOK_RESTORED",exe.as_os_str().to_string_lossy().trim_start_matches(r"\\?\"))
        .args(["-Command",r#"$ErrorActionPreference='Stop'
$v=(Get-Item -LiteralPath $env:DRAFTNOOK_RESTORED).VersionInfo.ProductVersion
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DraftNook' DisplayVersion $v"#]).status()?;
    if !status.success() {
        return Err("Could not restore the Windows installation entry".into());
    }
    Ok(())
}
