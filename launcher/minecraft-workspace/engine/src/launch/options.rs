use super::*;

pub(super) fn supports_demo(version: &str) -> bool {
    let mut parts = version
        .split('.')
        .map(|v| v.parse::<u32>().unwrap_or_default());
    (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    ) >= (1, 3, 1)
}

fn valid_name(name: &str, allow_invalid: bool) -> bool {
    if allow_invalid {
        return !name.is_empty() && !name.contains(['\0', '\r', '\n']);
    }
    (3..=16).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn valid_server(server: &str) -> bool {
    if server.len() > 255 {
        return false;
    }
    let (host, port) = if let Some(address) = server.strip_prefix('[') {
        let Some((host, rest)) = address.split_once(']') else {
            return false;
        };
        if host.is_empty()
            || !host
                .bytes()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, b'.' | b':'))
        {
            return false;
        }
        if rest.is_empty() {
            return true;
        }
        let Some(port) = rest.strip_prefix(':') else {
            return false;
        };
        (host, Some(port))
    } else {
        let (host, port) = server
            .split_once(':')
            .map_or((server, None), |(h, p)| (h, Some(p)));
        if host.chars().any(char::is_whitespace)
            || host.contains(['/', '\\', '@', '?', '#', '%', '[', ']'])
        {
            return false;
        }
        (host, port)
    };
    !host.is_empty()
        && port.is_none_or(|p| {
            p.len() <= 5
                && p.bytes().all(|c| c.is_ascii_digit())
                && p.parse::<u16>().is_ok_and(|n| n > 0)
        })
}

pub(super) fn check_world(
    engine: &Engine,
    game: &std::path::Path,
    params: &LaunchRequest,
) -> Result<(), String> {
    let (name, identity) = match &params.quick_play {
        Some(QuickPlay::World(name)) => (name, None),
        Some(QuickPlay::SelectedWorld { name, identity }) => (name, Some(identity)),
        _ => return Ok(()),
    };
    let invalid = "Choose an existing world in this instance's saves folder.";
    if !crate::safe_name(name) {
        return Err(invalid.into());
    }
    let level = engine
        .game_path(game, &format!("saves/{name}/level.dat"))
        .map_err(|_| invalid)?;
    if !level.is_file() || crate::game_root(game.parent().ok_or(invalid)?) != game {
        return Err(invalid.into());
    }
    if let Some(expected) = identity {
        let world = level.parent().ok_or(invalid)?;
        crate::content::check_world(&world.symlink_metadata().map_err(|_| invalid)?, expected)?;
    }
    Ok(())
}

impl Engine {
    pub(super) fn launch_options(
        &self,
        path: &std::path::Path,
        settings: &Config,
        params: &mut LaunchRequest,
    ) -> Result<(String, Option<u64>), String> {
        let player = params.player.is_some();
        if player
            && (params.profile_id.as_deref().unwrap_or_default().is_empty()
                || params.remember_account
                || params.chosen_profile_id.is_some()
                || params.account_id.is_some()
                || !matches!(params.mode, LaunchMode::Online))
        {
            return Err(
                "Choose a saved account for this player without changing the launcher default."
                    .into(),
            );
        }
        let demo = matches!(params.mode, LaunchMode::Demo(_));
        if let LaunchMode::Demo(name) = &params.mode {
            if !valid_name(name, params.allow_invalid_username) {
                return Err("Use 3–16 letters, numbers or underscores for the demo name.".into());
            }
            if params.account_id.is_some()
                || params.profile_id.is_some()
                || params.chosen_profile_id.is_some()
                || params.remember_account
            {
                return Err("A demo launch cannot specify an account or an offline name.".into());
            }
            let version = self.minecraft_version(path)?;
            if !supports_demo(&version) {
                return Err("This instance's Minecraft version does not support demo mode.".into());
            }
        }
        if let LaunchMode::Offline(name) = &params.mode
            && !valid_name(name, params.allow_invalid_username)
        {
            return Err("Use 3–16 letters, numbers or underscores for the offline name.".into());
        }
        let mut account = String::new();
        let mut inherited_revision = None;
        if !demo {
            let (snapshot, revision) = self.launch_account_snapshot()?;
            let active = snapshot.active_id.as_str();
            let shortcut = params.profile_id.is_some();
            let mut pin = if shortcut {
                params.profile_id.as_deref()
            } else if flag(settings, "UseAccountForInstance") {
                Some(setting(settings, "InstanceAccountId"))
            } else {
                None
            };
            let chosen = params.chosen_profile_id.as_deref();
            if params.remember_account && chosen.is_none() {
                return Err("Choose an account before setting the launcher default.".into());
            }
            if let Some(chosen) = chosen {
                if chosen.is_empty() {
                    return Err("Choose a signed-in Minecraft account.".into());
                }
                if pin.is_some() || !active.is_empty() {
                    return Err(
                        "The launch account preferences have changed. Launch the instance again."
                            .into(),
                    );
                }
                pin = Some(chosen);
            }
            if let Some(id) = pin {
                let selected = snapshot
                    .accounts
                    .iter()
                    .find(|v| v.id.eq_ignore_ascii_case(id));
                if chosen.is_some() && !selected.is_some_and(|v| v.launch_eligible) {
                    return Err("The chosen Minecraft account is unavailable. Choose a signed-in account and retry.".into());
                }
                if selected.is_none() {
                    let error = if player {
                        "The player's account is unavailable. Choose another saved account."
                    } else if shortcut {
                        "The shortcut account is unavailable. Sign in to that account and retry."
                    } else {
                        "The account selected for this instance is unavailable. Choose a saved account in instance settings or use the launcher account."
                    };
                    return Err(error.into());
                }
                account = id.to_ascii_lowercase();
            } else {
                if params.account_id.as_deref().is_some_and(|v| v != active) {
                    return Err("The active Minecraft account has changed. Choose the account again and retry.".into());
                }
                account = active.to_owned();
                inherited_revision = Some(revision);
            }
            if !account.is_empty()
                && (account.len() != 32
                    || !account.bytes().all(|c| c.is_ascii_hexdigit())
                    || account.bytes().all(|c| c == b'0'))
            {
                return Err("The active account has no valid Microsoft Minecraft profile. Sign in again and retry.".into());
            }
        }
        if let Some(java) = &params.java_path
            && (!java.is_absolute()
                || java
                    .to_str()
                    .and_then(|path| self.resolve_java(path))
                    .is_none())
        {
            return Err("javaPath must point to an executable Java binary.".into());
        }
        if let Some(agent) = &params.window_agent {
            if !agent.path.is_absolute()
                || !agent.path.is_file()
                || agent
                    .path
                    .to_str()
                    .is_none_or(|path| path.contains(['=', '\0']))
                || File::open(&agent.path).is_err()
            {
                return Err("agentPath must point to a readable native agent file.".into());
            }
            if agent.window_id == 0
                || agent.frontend_pid == 0
                || !agent.top_inset.is_finite()
                || agent.top_inset < 0.0
            {
                return Err(
                    "A native window agent requires windowId, frontendPid, and topInset.".into(),
                );
            }
        }
        if params
            .window_size
            .is_some_and(|size| size.iter().any(|&v| v == 0 || v > i32::MAX as u32))
        {
            return Err("width and height must both be positive integers.".into());
        }
        if params
            .tab_selection
            .as_ref()
            .is_some_and(|path| path.to_str().is_none_or(|value| value.contains('\0')))
        {
            return Err("Invalid environment variable in the launch request.".into());
        }
        if player {
            params.quick_play = None;
        }
        if params.quick_play.is_none() && flag(settings, "JoinServerOnLaunch") {
            let server = setting(settings, "JoinServerOnLaunchAddress");
            let world = setting(settings, "JoinWorldOnLaunch");
            if !server.is_empty() {
                params.quick_play = Some(QuickPlay::Server(server.into()));
            } else if !world.is_empty() {
                params.quick_play = Some(QuickPlay::World(world.into()));
            }
        }
        if let Some(target) = &params.quick_play {
            let value = match target {
                QuickPlay::Server(address) => address,
                QuickPlay::World(name) | QuickPlay::SelectedWorld { name, .. } => name,
            };
            if value.trim().is_empty() || value.contains(['\r', '\n', '\0']) {
                return Err("quickPlay requires a server address or a world name.".into());
            }
            if player && matches!(target, QuickPlay::Server(_)) && !valid_server(value) {
                return Err("Enter a valid multiplayer server address.".into());
            }
        }
        Ok((account, inherited_revision))
    }
}
