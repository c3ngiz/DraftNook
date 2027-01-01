//! Automatic updates for packaged builds only. Helpers run outside the install
//! directory. The editor keeps a shared lock for the lifetime of each window.
mod animation;
mod download;
mod github;
mod install;
mod macos;
mod splash;
mod verify;
mod windows;

use std::ffi::OsString;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use install::Install;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const HELPER: &str = "--draftnook-install";
const RESTART: &str = "--draftnook-updated";
const FALLBACK: &str = "--draftnook-restored";
const KEY: &str = include_str!("../../assets/update-key.b64");

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
enum Package {
    Installed,
    Portable,
    Mac,
}

enum Progress {
    Position(std::sync::mpsc::Sender<Option<eframe::egui::Pos2>>),
    Reduced,
    Target(String),
    Checking,
    Downloading(u64, Option<u64>),
    Verifying,
    Installing,
    Starting,
    Failed,
}

fn quiet(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd
}

fn reduced_motion() -> bool {
    if cfg!(target_os = "macos") {
        quiet("/usr/bin/defaults")
            .args(["read", "com.apple.universalaccess", "reduceMotion"])
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"1"))
    } else if cfg!(windows) {
        quiet(r"C:\Windows\System32\reg.exe")
            .args([
                "query",
                r"HKCU\Control Panel\Desktop\WindowMetrics",
                "/v",
                "MinAnimate",
            ])
            .output()
            .is_ok_and(|o| {
                o.status.success()
                    && String::from_utf8_lossy(&o.stdout).split_whitespace().last() == Some("0")
            })
    } else {
        false
    }
}

pub enum Launch {
    Exit,
    Editor(Option<Session>),
}

pub struct Session {
    lock: File,
    app: Install,
    restarted: bool,
    interrupted: bool,
}

impl Session {
    // Called after the editor and GPU have initialized, before opening files.
    pub fn ready(&self) -> Result<()> {
        if self.restarted {
            fs::write(self.app.root.join("ready"), VERSION)?;
            self.lock.lock_shared()?;
        }
        if self.interrupted
            && let Err(e) = self.app.finish()
        {
            eprintln!("Update recovery needs attention: {e}");
        }
        Ok(())
    }
}

pub fn startup(gallery: bool) -> Launch {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if cfg!(debug_assertions) && args.first().is_some_and(|v| v == "--preview-update") {
        let _ = splash::run(Instant::now(), Progress::Checking, None, preview);
        return Launch::Editor(None);
    }
    let packaged = option_env!("DRAFTNOOK_AUTO_UPDATE") == Some("1")
        && !cfg!(debug_assertions)
        && cfg!(any(
            all(windows, target_arch = "x86_64"),
            all(target_os = "macos", target_arch = "aarch64")
        ));
    if gallery || !packaged {
        return Launch::Editor(None);
    }
    if args.first().is_some_and(|arg| arg == HELPER) {
        if let Err(e) = helper(&args[1..]) {
            manual(&e.to_string());
        }
        return Launch::Exit;
    }
    match check(args) {
        Ok(result) => result,
        Err(e) => {
            eprintln!("Could not check for updates: {e}");
            Launch::Editor(None)
        }
    }
}

fn check(args: Vec<OsString>) -> Result<Launch> {
    let app = Install::new(std::env::current_exe()?.canonicalize()?)?;
    let lock = app.lock()?;
    if args.first().is_some_and(|arg| arg == RESTART) {
        return Ok(Launch::Editor(Some(Session {
            lock,
            app,
            restarted: true,
            interrupted: false,
        })));
    }
    let mut interrupted = false;
    if lock.try_lock().is_ok() {
        interrupted = app.pending();
        let fallback = args.first().is_some_and(|arg| arg == FALLBACK);
        // The helper acquires this second lock before the original process
        // exits. No third process can remove its staged files during handoff.
        let handoff = app.handoff()?;
        if !interrupted && !fallback && handoff.try_lock().is_ok() {
            let _ = fs::remove_file(app.helper());
            let _ = fs::remove_dir_all(app.stage());
            drop(handoff);
            let start = Instant::now();
            let exe = app.exe.clone();
            let result = splash::run(start, Progress::Checking, None, move |report| {
                let app = Install::new(exe)?;
                if reduced_motion() {
                    report(Progress::Reduced);
                }
                // Offline launches and rate limits should be uneventful.
                let Some(update) = github::latest(|| app.package())? else {
                    report(Progress::Starting);
                    return Ok(false);
                };
                report(Progress::Target(update.version.to_string()));
                let dir = app.stage();
                fs::create_dir(&dir)?;
                let key = STANDARD.decode(KEY.trim())?;
                download::stage(&dir, &update, &key, &report)?;
                report(Progress::Installing);
                let helper = app.helper();
                let mut copy = File::create_new(&helper)?;
                let mut source = File::open(&app.exe)?;
                std::io::copy(&mut source, &mut copy)?;
                #[cfg(unix)]
                copy.set_permissions(source.metadata()?.permissions())?;
                drop(copy);
                let epoch = SystemTime::now()
                    .duration_since(UNIX_EPOCH)?
                    .saturating_sub(start.elapsed());
                let (tx, rx) = std::sync::mpsc::channel();
                report(Progress::Position(tx));
                let origin = rx
                    .recv_timeout(Duration::from_millis(150))
                    .ok()
                    .flatten()
                    .map(|p| format!("{},{}", p.x, p.y))
                    .unwrap_or_default();
                let mut child = Command::new(&helper)
                    .arg(HELPER)
                    .arg(&app.exe)
                    .arg(format!("v{}", update.version))
                    .arg(epoch.as_millis().to_string())
                    .arg(origin)
                    .args(args)
                    .spawn()?;
                let launched = Instant::now();
                while !dir.join("handoff").is_file() {
                    if child.try_wait()?.is_some() {
                        return Err("The update helper stopped before installation".into());
                    }
                    if launched.elapsed() > Duration::from_secs(15) {
                        child.kill()?;
                        child.wait()?;
                        return Err("The update helper could not start".into());
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Ok(true)
            });
            match result {
                Ok(true) => return Ok(Launch::Exit),
                Ok(false) => {}
                Err(e) => {
                    let _ = fs::remove_dir_all(app.stage());
                    manual(&e.to_string());
                }
            }
        }
        lock.unlock()?;
    }
    lock.lock_shared()?;
    Ok(Launch::Editor(Some(Session {
        app,
        lock,
        restarted: false,
        interrupted,
    })))
}

fn helper(params: &[OsString]) -> Result<()> {
    let [path, tag, epoch, origin, args @ ..] = params else {
        return Err("Missing installation arguments".into());
    };
    let app = Install::new(PathBuf::from(path).canonicalize()?)?;
    if app.helper().canonicalize()? != std::env::current_exe()?.canonicalize()?
        || verify::digest(&app.exe)? != verify::digest(&app.helper())?
    {
        return Err("The installation changed during the update".into());
    }
    let version = github::newer(&tag.to_string_lossy(), VERSION).ok_or("Invalid target version")?;
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .saturating_sub(Duration::from_millis(epoch.to_string_lossy().parse()?));
    let now = Instant::now();
    let start = now.checked_sub(elapsed).unwrap_or(now);
    let exe = app.exe.clone();
    let relaunch = args.to_vec();
    let position = origin
        .to_str()
        .and_then(|v| v.split_once(','))
        .and_then(|(x, y)| {
            let p = eframe::egui::pos2(x.parse().ok()?, y.parse().ok()?);
            p.is_finite().then_some(p)
        });
    let result = splash::run(start, Progress::Installing, position, move |report| {
        report(Progress::Target(version.to_string()));
        if reduced_motion() {
            report(Progress::Reduced);
        }
        let lock = app.lock()?;
        let handoff = app.handoff()?;
        handoff.try_lock()?;
        File::create_new(app.stage().join("handoff"))?;
        let waited = Instant::now();
        while lock.try_lock().is_err() {
            if waited.elapsed() > Duration::from_secs(8) {
                return Err("Close other DraftNook windows to update".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if app.pending() {
            return Err("Previous update needs recovery".into());
        }
        if verify::digest(&app.exe)? != verify::digest(&app.helper())? {
            return Err("The application changed before installation".into());
        }
        let package = app.package()?;
        app.apply(
            package,
            &version,
            &STANDARD.decode(KEY.trim())?,
            &relaunch,
            report,
        )
    });
    if let Err(e) = result {
        Command::new(exe).arg(FALLBACK).args(args).spawn()?;
        return Err(e);
    }
    Ok(())
}

fn manual(reason: &str) {
    let message = format!(
        "{reason}\n\nYou can install DraftNook manually in a writable folder. Open the GitHub release page?"
    );
    let answer = rfd::MessageDialog::new()
        .set_title("DraftNook update")
        .set_description(message)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if answer == rfd::MessageDialogResult::Yes {
        let _ = webbrowser::open("https://github.com/c3ngiz/DraftNook/releases/latest");
    }
}

/// Offline visual smoke test for development builds.
fn preview(report: &dyn Fn(Progress)) -> Result<()> {
    if reduced_motion() {
        report(Progress::Reduced);
    }
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    wait(1500);
    report(Progress::Target("0.3.1".into()));
    for n in 0..100 {
        report(Progress::Downloading(n, Some(100)));
        wait(30);
    }
    report(Progress::Verifying);
    wait(1200);
    report(Progress::Installing);
    wait(2250);
    report(Progress::Starting);
    wait(1050);
    Ok(())
}
