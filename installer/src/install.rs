//! Install / update / uninstall. Every change is recorded in GothamKnightsFixes.install.json so
//! uninstall removes exactly what was installed and restores anything that was backed up.
//! The state format matches the earlier Python installer.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::payload::{self, Payload};
use crate::steam::{normalize_game_dir, GAME_EXE};

pub const APP_NAME: &str = "Gotham Knights Fixes";
pub const MOD_NAME: &str = "TightControls";
pub const STATE_FILE: &str = "GothamKnightsFixes.install.json";
const BACKUP_DIR: &str = "GothamKnightsFixes_backup";
const MODS_TXT: &str = "Mods/mods.txt";
/// user-editable files that survive an update
const KEEP_ON_UPDATE: &[&str] = &["Mods/TightControls/tune.txt"];

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct ModsTxtUndo {
    created: bool,
    /// original file bytes as hex, restored verbatim when the user did not edit the file
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct InstallState {
    pub app: String,
    pub version: String,
    pub installed_at: String,
    pub files: Vec<String>,
    pub backups: Vec<String>,
    pub dirs: Vec<String>,
    pub mods_txt: Option<ModsTxtUndo>,
    #[serde(default)]
    pub features: Option<Features>,
}

/// The fixes a user can pick in the installer. Each maps to a flag in tune.txt,
/// except `console`, which is UE4SS's console window (UE4SS-settings.ini).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Features {
    pub camera: bool,
    pub mouse: bool,
    pub movement: bool,
    pub turn180: bool,
    pub bike: bool,
    pub console: bool,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            camera: true,
            mouse: true,
            movement: true,
            turn180: true,
            bike: true,
            console: true,
        }
    }
}

impl Features {
    /// tune.txt keys written by the installer
    fn tune_flags(&self) -> [(&'static str, bool); 5] {
        [
            ("cameraFix", self.camera),
            ("rawMouse", self.mouse),
            ("movementFix", self.movement),
            ("turn180Fix", self.turn180),
            ("bikeFix", self.bike),
        ]
    }

    /// Parse "camera,mouse,movement,turn180,bike,console" (any subset; "none" = all off).
    pub fn parse_list(list: &str) -> Result<Self, String> {
        let mut f = Self {
            camera: false,
            mouse: false,
            movement: false,
            turn180: false,
            bike: false,
            console: false,
        };
        for item in list
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "none")
        {
            match item {
                "camera" => f.camera = true,
                "mouse" => f.mouse = true,
                "movement" => f.movement = true,
                "turn180" => f.turn180 = true,
                "bike" => f.bike = true,
                "console" => f.console = true,
                other => return Err(format!("unknown feature '{other}'")),
            }
        }
        Ok(f)
    }
}

/// Set `key = value` lines (adding missing keys at the end), keeping comments and line endings.
pub fn set_kv_lines(text: &str, values: &[(&str, String)]) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for (key, value) in values {
        let found = lines.iter_mut().find(|l| {
            let t = l.trim_start();
            !t.starts_with('#')
                && !t.starts_with(';')
                && t.split('=').next().map(str::trim) == Some(*key)
        });
        match found {
            Some(line) => *line = format!("{key} = {value}"),
            None => lines.push(format!("{key} = {value}")),
        }
    }
    lines.join(eol) + eol
}

fn tune_with_features(text: &str, f: &Features) -> String {
    let values: Vec<(&str, String)> = f
        .tune_flags()
        .iter()
        .map(|(k, on)| (*k, if *on { "1" } else { "0" }.to_string()))
        .collect();
    set_kv_lines(text, &values)
}

fn settings_with_features(text: &str, f: &Features) -> String {
    let on = if f.console { "1" } else { "0" };
    set_kv_lines(text, &[("ConsoleEnabled", on.to_string())])
}

/// Choices of the current install, or the defaults for a new one.
pub fn installed_features(win64: &Path) -> Features {
    load_state(win64)
        .and_then(|s| s.features)
        .unwrap_or_default()
}

/// One line about the last game launch, read from UE4SS.log (written by the loader).
pub fn launch_status(win64: &Path) -> String {
    let Some(state) = load_state(win64) else {
        return "Not installed".to_string();
    };
    let installed_at: u64 = state
        .installed_at
        .strip_prefix("unix:")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let log = win64.join("UE4SS.log");
    let modified = fs::metadata(&log)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    match modified {
        Some(t) if t >= installed_at => {
            let text = fs::read_to_string(&log).unwrap_or_default();
            if text.contains(&format!("{MOD_NAME} {}", state.version)) && text.contains("loaded") {
                format!(
                    "Installed v{} \u{2014} the mod loaded at the last game launch",
                    state.version
                )
            } else {
                format!(
                    "Installed v{} \u{2014} UE4SS started but the mod did not load (see UE4SS.log)",
                    state.version
                )
            }
        }
        _ => format!(
            "Installed v{} \u{2014} start the game once to verify",
            state.version
        ),
    }
}

pub type Log<'a> = &'a mut dyn FnMut(&str);

fn rel_path(win64: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(win64.to_path_buf(), |p, part| p.join(part))
}

pub fn load_state(win64: &Path) -> Option<InstallState> {
    let text = fs::read_to_string(win64.join(STATE_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_state(win64: &Path, state: &InstallState) -> Result<(), String> {
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(win64.join(STATE_FILE), json).map_err(|e| e.to_string())
}

pub fn game_running() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {GAME_EXE}"), "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(&GAME_EXE.to_lowercase())
        })
        .unwrap_or(false)
}

fn now_string() -> String {
    // seconds since the Unix epoch is enough for a record; avoids a date/time dependency
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}

// ---------------------------------------------------------------------------- mods.txt
fn is_our_line(line: &str) -> bool {
    line.trim().split(':').next().map(str::trim) == Some(MOD_NAME)
}

fn decode(raw: &[u8]) -> String {
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(raw);
    String::from_utf8_lossy(raw).into_owned()
}

/// Insert our line before UE4SS's built-in Keybinds entry (and its comment), keeping line endings.
pub fn add_mod_line(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<&str> = text.lines().filter(|l| !is_our_line(l)).collect();
    let mut idx = lines
        .iter()
        .position(|l| l.trim().to_lowercase().starts_with("keybinds"))
        .unwrap_or(lines.len());
    while idx > 0 && lines[idx - 1].trim().starts_with(';') {
        idx -= 1;
    }
    let ours = format!("{MOD_NAME} : 1");
    lines.insert(idx, &ours);
    lines.join(eol) + eol
}

fn write_mods_txt(win64: &Path, log: Log) -> Result<ModsTxtUndo, String> {
    let mt = rel_path(win64, MODS_TXT);
    if !mt.exists() {
        fs::create_dir_all(mt.parent().unwrap_or(win64)).map_err(|e| e.to_string())?;
        fs::write(&mt, format!("{MOD_NAME} : 1\r\n")).map_err(|e| e.to_string())?;
        return Ok(ModsTxtUndo {
            created: true,
            original: None,
        });
    }
    let raw = fs::read(&mt).map_err(|e| e.to_string())?;
    fs::write(&mt, add_mod_line(&decode(&raw))).map_err(|e| e.to_string())?;
    log(&format!("  added '{MOD_NAME} : 1' to existing {MODS_TXT}"));
    let original = raw.iter().map(|b| format!("{b:02x}")).collect();
    Ok(ModsTxtUndo {
        created: false,
        original: Some(original),
    })
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    (0..s.len())
        .step_by(2)
        .map(|i| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
        .collect()
}

fn remove_mods_txt_line(win64: &Path, undo: &ModsTxtUndo, log: Log) -> Result<(), String> {
    let mt = rel_path(win64, MODS_TXT);
    if !mt.exists() {
        return Ok(());
    }
    if undo.created {
        return fs::remove_file(&mt).map_err(|e| e.to_string());
    }
    let current = fs::read(&mt).map_err(|e| e.to_string())?;
    let original = undo.original.as_deref().and_then(from_hex);
    if let Some(out) = mods_txt_after_uninstall(&current, original.as_deref()) {
        fs::write(&mt, out).map_err(|e| e.to_string())?;
        log(&format!("  restored {MODS_TXT}"));
    }
    Ok(())
}

/// What uninstall should write back to mods.txt (None = leave the file as it is).
pub fn mods_txt_after_uninstall(current: &[u8], original: Option<&[u8]>) -> Option<Vec<u8>> {
    let text = decode(current);
    if let Some(orig) = original {
        // untouched by the user since install: restore byte for byte
        if add_mod_line(&decode(orig)) == text {
            return Some(orig.to_vec());
        }
        // the line was there before we installed (manual setup): keep the user's file
        if decode(orig).lines().any(is_our_line) {
            return None;
        }
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let remaining: Vec<&str> = text.lines().filter(|l| !is_our_line(l)).collect();
    Some((remaining.join(eol) + eol).into_bytes())
}

// ---------------------------------------------------------------------------- install
/// Payload bytes for a file, adjusted to the user's choices (tune.txt flags, UE4SS console).
fn file_bytes(rel: &str, data: &[u8], f: &Features) -> Vec<u8> {
    let text = || String::from_utf8_lossy(data).into_owned();
    match rel {
        "Mods/TightControls/tune.txt" => tune_with_features(&text(), f).into_bytes(),
        "UE4SS-settings.ini" => settings_with_features(&text(), f).into_bytes(),
        _ => data.to_vec(),
    }
}

fn copy_payload(
    win64: &Path,
    payload: &Payload,
    features: &Features,
    state: &mut InstallState,
    log: Log,
) -> Result<(), String> {
    let backup_root = win64.join(BACKUP_DIR);
    for file in &payload.files {
        let dst = rel_path(win64, &file.rel);
        // remember directories we create so uninstall can remove them
        let mut missing = Vec::new();
        let mut d = dst.parent().map(Path::to_path_buf);
        while let Some(dir) = d {
            if dir.exists() {
                break;
            }
            d = dir.parent().map(Path::to_path_buf);
            missing.push(dir);
        }
        for dir in missing.iter().rev() {
            fs::create_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let rel = dir
                .strip_prefix(win64)
                .unwrap_or(dir)
                .to_string_lossy()
                .replace('\\', "/");
            state.dirs.push(rel);
        }
        if dst.exists() {
            let bk = rel_path(&backup_root, &file.rel);
            fs::create_dir_all(bk.parent().unwrap_or(&backup_root)).map_err(|e| e.to_string())?;
            fs::rename(&dst, &bk).map_err(|e| format!("backup {}: {e}", file.rel))?;
            state.backups.push(file.rel.clone());
            log(&format!("  backed up existing {}", file.rel));
        }
        fs::write(&dst, file_bytes(&file.rel, &file.data, features))
            .map_err(|e| format!("{}: {e}", dst.display()))?;
        state.files.push(file.rel.clone());
    }
    Ok(())
}

fn install_steps(
    win64: &Path,
    payload: &Payload,
    kept: &[(String, Vec<u8>)],
    features: &Features,
    state: &mut InstallState,
    log: Log,
) -> Result<(), String> {
    copy_payload(win64, payload, features, state, log)?;
    state.mods_txt = Some(write_mods_txt(win64, log)?);
    // the user's own tune.txt survives an update; only the fix switches follow the checkboxes
    for (rel, data) in kept {
        fs::write(rel_path(win64, rel), file_bytes(rel, data, features))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn install(game_dir: &Path, features: &Features, log: Log) -> Result<(), String> {
    let win64 = normalize_game_dir(game_dir)?;
    if game_running() {
        return Err("Gotham Knights is running. Close the game first.".into());
    }
    let payload = payload::load()?;

    let mut kept: Vec<(String, Vec<u8>)> = Vec::new();
    if load_state(&win64).is_some() {
        log("Previous install found: updating (your tune.txt is kept).");
        for rel in KEEP_ON_UPDATE {
            if let Ok(data) = fs::read(rel_path(&win64, rel)) {
                kept.push(((*rel).to_string(), data));
            }
        }
        uninstall_inner(&win64, &mut |_| {})?;
    }

    let mut state = InstallState {
        app: APP_NAME.into(),
        version: payload.version.clone(),
        installed_at: now_string(),
        features: Some(*features),
        ..Default::default()
    };
    let result = install_steps(&win64, &payload, &kept, features, &mut state, log);
    save_state(&win64, &state)?;
    if let Err(e) = result {
        log("Install failed, rolling back...");
        uninstall_inner(&win64, &mut |_| {})?;
        return Err(e);
    }
    log(&format!(
        "Installed {APP_NAME} {}: {} files into {}",
        state.version,
        state.files.len(),
        win64.display()
    ));
    Ok(())
}

// ---------------------------------------------------------------------------- uninstall
fn uninstall_inner(win64: &Path, log: Log) -> Result<(), String> {
    let state =
        load_state(win64).ok_or("Nothing to uninstall: no install record in this folder.")?;
    for rel in &state.files {
        let p = rel_path(win64, rel);
        if p.exists() {
            fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    // the mod folder may hold runtime files (logs, traces): remove it if we created it
    let mod_rel = format!("Mods/{MOD_NAME}");
    if state.dirs.contains(&mod_rel) {
        let _ = fs::remove_dir_all(rel_path(win64, &mod_rel));
    }
    let backup_root = win64.join(BACKUP_DIR);
    for rel in &state.backups {
        let bk = rel_path(&backup_root, rel);
        if bk.exists() {
            fs::rename(&bk, rel_path(win64, rel)).map_err(|e| format!("restore {rel}: {e}"))?;
            log(&format!("  restored {rel}"));
        }
    }
    if let Some(undo) = &state.mods_txt {
        remove_mods_txt_line(win64, undo, log)?;
    }
    // UE4SS writes its log next to the dll; remove it only if we installed UE4SS fresh
    let fresh_ue4ss = state.files.iter().any(|f| f == "UE4SS.dll")
        && !state.backups.iter().any(|f| f == "UE4SS.dll");
    if fresh_ue4ss {
        let _ = fs::remove_file(win64.join("UE4SS.log"));
    }
    let mut dirs = state.dirs.clone();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.len()));
    for rel in dirs {
        let d = rel_path(win64, &rel);
        if fs::read_dir(&d)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false)
        {
            let _ = fs::remove_dir(&d);
        }
    }
    let _ = fs::remove_dir_all(&backup_root);
    fs::remove_file(win64.join(STATE_FILE)).map_err(|e| e.to_string())
}

pub fn uninstall(game_dir: &Path, log: Log) -> Result<(), String> {
    let win64 = normalize_game_dir(game_dir)?;
    if game_running() {
        return Err("Gotham Knights is running. Close the game first.".into());
    }
    uninstall_inner(&win64, log)?;
    log(&format!("Uninstalled {APP_NAME} from {}", win64.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_mod_line_before_keybinds_and_its_comment() {
        let src = "OtherMod : 1\r\n\r\n; Built-in keybinds, do not move up!\r\nKeybinds : 1\r\n";
        let out = add_mod_line(src);
        assert_eq!(
            out,
            "OtherMod : 1\r\n\r\nTightControls : 1\r\n; Built-in keybinds, do not move up!\r\nKeybinds : 1\r\n"
        );
    }

    #[test]
    fn appends_mod_line_when_no_keybinds_entry_and_keeps_lf() {
        assert_eq!(
            add_mod_line("A : 1\nB : 0\n"),
            "A : 1\nB : 0\nTightControls : 1\n"
        );
    }

    #[test]
    fn does_not_duplicate_existing_line() {
        assert_eq!(
            add_mod_line("TightControls : 0\nX : 1\n"),
            "X : 1\nTightControls : 1\n"
        );
    }

    #[test]
    fn uninstall_restores_mods_txt_byte_for_byte() {
        let orig: &[u8] =
            b"OtherMod : 1\r\n\r\n; Built-in keybinds, do not move up!\r\nKeybinds : 1\r\n";
        let installed = add_mod_line(&decode(orig));
        let out = mods_txt_after_uninstall(installed.as_bytes(), Some(orig));
        assert_eq!(out, Some(orig.to_vec()));
    }

    #[test]
    fn uninstall_keeps_line_that_existed_before_install() {
        // a manual setup already enabled TightControls
        let orig: &[u8] =
            b"A : 1\nTightControls : 1\n\n; Built-in keybinds, do not move up!\nKeybinds : 1\n";
        let installed = add_mod_line(&decode(orig));
        let out = mods_txt_after_uninstall(installed.as_bytes(), Some(orig));
        assert_eq!(out, Some(orig.to_vec()));
        // the user edited the file after install: the line must still stay
        let edited = format!("{installed}NewMod : 1\n");
        assert_eq!(
            mods_txt_after_uninstall(edited.as_bytes(), Some(orig)),
            None
        );
    }

    #[test]
    fn uninstall_removes_only_our_line_after_user_edits() {
        let edited = format!("{}NewMod : 1\n", add_mod_line("A : 1\n"));
        let out = mods_txt_after_uninstall(edited.as_bytes(), Some(b"A : 1\n")).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "A : 1\nNewMod : 1\n");
    }

    #[test]
    fn sets_fix_flags_and_keeps_comments_and_crlf() {
        let tune = "# camera\r\ncameraFix = 1\r\nrawMouse = 1\r\nbikeSpeedMult = 1.15\r\n";
        let f = Features {
            camera: false,
            bike: false,
            ..Features::default()
        };
        let out = tune_with_features(tune, &f);
        assert!(out.contains("cameraFix = 0\r\n") && out.contains("rawMouse = 1\r\n"));
        assert!(out.contains("bikeFix = 0\r\n"), "missing keys are appended");
        assert!(out.starts_with("# camera\r\n") && out.contains("bikeSpeedMult = 1.15"));
    }

    #[test]
    fn console_choice_rewrites_only_console_enabled() {
        let ini = "[Debug]\nConsoleEnabled = 1\nGuiConsoleEnabled = 0\n";
        let off = Features {
            console: false,
            ..Features::default()
        };
        assert_eq!(
            settings_with_features(ini, &off),
            "[Debug]\nConsoleEnabled = 0\nGuiConsoleEnabled = 0\n"
        );
    }

    #[test]
    fn parses_feature_lists() {
        let f = Features::parse_list("camera, bike").unwrap();
        assert!(f.camera && f.bike && !f.mouse && !f.console);
        assert_eq!(Features::parse_list("none").unwrap().camera, false);
        assert!(Features::parse_list("camera,warp").is_err());
    }

    #[test]
    fn hex_roundtrip() {
        let bytes = b"\xEF\xBB\xBFmods\r\n";
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(from_hex(&hex).unwrap(), bytes.to_vec());
    }
}
