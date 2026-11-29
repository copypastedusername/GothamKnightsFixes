//! Locate Gotham Knights through Steam: registry -> libraryfolders.vdf -> appmanifest_1496790.acf.

use std::path::{Path, PathBuf};

pub const STEAM_APP_ID: &str = "1496790";
pub const GAME_EXE: &str = "GothamKnights.exe";

/// Values of every `"key"  "value"` line with the given key (Valve KeyValues text format).
pub fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let want = format!("\"{key}\"");
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix(&want)?.trim();
            let value = rest.strip_prefix('"')?.strip_suffix('"')?;
            Some(value.replace("\\\\", "\\"))
        })
        .collect()
}

fn steam_roots() -> Vec<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let candidates = [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    let mut roots: Vec<PathBuf> = Vec::new();
    for (hive, key, value) in candidates {
        let Ok(k) = RegKey::predef(hive).open_subkey(key) else {
            continue;
        };
        let Ok(path) = k.get_value::<String, _>(value) else {
            continue;
        };
        let path = PathBuf::from(path.replace('/', "\\"));
        let dup = roots.iter().any(|r| {
            r.to_string_lossy()
                .eq_ignore_ascii_case(&path.to_string_lossy())
        });
        if path.exists() && !dup {
            roots.push(path);
        }
    }
    roots
}

fn steam_libraries(root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![root.to_path_buf()];
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(vdf) {
        libs.extend(vdf_values(&text, "path").into_iter().map(PathBuf::from));
    }
    libs
}

/// Candidate `...\Mercury\Binaries\Win64` folders of Steam installs of the game.
pub fn find_game_dirs() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        for lib in steam_libraries(&root) {
            let acf = lib
                .join("steamapps")
                .join(format!("appmanifest_{STEAM_APP_ID}.acf"));
            let Ok(text) = std::fs::read_to_string(&acf) else {
                continue;
            };
            let Some(install_dir) = vdf_values(&text, "installdir").into_iter().next() else {
                continue;
            };
            let win64 = lib
                .join("steamapps")
                .join("common")
                .join(install_dir)
                .join("Mercury")
                .join("Binaries")
                .join("Win64");
            if win64.join(GAME_EXE).exists() && !found.contains(&win64) {
                found.push(win64);
            }
        }
    }
    found
}

/// Accept the game root, `Mercury`, `Binaries` or `Win64` and return the `Win64` folder.
pub fn normalize_game_dir(path: &Path) -> Result<PathBuf, String> {
    let candidates = [
        path.to_path_buf(),
        path.join("Win64"),
        path.join("Binaries").join("Win64"),
        path.join("Mercury").join("Binaries").join("Win64"),
    ];
    candidates
        .into_iter()
        .find(|c| {
            c.join(GAME_EXE).exists()
                && c.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("win64"))
        })
        .ok_or_else(|| {
            format!(
                "{GAME_EXE} not found under {} (expected ...\\Mercury\\Binaries\\Win64)",
                path.display()
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_library_paths_from_libraryfolders_vdf() {
        let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}"#;
        assert_eq!(
            vdf_values(vdf, "path"),
            vec![
                r"C:\Program Files (x86)\Steam".to_string(),
                r"D:\SteamLibrary".to_string()
            ]
        );
    }

    #[test]
    fn reads_installdir_from_appmanifest() {
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"1496790\"\n\t\"installdir\"\t\t\"Gotham Knights\"\n}";
        assert_eq!(
            vdf_values(acf, "installdir"),
            vec!["Gotham Knights".to_string()]
        );
    }

    #[test]
    fn ignores_keys_that_only_share_a_prefix() {
        assert!(vdf_values("\"pathx\"  \"nope\"", "path").is_empty());
    }

    #[test]
    fn normalizes_game_root_to_win64() {
        let tmp = std::env::temp_dir().join(format!("gkfix_norm_{}", std::process::id()));
        let win64 = tmp.join("Mercury").join("Binaries").join("Win64");
        std::fs::create_dir_all(&win64).unwrap();
        std::fs::write(win64.join(GAME_EXE), b"x").unwrap();
        assert_eq!(normalize_game_dir(&tmp).unwrap(), win64);
        assert_eq!(normalize_game_dir(&win64).unwrap(), win64);
        assert!(normalize_game_dir(&tmp.join("Mercury").join("Content")).is_err());
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
