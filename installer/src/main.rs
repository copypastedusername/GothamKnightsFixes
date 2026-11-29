//! Gotham Knights Fixes setup: egui window plus a CLI for scripting.
//!
//!   GothamKnightsFixes-Setup.exe                      GUI
//!   GothamKnightsFixes-Setup.exe --detect             print Steam install folders
//!   GothamKnightsFixes-Setup.exe --install   [--game-dir <dir>] [--features camera,mouse,...]
//!   GothamKnightsFixes-Setup.exe --uninstall [--game-dir <dir>]
#![windows_subsystem = "windows"]

mod install;
mod payload;
mod steam;
mod ui;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use install::Features;

fn out(msg: &str) {
    // windows-subsystem binary: stdout only exists when redirected (scripts/tests)
    let _ = writeln!(std::io::stdout(), "{msg}");
}

// ---------------------------------------------------------------------------- CLI
enum Command {
    Gui,
    Detect,
    Install(Option<PathBuf>, Features),
    Uninstall(Option<PathBuf>),
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Result<Option<&'a str>, String> {
    match args.iter().position(|a| a == flag) {
        None => Ok(None),
        Some(i) => args
            .get(i + 1)
            .map(|v| Some(v.as_str()))
            .ok_or_else(|| format!("{flag} needs a value")),
    }
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    let game_dir = flag_value(args, "--game-dir")?.map(PathBuf::from);
    let features = match flag_value(args, "--features")? {
        Some(list) => Features::parse_list(list)?,
        None => Features::default(),
    };
    let has = |f: &str| args.iter().any(|a| a == f);
    Ok(
        match (has("--detect"), has("--install"), has("--uninstall")) {
            (false, false, false) => Command::Gui,
            (true, false, false) => Command::Detect,
            (false, true, false) => Command::Install(game_dir, features),
            (false, false, true) => Command::Uninstall(game_dir),
            _ => return Err("use only one of --detect / --install / --uninstall".into()),
        },
    )
}

fn resolve_target(dir: Option<PathBuf>) -> Result<PathBuf, String> {
    match dir {
        Some(d) => Ok(d),
        None => steam::find_game_dirs()
            .into_iter()
            .next()
            .ok_or_else(|| "Gotham Knights not found via Steam; pass --game-dir".into()),
    }
}

fn run_cli(cmd: Command) -> Result<(), String> {
    let mut log = |m: &str| out(m);
    match cmd {
        Command::Gui => unreachable!("GUI is handled in main"),
        Command::Detect => {
            steam::find_game_dirs()
                .iter()
                .for_each(|d| out(&d.display().to_string()));
            Ok(())
        }
        Command::Install(d, f) => install::install(&resolve_target(d)?, &f, &mut log),
        Command::Uninstall(d) => install::uninstall(&resolve_target(d)?, &mut log),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            out(&format!("error: {e}"));
            return ExitCode::from(2);
        }
    };
    let result = match cmd {
        Command::Gui => ui::run(),
        other => run_cli(other),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            out(&format!("error: {e}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_commands() {
        assert!(matches!(parse_args(&args(&[])), Ok(Command::Gui)));
        assert!(matches!(
            parse_args(&args(&["--detect"])),
            Ok(Command::Detect)
        ));
        assert!(matches!(
            parse_args(&args(&["--install", "--game-dir", "D:\\GK"])),
            Ok(Command::Install(Some(_), _))
        ));
        assert!(parse_args(&args(&["--install", "--uninstall"])).is_err());
        assert!(parse_args(&args(&["--install", "--game-dir"])).is_err());
    }

    #[test]
    fn parses_feature_selection() {
        let parsed = parse_args(&args(&["--install", "--features", "camera,console"]));
        let Ok(Command::Install(_, f)) = parsed else {
            panic!("expected install");
        };
        assert!(f.camera && f.console && !f.bike);
        assert!(parse_args(&args(&["--install", "--features", "nope"])).is_err());
    }
}
