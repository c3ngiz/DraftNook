//! Discovery is anonymous. Never follow a download URL supplied by release metadata.
use std::io::Read;
use std::time::Duration;

use semver::Version;
use serde::Deserialize;

use super::{Package, Result, VERSION};

const API: &str = "https://api.github.com/repos/c3ngiz/DraftNook/releases/latest";
const DOWNLOADS: &str = "https://github.com/c3ngiz/DraftNook/releases/download";
pub(super) const MAX_BYTES: u64 = 256 * 1024 * 1024;
pub(super) const DISCOVERY: Duration = Duration::from_secs(2);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: Option<u64>,
}

#[derive(Debug)]
pub(super) struct Update {
    pub version: Version,
    pub size: Option<u64>,
    pub package: Package,
}

impl Package {
    pub(super) fn filename(self, version: &Version) -> String {
        let suffix = match self {
            Self::Portable => "windows-x64.exe",
            Self::Installed => "windows-x64-setup.exe",
            Self::Mac => "macos-arm64.app.zip",
        };
        format!("DraftNook-{version}-{suffix}")
    }
}

pub(super) fn newer(tag: &str, current: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v')?).ok()?;
    (v.pre.is_empty() && v.build.is_empty() && v > Version::parse(current).ok()?).then_some(v)
}

fn select(
    bytes: &[u8],
    package: impl FnOnce() -> Result<Package>,
    current: &str,
) -> Result<Option<Update>> {
    let release: Release = serde_json::from_slice(bytes)?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let Some(version) = newer(&release.tag_name, current) else {
        return Ok(None);
    };
    let package = package()?;
    let filename = package.filename(&version);
    let mut matching = release.assets.iter().filter(|a| a.name == filename);
    let size = matching.next().ok_or("Missing update package")?.size;
    if matching.next().is_some() || size.is_some_and(|n| !(1..=MAX_BYTES).contains(&n)) {
        return Err("Invalid update package metadata".into());
    }
    Ok(Some(Update {
        version,
        size,
        package,
    }))
}

fn request(url: &str, limit: u64, timeout: Duration) -> Result<impl Read + use<>> {
    let response = ureq::get(url)
        .header(
            "User-Agent",
            concat!("DraftNook/", env!("CARGO_PKG_VERSION")),
        )
        .config()
        .https_only(true)
        .timeout_global(Some(timeout))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .build()
        .call()?;
    if response.status() != 200 {
        return Err("Unexpected server response".into());
    }
    Ok(response
        .into_body()
        .into_with_config()
        .limit(limit)
        .reader())
}

pub(super) fn latest(package: impl FnOnce() -> Result<Package>) -> Result<Option<Update>> {
    // A resolver can outlive the HTTP timeout. Late results cannot start an update.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Ok(mut body) = request(API, 512 * 1024, DISCOVERY)
            && body.read_to_end(&mut bytes).is_ok()
        {
            let _ = tx.send(bytes);
        }
    });
    let Ok(bytes) = rx.recv_timeout(DISCOVERY) else {
        return Ok(None);
    };
    select(&bytes, package, VERSION)
}

pub(super) fn asset(v: &Version, name: &str, limit: u64) -> Result<impl Read + use<>> {
    let seconds = if limit == MAX_BYTES { 300 } else { 15 };
    request(
        &format!("{DOWNLOADS}/v{v}/{name}"),
        limit,
        Duration::from_secs(seconds),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_upgrades_only() {
        for tag in [
            "v0.2.9",
            "v0.2.8",
            "v0.3.0-beta.1",
            "Release",
            "v3.0.0+build",
            "2.0.0",
            "v1.0",
        ] {
            assert!(newer(tag, "0.2.9").is_none());
        }
        assert_eq!(newer("v0.2.10", "0.2.9"), Some(Version::new(0, 2, 10)));
    }

    #[test]
    fn select_only_one_matching_platform_asset() {
        let mut r = serde_json::json!({"tag_name":"v1.2.3","draft":false,"prerelease":false,
          "assets":[{"name":"DraftNook-1.2.3-windows-x64.exe","size":10},
                    {"name":"DraftNook-1.2.3-windows-x64-setup.exe","size":20},
                    {"name":"DraftNook-1.2.3-macos-arm64.app.zip","size":30}]});
        let read = |r: &serde_json::Value, p| select(r.to_string().as_bytes(), || Ok(p), "0.1.1");
        for (p, n) in [
            (Package::Portable, 10),
            (Package::Installed, 20),
            (Package::Mac, 30),
        ] {
            assert_eq!(
                read(&r, p).expect("release").expect("upgrade").size,
                Some(n)
            );
        }
        r["draft"] = true.into();
        assert!(read(&r, Package::Mac).expect("draft").is_none());
        r["draft"] = false.into();
        r["prerelease"] = true.into();
        assert!(read(&r, Package::Portable).expect("pre").is_none());
        r["prerelease"] = false.into();
        r["assets"][2] = r["assets"][0].clone();
        assert!(read(&r, Package::Mac).is_err());
        assert!(read(&r, Package::Portable).is_err());
        assert!(select(b"{", || Ok(Package::Mac), "1.0.0").is_err());
    }
}
