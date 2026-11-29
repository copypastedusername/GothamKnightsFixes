//! The release payload (patched UE4SS + TightControls), embedded as a zip by build_release.py.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use serde::Deserialize;
use sha2::{Digest, Sha256};

static PAYLOAD_ZIP: &[u8] = include_bytes!("../../build/payload.zip");

#[derive(Deserialize)]
struct Manifest {
    version: String,
    /// relative path (forward slashes) -> sha256 hex
    files: BTreeMap<String, String>,
}

pub struct PayloadFile {
    pub rel: String,
    pub data: Vec<u8>,
}

pub struct Payload {
    pub version: String,
    pub files: Vec<PayloadFile>,
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Read and verify every file listed in the embedded manifest.
pub fn load() -> Result<Payload, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(PAYLOAD_ZIP)).map_err(|e| e.to_string())?;
    let manifest: Manifest = {
        let mut f = zip.by_name("manifest.json").map_err(|e| e.to_string())?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| e.to_string())?
    };
    let mut files = Vec::with_capacity(manifest.files.len());
    for (rel, want) in &manifest.files {
        let mut f = zip
            .by_name(&format!("files/{rel}"))
            .map_err(|e| format!("{rel}: {e}"))?;
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        if &sha256_hex(&data) != want {
            return Err(format!("payload file corrupted: {rel}"));
        }
        files.push(PayloadFile {
            rel: rel.clone(),
            data,
        });
    }
    Ok(Payload {
        version: manifest.version,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_payload_is_complete_and_verified() {
        let p = load().expect("payload loads");
        let names: Vec<&str> = p.files.iter().map(|f| f.rel.as_str()).collect();
        for need in [
            "dwmapi.dll",
            "UE4SS.dll",
            "UE4SS-settings.ini",
            "Mods/TightControls/Scripts/main.lua",
        ] {
            assert!(names.contains(&need), "missing {need}");
        }
        let lua = p
            .files
            .iter()
            .find(|f| f.rel.ends_with("main.lua"))
            .unwrap();
        let lua = String::from_utf8_lossy(&lua.data);
        assert!(
            !lua.contains("DEV-BEGIN") && !lua.contains("exec.lua"),
            "dev code in release"
        );
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
