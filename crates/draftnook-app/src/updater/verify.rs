//! The pinned key authenticates the complete checksum file, including the versioned names.
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use super::Result;
use ring::signature::{ED25519, UnparsedPublicKey};
use sha2::{Digest, Sha256};

pub(super) const SUMS: &str = "SHA256SUMS.txt";
pub(super) const SIGNATURE: &str = "SHA256SUMS.txt.sig";
pub(super) const MAX_SUMS: u64 = 8192;

pub(super) struct Manifest(String);

impl Manifest {
    pub fn load(dir: &Path, key: &[u8]) -> Result<Self> {
        let read = |file: &str, limit| -> Result<Vec<u8>> {
            let mut data = Vec::new();
            File::open(dir.join(file))?
                .take(limit + 1)
                .read_to_end(&mut data)?;
            if data.len() as u64 > limit {
                return Err("Oversized signature or checksum file".into());
            }
            Ok(data)
        };
        let bytes = read(SUMS, MAX_SUMS)?;
        let signature = read(SIGNATURE, 64)?;
        UnparsedPublicKey::new(&ED25519, key)
            .verify(&bytes, &signature)
            .map_err(|_| "The update signature is invalid")?;
        Ok(Self(String::from_utf8(bytes)?))
    }

    pub fn check(&self, path: &Path, name: &str) -> Result<()> {
        let mut hashes = self.0.lines().filter_map(|line| {
            let (hash, file) = line.split_once("  ")?;
            (file == name).then_some(hash)
        });
        let hash = hashes.next().ok_or("Missing signed package checksum")?;
        if hashes.next().is_some() || hash != digest(path)? {
            return Err("The update does not match the signed checksum".into());
        }
        Ok(())
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    let mut file = File::open(path)?;
    let mut block = [0; 65536];
    loop {
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    Ok(hex(&hash.finalize()))
}

pub(super) fn save(dir: &Path, name: &str, mut input: impl Read) -> Result<()> {
    let mut file = File::create_new(dir.join(name))?;
    std::io::copy(&mut input, &mut file)?;
    file.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    #[test]
    fn rejects_tampering_and_ambiguous_checksums() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).expect("test key");
        let public = key.public_key().as_ref();
        let file = dir.join("app");
        std::fs::write(&file, b"example")?;
        let line = format!("{}  app\n", digest(&file)?);
        assert!(Manifest::load(dir, public).is_err());
        let sign = |bytes: &[u8]| -> Result<()> {
            std::fs::write(dir.join(SUMS), bytes)?;
            std::fs::write(dir.join(SIGNATURE), key.sign(bytes).as_ref())?;
            Ok(())
        };
        sign(line.as_bytes())?;
        let manifest = Manifest::load(dir, public)?;
        manifest.check(&file, "app")?;
        assert!(manifest.check(&file, "older").is_err());
        assert!(Manifest::load(dir, &[1; 32]).is_err());
        sign(line.repeat(2).as_bytes())?;
        assert!(Manifest::load(dir, public)?.check(&file, "app").is_err());
        std::fs::write(dir.join(SUMS), "altered")?;
        assert!(Manifest::load(dir, public).is_err());
        std::fs::write(file.as_path(), "damaged")?;
        assert!(manifest.check(&file, "app").is_err());
        Ok(())
    }
}
