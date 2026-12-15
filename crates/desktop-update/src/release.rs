use crate::{Package, Result};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, Write},
    time::Duration,
};

const RELEASES: &str = "https://github.com/fecabrera/daw/releases";
const LATEST: &str = "https://api.github.com/repos/fecabrera/daw/releases/latest";
const MAX_PACKAGE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct Latest {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    state: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub version: Version,
    pub file: String,
    url: String,
    size: u64,
    digest: [u8; 32],
}

fn agent(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(4)
        .timeout_global(Some(timeout))
        .timeout_recv_body(Some(timeout))
        .user_agent("SoundDesk-Updater")
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

pub(crate) fn check(current: &Version, package: Package) -> Result<Option<Release>> {
    let mut response = agent(Duration::from_secs(20))
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| format!("Could not check GitHub for updates. {error}"))?;
    let json = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()
        .map_err(|error| error.to_string())?;
    select(&json, current, package)
}

fn select(json: &[u8], current: &Version, package: Package) -> Result<Option<Release>> {
    let latest: Latest = serde_json::from_slice(json).map_err(|error| error.to_string())?;
    let tag = latest
        .tag_name
        .strip_prefix('v')
        .ok_or("Invalid release tag.")?;
    let version = Version::parse(tag).map_err(|_| "Invalid release version.")?;
    if latest.draft || latest.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err("GitHub did not return a stable SoundDesk release.".into());
    }
    if version.cmp_precedence(current).is_le() {
        return Ok(None);
    }
    let file = package.asset_name(&latest.tag_name);
    let asset = latest
        .assets
        .iter()
        .find(|asset| asset.name == file && asset.state == "uploaded")
        .ok_or_else(|| {
            format!("SoundDesk {version} has no update package for this installation.")
        })?;
    if !(1..=MAX_PACKAGE_BYTES).contains(&asset.size) {
        return Err("The update package has an invalid size.".into());
    }
    let hash = asset
        .digest
        .as_deref()
        .and_then(|value| value.strip_prefix("sha256:"))
        .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("GitHub did not provide a SHA-256 digest for this package.")?;
    let mut digest = [0; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hash[index * 2..index * 2 + 2], 16)
            .map_err(|error| error.to_string())?;
    }
    let url = format!("{RELEASES}/download/{}/{file}", latest.tag_name);
    Ok(Some(Release {
        version,
        file,
        url,
        size: asset.size,
        digest,
    }))
}

pub(crate) fn download(release: &Release) -> Result<File> {
    let mut response = agent(Duration::from_secs(900))
        .get(&release.url)
        .call()
        .map_err(|error| format!("Could not download the update. {error}"))?;
    // The system removes this temporary file even if SoundDesk quits mid-download.
    let mut file = tempfile::tempfile().map_err(|error| error.to_string())?;
    copy_verified(response.body_mut().as_reader(), &file, release)?;
    file.rewind().map_err(|error| error.to_string())?;
    Ok(file)
}

fn copy_verified(mut reader: impl Read, mut file: &File, release: &Release) -> Result<()> {
    let mut hasher = Sha256::new();
    let mut count = 0;
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        count += read as u64;
        if count > release.size {
            return Err("The update package exceeds its published size.".into());
        }
        let bytes = &buffer[..read];
        hasher.update(bytes);
        file.write_all(bytes).map_err(|error| error.to_string())?;
    }
    if count != release.size || hasher.finalize()[..] != release.digest {
        return Err("The update package failed SHA-256 verification.".into());
    }
    file.sync_all().map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_the_exact_edition_and_rejects_downgrades_and_unverified_packages() {
        let mut latest = serde_json::json!({
            "tag_name": "v0.1.10", "draft": false, "prerelease": false,
            "assets": [{"name": "SoundDesk-Native-v0.1.10-macos-arm64.dmg", "state": "uploaded", "size": 3,
                        "digest": "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]
        });
        let old = Version::new(0, 1, 9);
        let release = select(&latest.to_string().into_bytes(), &old, Package::NativeMac)
            .unwrap()
            .unwrap();
        assert_eq!(release.version, Version::new(0, 1, 10));
        assert!(
            select(
                &latest.to_string().into_bytes(),
                &release.version,
                Package::NativeMac
            )
            .unwrap()
            .is_none()
        );
        assert!(select(&latest.to_string().into_bytes(), &old, Package::Mac).is_err());
        latest["assets"][0]["digest"] = serde_json::Value::Null;
        assert!(select(&latest.to_string().into_bytes(), &old, Package::NativeMac).is_err());
        let file = tempfile::tempfile().unwrap();
        copy_verified(&b"abc"[..], &file, &release).unwrap();
        assert!(copy_verified(&b"bad"[..], &file, &release).is_err());
        assert!(copy_verified(&b"abcd"[..], &file, &release).is_err());
    }
}
