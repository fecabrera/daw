//! Shared build-time version check for the SoundDesk apps and host.
use std::{env, fs, path::PathBuf};

pub fn configure(expected: Option<&str>) -> String {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest"));
    let path = manifest.join("../../APP_VERSION");
    println!("cargo:rerun-if-changed={}", path.display());
    let data = fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("Cannot read {}: {error}", path.display());
    });
    let version = parse(&data).expect(
        "APP_VERSION must be X.Y.Z with decimal components from 0 to 65535 and no leading zeros",
    );
    if let Some(expected) = expected {
        assert_eq!(
            version, expected,
            "Cargo version is out of sync. Run python3 tools/app_version.py sync"
        );
    }
    version.to_owned()
}

fn parse(data: &str) -> Option<&str> {
    let version = data
        .strip_suffix("\r\n")
        .or_else(|| data.strip_suffix('\n'))
        .unwrap_or(data);
    let components = version.split('.');
    if components.clone().count() != 3
        || !components.clone().all(|part| {
            !part.is_empty()
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && part.parse::<u16>().is_ok()
        })
    {
        return None;
    }
    Some(version)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn parse_shared_vectors() {
        for line in include_str!("app_version_vectors.txt").lines() {
            let (kind, input) = line.split_once(' ').expect("kind and test input");
            let input = input
                .replace("\\r", "\r")
                .replace("\\n", "\n")
                .replace("\\0", "\0");
            assert_eq!(parse(&input).is_some(), kind == "valid", "{input:?}");
        }
    }
}
