//! Transaction boundary. Only the helper changes files. Until a new process
//! initializes its editor, the installation lock keeps it away from user data.
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::{Package, Progress, Result, VERSION, macos, verify, windows};

pub(super) struct Install {
    pub exe: PathBuf,
    pub root: PathBuf,
}

impl Install {
    pub fn new(exe: PathBuf) -> Result<Self> {
        let id = verify::hex(&Sha256::digest(exe.as_os_str().as_encoded_bytes()));
        let root = crate::settings::data_folder()
            .ok_or("Missing application data folder")?
            .join("updates")
            .join(&id[..24]);
        fs::create_dir_all(&root)?;
        Ok(Self { exe, root })
    }

    pub fn lock(&self) -> Result<File> {
        self.lock_file("running.lock")
    }

    pub fn handoff(&self) -> Result<File> {
        self.lock_file("handoff.lock")
    }

    fn lock_file(&self, name: &str) -> Result<File> {
        Ok(File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join(name))?)
    }

    pub fn helper(&self) -> PathBuf {
        self.root.join(if cfg!(windows) {
            "updater.exe"
        } else {
            "updater"
        })
    }

    pub fn stage(&self) -> PathBuf {
        self.root.join("stage")
    }

    pub fn package(&self) -> Result<Package> {
        if cfg!(target_os = "macos") {
            macos::bundle(&self.exe)?;
            Ok(Package::Mac)
        } else {
            windows::detect(&self.exe)
        }
    }

    fn destination(&self, package: Package) -> Result<&Path> {
        let app = match package {
            Package::Mac => macos::bundle(&self.exe)?,
            _ => &self.exe,
        };
        app.parent()
            .ok_or_else(|| "Missing application folder".into())
    }

    fn journal(&self) -> PathBuf {
        self.root.join("pending.json")
    }

    pub fn pending(&self) -> bool {
        self.journal().exists()
    }

    // On power loss either the old or the new executable is still at the
    // original path. Retire a stale backup only after that copy has started.
    pub fn finish(&self) -> Result<()> {
        let record: Record = serde_json::from_slice(&fs::read(self.journal())?)?;
        if record.from != VERSION && record.to != VERSION {
            return Err("Unexpected interrupted update version".into());
        }
        if record.backup.starts_with(".draftnook-")
            && Path::new(&record.backup).file_name() == Some(record.backup.as_ref())
        {
            let dir = self.destination(record.package)?.join(&record.backup);
            if dir.exists() && fs::read_to_string(dir.join("owner"))? == self.root.to_string_lossy()
            {
                fs::remove_dir_all(dir)?;
            }
        }
        fs::remove_file(self.journal())?;
        Ok(())
    }

    pub fn apply(
        &self,
        package: Package,
        target: &Version,
        key: &[u8],
        args: &[OsString],
        report: &dyn Fn(Progress),
    ) -> Result<()> {
        let dir = self.stage();
        let name = package.filename(target);
        let payload = dir.join(&name);
        let signed = verify::Manifest::load(&dir, key)?;
        signed.check(&payload, &name)?;
        let backup = tempfile::Builder::new()
            .prefix(".draftnook-")
            .tempdir_in(self.destination(package)?)?;
        let path = backup.path();
        fs::write(path.join("owner"), self.root.to_string_lossy().as_bytes())?;
        match package {
            Package::Installed => windows::backup(&self.exe, path)?,
            Package::Portable => {
                fs::copy(&self.exe, path.join("previous"))?;
                let next = path.join("next");
                fs::copy(&payload, &next)?;
                signed.check(&next, &name)?;
            }
            Package::Mac => macos::prepare(&payload, path, &target.to_string())?,
        }
        let record = Record {
            from: VERSION.into(),
            to: target.to_string(),
            package,
            backup: path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("Missing backup name")?
                .into(),
        };
        draftnook_file::save_json(&record, &self.journal())?;
        let backup = backup.keep();
        let result = match package {
            Package::Installed => windows::install(&payload)
                .and_then(|()| signed.check(&self.exe, &Package::Portable.filename(target))),
            Package::Portable => fs::rename(backup.join("next"), &self.exe).map_err(Into::into),
            Package::Mac => macos::swap(&self.exe, &backup),
        };
        if let Err(error) = result {
            // The single rename/exchange either succeeded or changed nothing.
            // Setup, in contrast, may have already copied some of its files.
            if package == Package::Installed {
                windows::restore(&self.exe, &backup)?;
            }
            self.finish()?;
            return Err(error);
        }
        report(Progress::Starting);
        if let Err(error) = self.launch_and_confirm(target, args) {
            match package {
                Package::Installed => windows::restore(&self.exe, &backup)?,
                Package::Portable => fs::rename(backup.join("previous"), &self.exe)?,
                Package::Mac => macos::swap(&self.exe, &backup)?,
            }
            self.finish()?;
            return Err(error);
        }
        // A cleanup error must never cause a second launch.
        let _ = self.finish();
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }

    fn launch_and_confirm(&self, version: &Version, args: &[OsString]) -> Result<()> {
        let ready = self.root.join("ready");
        if ready.exists() {
            fs::remove_file(&ready)?;
        }
        let mut child = Command::new(&self.exe)
            .arg(super::RESTART)
            .args(args)
            .spawn()?;
        let expected = version.to_string();
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                return Err(
                    format!("Updated application stopped during startup ({status})").into(),
                );
            }
            if fs::read_to_string(&ready).is_ok_and(|v| v == expected) {
                let _ = fs::remove_file(ready);
                return Ok(());
            }
            if started.elapsed() >= Duration::from_secs(30) {
                // The new process waits for our lock before opening any designs.
                child.kill()?;
                child.wait()?;
                return Err("The new version could not start in 30 seconds".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    from: String,
    to: String,
    package: Package,
    backup: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_single_instance_can_replace_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let app = Install {
            exe: tmp.path().join("renamed.exe"),
            root: tmp.path().into(),
        };
        let first = app.lock()?;
        let other = app.lock()?;
        first.lock_shared()?;
        other.try_lock_shared()?;
        assert!(app.lock()?.try_lock().is_err());
        drop((first, other));
        app.lock()?.try_lock()?;
        Ok(())
    }

    #[test]
    fn interrupted_cleanup_preserves_designs() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let app = Install {
            exe: tmp.path().join("renamed.exe"),
            root: tmp.path().into(),
        };
        let backup = tmp.path().join(".draftnook-test");
        fs::create_dir(&backup)?;
        fs::write(backup.join("owner"), app.root.to_string_lossy().as_bytes())?;
        let design = tmp.path().join("keep.dnk");
        fs::write(&design, b"original")?;
        let pending = Record {
            from: VERSION.into(),
            to: "9.0.0".into(),
            package: Package::Portable,
            backup: ".draftnook-test".into(),
        };
        draftnook_file::save_json(&pending, &app.journal())?;
        assert!(app.pending());
        app.finish()?;
        assert!(!app.pending() && !backup.exists());
        assert_eq!(fs::read(design)?, b"original");
        Ok(())
    }
}

#[cfg(test)]
mod transaction_tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn fixture(root: &Path, payload: &[u8]) -> Result<(Install, Version, Vec<u8>)> {
        let app = Install {
            exe: root.join("My renamed app.exe"),
            root: root.into(),
        };
        fs::write(&app.exe, b"previous version")?;
        fs::create_dir(app.stage())?;
        let target = Version::new(9, 8, 7);
        let name = Package::Portable.filename(&target);
        let path = app.stage().join(&name);
        fs::write(&path, payload)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        }
        let manifest = format!("{}  {name}\n", verify::digest(&path)?);
        let key = Ed25519KeyPair::from_seed_unchecked(&[12; 32]).expect("test key");
        fs::write(app.stage().join(verify::SUMS), manifest.as_bytes())?;
        fs::write(
            app.stage().join(verify::SIGNATURE),
            key.sign(manifest.as_bytes()).as_ref(),
        )?;
        Ok((app, target, key.public_key().as_ref().to_vec()))
    }

    #[test]
    fn failed_relaunch_restores_the_original_filename_and_contents() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (app, target, key) = fixture(tmp.path(), b"invalid application")?;
        let attempted = std::cell::Cell::new(false);
        let result = app.apply(Package::Portable, &target, &key, &[], &|stage| {
            if matches!(stage, Progress::Starting) {
                attempted.set(true);
            }
        });
        assert!(attempted.get() && result.is_err());
        assert_eq!(fs::read(&app.exe)?, b"previous version");
        assert!(!app.pending());
        Ok(())
    }

    #[test]
    fn changed_after_download_never_reaches_install() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (app, target, key) = fixture(tmp.path(), b"verified")?;
        fs::write(
            app.stage().join(Package::Portable.filename(&target)),
            b"changed",
        )?;
        assert!(
            app.apply(Package::Portable, &target, &key, &[], &|_| panic!(
                "untrusted update"
            ))
            .is_err()
        );
        assert_eq!(fs::read(&app.exe)?, b"previous version");
        assert!(!app.pending());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn signed_upgrade_reopens_the_requested_design_and_cleans_up() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (app, target, key) = fixture(
            tmp.path(),
            br#"#!/bin/sh
test "$1" = "--draftnook-updated" || exit 1
printf '%s' "$2" > "$(dirname "$0")/argument"
printf '9.8.7' > "$(dirname "$0")/ready"
sleep 1
"#,
        )?;
        let design = "a design with spaces.dnk";
        app.apply(Package::Portable, &target, &key, &[design.into()], &|_| {})?;
        assert_eq!(fs::read_to_string(tmp.path().join("argument"))?, design);
        assert!(app.exe.is_file());
        assert!(!app.pending() && !app.stage().exists());
        Ok(())
    }
}
