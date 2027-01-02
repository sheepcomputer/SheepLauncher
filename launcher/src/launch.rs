pub(crate) mod console;

#[cfg(not(windows))]
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct RunningGame {
    pub pid: u32,
    pub(crate) _shortcut_task: Option<gpui::Task<()>>,
    pub identity: Option<sheep_engine::LaunchIdentity>,
}

impl RunningGame {
    pub fn id(&self) -> u32 {
        self.pid
    }
}

pub(crate) struct GameExit {
    pub code: Option<i32>,
    pub error: Option<String>,
    pub quit_after_game_stop: bool,
}

impl GameExit {
    pub fn succeeded(&self) -> bool {
        self.code == Some(0) && self.error.is_none()
    }

    pub fn message(&self, name: &str) -> String {
        match (&self.error, self.code) {
            (Some(error), _) => format!("{name} stopped. {error}"),
            (None, Some(0)) => format!("{name} closed."),
            (None, Some(code)) if code < 0 => format!(
                "{name} stopped by signal {}. Check its logs.",
                code.unsigned_abs()
            ),
            (None, Some(code)) => format!("{name} exited with code {code}. Check its logs."),
            (None, None) => {
                format!("{name} stopped. Minecraft stopped without reporting an exit code.")
            }
        }
    }

    pub fn should_quit(&self) -> bool {
        self.quit_after_game_stop && self.succeeded()
    }
}

#[cfg(not(windows))]
pub(crate) fn prepare_window_agent(directory: &Path) -> Result<PathBuf, String> {
    let agent = directory.join("libminecraft_workspace_window.dylib");
    #[cfg(target_os = "macos")]
    let agent_bytes = include_bytes!(concat!(
        env!("OUT_DIR"),
        "/libminecraft_workspace_window.dylib"
    ));
    #[cfg(not(target_os = "macos"))]
    let agent_bytes: &[u8] = &[];
    fs::write(&agent, agent_bytes)
        .map_err(|error| format!("Couldn’t prepare the macOS game window agent: {error}"))?;
    Ok(agent)
}

#[cfg(test)]
mod tests {
    use super::GameExit;

    fn exit(code: Option<i32>, error: Option<&str>) -> GameExit {
        GameExit {
            code,
            error: error.map(str::to_owned),
            quit_after_game_stop: true,
        }
    }

    #[test]
    fn only_clean_exits_allow_automatic_quit() {
        let mut clean = exit(Some(0), None);
        assert!(clean.succeeded());
        assert!(clean.should_quit());
        clean.quit_after_game_stop = false;
        assert!(clean.succeeded());
        assert!(!clean.should_quit());
        for failed in [
            exit(Some(0), Some("Post-exit failed")),
            exit(Some(1), None),
            exit(Some(-1), Some("Aborted")),
            exit(None, None),
        ] {
            assert!(!failed.succeeded());
            assert!(!failed.should_quit());
        }
    }

    #[test]
    fn exit_diagnostics_keep_errors_codes_and_signals_distinct() {
        for (code, error, expected) in [
            (Some(0), None, "Game closed."),
            (
                Some(0),
                Some("Post-exit failed"),
                "Game stopped. Post-exit failed",
            ),
            (Some(7), None, "Game exited with code 7. Check its logs."),
            (Some(-9), None, "Game stopped by signal 9. Check its logs."),
            (
                None,
                None,
                "Game stopped. Minecraft stopped without reporting an exit code.",
            ),
        ] {
            assert_eq!(exit(code, error).message("Game"), expected);
        }
    }
}
