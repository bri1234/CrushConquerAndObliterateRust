//! Verify all required GLBs before opening a window. No model search or conversion.
use bevy::asset::AssetPlugin;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// Each line records a SHA-256 digest, a runtime path and the original export.
const MANIFEST: &str = include_str!("../assets.sha256");

/// An installed bundle always takes precedence over inherited developer settings.
fn root() -> io::Result<PathBuf> {
    let mut dir = env::current_exe()?;
    dir.pop();
    if !dir.join("assets").is_dir()
        && !dir.join("assets.sha256").exists()
        && let Some(base) =
            env::var_os("BEVY_ASSET_ROOT").or_else(|| env::var_os("CARGO_MANIFEST_DIR"))
    {
        dir = PathBuf::from(base);
    }
    Ok(dir.join("assets"))
}

/// Fail on missing or stale exports before running a simulation with invisible units.
fn verify(base: &Path) -> io::Result<()> {
    for line in MANIFEST.lines() {
        let mut fields = line.split_whitespace();
        let digest = fields.next().unwrap();
        let path = base.join(fields.next().unwrap());
        let bytes = fs::read(&path).map_err(|e| {
            io::Error::new(e.kind(), format!("Cannot read {}: {e}", path.display()))
        })?;
        if format!("{:x}", Sha256::digest(bytes)) != digest {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Asset checksum mismatch: {}", path.display()),
            ));
        }
    }
    Ok(())
}

/// Use the exact same absolute path for validation and Bevy's file reader.
pub fn plugin() -> io::Result<AssetPlugin> {
    let path = root()?.canonicalize()?;
    verify(&path)?;
    Ok(AssetPlugin {
        file_path: path.into_os_string().into_string().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Asset directory must be Unicode",
            )
        })?,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exports_match_release_manifest() {
        verify(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap();
        assert_eq!(MANIFEST.lines().count(), 6);
    }
    #[test]
    fn missing_exports_are_reported() {
        let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("missing-models");
        assert_eq!(
            verify(&missing).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
