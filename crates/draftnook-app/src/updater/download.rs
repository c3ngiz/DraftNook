use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use super::github::{self, MAX_BYTES, Update};
use super::verify::{self, Manifest};
use super::{Progress, Result};

pub(super) fn stage(
    dir: &Path,
    update: &Update,
    key: &[u8],
    report: &impl Fn(Progress),
) -> Result<()> {
    let version = &update.version;
    report(Progress::Downloading(0, update.size));
    for (name, limit) in [(verify::SUMS, verify::MAX_SUMS), (verify::SIGNATURE, 64)] {
        verify::save(dir, name, github::asset(version, name, limit)?)?;
    }
    let signed = Manifest::load(dir, key)?;
    let name = update.package.filename(version);
    let path = dir.join(&name);
    let input = github::asset(version, &name, MAX_BYTES)?;
    stream(input, File::create_new(&path)?, update.size, report)?;
    report(Progress::Verifying);
    signed.check(&path, &name)
}

fn stream(
    mut input: impl Read,
    mut output: impl Write,
    size: Option<u64>,
    report: &impl Fn(Progress),
) -> Result<()> {
    let mut count = 0;
    let mut block = [0; 65536];
    loop {
        let n = input.read(&mut block)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > size.unwrap_or(MAX_BYTES).min(MAX_BYTES) {
            return Err("Update exceeds expected size".into());
        }
        output.write_all(&block[..n])?;
        report(Progress::Downloading(count, size));
    }
    if count == 0 || size.is_some_and(|n| n != count) {
        return Err("Incomplete update download".into());
    }
    output.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_bytes_and_rejects_truncated_or_oversized_downloads() {
        let bytes = vec![1; 90000];
        let last = std::cell::Cell::new(0);
        let report = |event| {
            if let Progress::Downloading(n, _) = event {
                last.set(n)
            }
        };
        for size in [None, Some(90000)] {
            let mut out = vec![];
            stream(bytes.as_slice(), &mut out, size, &report).expect("complete");
            assert_eq!(last.get(), 90000);
            assert_eq!(out, bytes);
        }
        for size in [89999, 90001] {
            assert!(stream(bytes.as_slice(), std::io::sink(), Some(size), &report).is_err());
        }
    }
}
