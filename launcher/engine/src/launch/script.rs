use super::prepare::Artifacts;
use super::*;
use crate::{
    command::{arguments, profile_tokens, split_args},
    metadata::Profile,
    runtime::{Java, java},
};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    process::Command,
};

pub(super) fn property<'a>(profile: &'a Profile, key: &str) -> &'a str {
    profile
        .components
        .iter()
        .rev()
        .map(|component| text(&component[key]))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

pub(super) fn base_arguments(profile: &Profile) -> impl Iterator<Item = &str> {
    property(profile, "minecraftArguments")
        .split(' ')
        .filter(|s| !s.is_empty())
}

pub(super) fn minecraft_arguments(profile: &Profile) -> impl Iterator<Item = &str> {
    let mut later = HashSet::new();
    let mut tweakers = Vec::new();
    for component in profile.components.iter().rev() {
        let names = array(&component["+tweakers"])
            .iter()
            .filter_map(Value::as_str);
        tweakers.extend(names.clone().rev().filter(|name| !later.contains(name)));
        later.extend(names);
    }
    base_arguments(profile).chain(
        tweakers
            .into_iter()
            .rev()
            .flat_map(|name| ["--tweakClass", name]),
    )
}

pub(super) fn launcher(artifacts: &Artifacts) -> &'static str {
    if artifacts.traits.contains("legacyLaunch") || artifacts.traits.contains("alphaLaunch") {
        "legacy"
    } else {
        "standard"
    }
}

pub(super) fn target(value: &str) -> (&str, u16) {
    if let Some((host, port)) = value.rsplit_once(':')
        && (host.ends_with(']') || !host.contains(':'))
    {
        return (host.trim_matches(['[', ']']), port.parse().unwrap_or(25565));
    }
    (value.trim_matches(['[', ']']), 25565)
}

impl Job {
    pub(super) fn environment(&self, java: &Path, args: &[String]) -> BTreeMap<String, String> {
        let overlay = if cfg!(target_os = "macos") {
            std::env::var("STEAM_DYLD_INSERT_LIBRARIES").ok()
        } else {
            None
        };
        self.environment_with_overlay(java, args, overlay)
    }

    pub(super) fn environment_with_overlay(
        &self,
        java: &Path,
        args: &[String],
        overlay: Option<String>,
    ) -> BTreeMap<String, String> {
        let mut vars = self.instance_variables(java);
        vars.insert("INST_JAVA_ARGS".into(), args.join(" "));
        vars.insert("NO_COLOR".into(), "1".into());
        if let Some(steam) = overlay.filter(|value| !value.is_empty()) {
            vars.insert("DYLD_INSERT_LIBRARIES".into(), steam);
        }
        vars.extend(self.command_overrides());
        vars
    }

    fn instance_variables(&self, java: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([
            (
                "INST_NAME".into(),
                setting(&self.settings, "name").to_owned(),
            ),
            ("INST_ID".into(), self.session.instance.clone()),
            (
                "INST_DIR".into(),
                java::argument_path(&self.path)
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "INST_MC_DIR".into(),
                java::argument_path(&self.game)
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "INST_JAVA".into(),
                java::argument_path(java).to_string_lossy().into_owned(),
            ),
        ])
    }

    fn command_overrides(&self) -> BTreeMap<String, String> {
        serde_json::from_str(setting(&self.settings, "Env")).unwrap_or_default()
    }

    pub(super) fn command_display(&self, command: &str, java: &Path) -> String {
        let mut variables = self.instance_variables(java);
        for key in self.command_overrides().keys() {
            variables.remove(key);
        }
        arguments(command, &variables).collect::<Vec<_>>().join(" ")
    }

    pub(super) fn command(&self, command: &str, java: &Path, args: &[String]) -> Option<Command> {
        let mut environment = java::clean_environment();
        environment.extend(
            self.environment(java, args)
                .into_iter()
                .map(|(k, v)| (k.into(), v.into())),
        );
        let vars = environment
            .iter()
            .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v.to_str()?.to_owned())))
            .collect();
        let mut words = arguments(command, &vars);
        let program = words.next()?;
        let mut process = Command::new(program);
        process
            .args(words)
            .current_dir(&self.game)
            .env_clear()
            .envs(environment);
        Some(process)
    }

    pub(super) fn wrapper_command(
        &self,
        wrapper: &str,
        java: &Path,
        args: &[String],
    ) -> Result<Command, String> {
        let command = self
            .command(wrapper, java, args)
            .ok_or("The wrapper command is empty after expanding its arguments.")?;
        let program = command.get_program().to_string_lossy();
        #[cfg(unix)]
        let executable = |path: &Path| {
            path.is_file() && rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok()
        };
        #[cfg(windows)]
        let executable = |path: &Path| {
            crate::platform_fs::executable(path)
                || (path.extension().is_none()
                    && crate::platform_fs::executable(&path.with_extension("exe")))
        };
        let found = if program.contains('/') || (cfg!(windows) && program.contains('\\')) {
            executable(&self.game.join(program.as_ref()))
        } else {
            command
                .get_envs()
                .find_map(|(key, value)| {
                    if key == "PATH" || (cfg!(windows) && key.eq_ignore_ascii_case("PATH")) {
                        value
                    } else {
                        None
                    }
                })
                .is_some_and(|paths| {
                    std::env::split_paths(paths)
                        .any(|dir| executable(&self.game.join(dir).join(program.as_ref())))
                })
        };
        if !found {
            return Err(format!(
                "The wrapper command \"{program}\" couldn't be found."
            ));
        }
        self.log("LAUNCHER", &format!("Wrapper command is:\n{wrapper}\n\n"));
        Ok(command)
    }

    pub(super) fn pre_load_java_args(&self) -> Vec<String> {
        let mut args = split_args(setting(&self.settings, "JvmArgs"));
        self.append_platform_args(&mut args, false);
        args
    }

    pub(super) fn platform_libraries(
        &self,
    ) -> impl Iterator<Item = (&'static str, &'static str, PathBuf)> + '_ {
        [("GLFW", "glfw"), ("OpenAL", "openal"), ("SDL", "sdl")]
            .into_iter()
            .filter_map(|(name, library)| {
                if !flag(&self.settings, &format!("UseNative{name}")) {
                    return None;
                }
                let path = setting(&self.settings, &format!("Custom{name}Path"));
                let path = self.engine.data.join(path);
                path.is_file().then_some((name, library, path))
            })
    }

    fn append_platform_args(&self, args: &mut Vec<String>, first_thread: bool) {
        for (_, library, path) in self.platform_libraries() {
            args.push(format!(
                "-Dorg.lwjgl.{library}.libname={}",
                java::argument_path(&path).display()
            ));
        }
        if cfg!(target_os = "macos") {
            args.push("-Xdock:icon=icon.png".into());
            args.push(format!(
                "-Xdock:name=\"Sheep Launcher: {}\"",
                setting(&self.settings, "name")
            ));
            if first_thread {
                args.push("-XstartOnFirstThread".into());
            }
        }
        #[cfg(windows)]
        args.push(
            "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump"
                .into(),
        );
        let (min, max) = java_memory(&self.settings);
        args.push(format!("-Xms{min}m"));
        args.push(format!("-Xmx{max}m"));
    }

    pub(super) fn java_args(
        &self,
        profile: &Profile,
        java: &Java,
        artifacts: &Artifacts,
    ) -> Vec<String> {
        let mut args = split_args(setting(&self.settings, "JvmArgs"));
        let vars = self.profile_variables(profile, artifacts);
        if !artifacts.jar_mods.is_empty() {
            args.extend([
                "-Dfml.ignoreInvalidMinecraftCertificates=true".into(),
                "-Dfml.ignorePatchDiscrepancies=true".into(),
            ]);
        }
        for component in &profile.components {
            args.extend(
                array(&component["+jvmArgs"])
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|arg| profile_tokens(arg, &vars)),
            );
        }
        args.extend(artifacts.agents.clone());
        self.append_platform_args(&mut args, artifacts.traits.contains("FirstThreadOnMacOS"));
        if java.major() >= 9
            && artifacts.traits.contains("legacyServices")
            && flag(&self.settings, "OnlineFixes")
        {
            args.extend([
                "--add-opens".into(),
                "java.base/java.net=ALL-UNNAMED".into(),
            ]);
        }
        args
    }

    fn profile_variables(
        &self,
        profile: &Profile,
        artifacts: &Artifacts,
    ) -> BTreeMap<String, String> {
        BTreeMap::from([
            (
                "profile_name".into(),
                setting(&self.settings, "name").into(),
            ),
            (
                "version_name".into(),
                text(&profile.minecraft["version"]).into(),
            ),
            (
                "version_type".into(),
                text(&profile.minecraft["type"]).into(),
            ),
            (
                "game_directory".into(),
                java::argument_path(&self.game)
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "game_assets".into(),
                java::argument_path(&artifacts.assets)
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "assets_root".into(),
                java::argument_path(&self.engine.data.join("assets"))
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "assets_index_name".into(),
                super::prepare::asset_index_id(profile).into(),
            ),
            (
                "library_directory".into(),
                java::argument_path(&self.engine.data.join("libraries"))
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "classpath_separator".into(),
                if cfg!(windows) { ";" } else { ":" }.into(),
            ),
        ])
    }

    fn game_variables(&self, profile: &Profile, artifacts: &Artifacts) -> BTreeMap<String, String> {
        let session = if self.account.user_type.is_empty()
            || matches!(self.params.mode, LaunchMode::Offline(_))
        {
            "-".into()
        } else {
            format!("token:{}:{}", self.account.access_token, self.account.id)
        };
        let mut vars = self.profile_variables(profile, artifacts);
        vars.extend([
            ("auth_session".into(), session),
            (
                "auth_access_token".into(),
                self.account.access_token.clone(),
            ),
            ("auth_player_name".into(), self.account.name.clone()),
            ("auth_uuid".into(), self.account.id.clone()),
            ("user_properties".into(), "{}".into()),
            ("user_type".into(), self.account.user_type.into()),
            ("auth_xuid".into(), self.account.xuid.clone()),
            ("clientid".into(), self.account.client_id.clone()),
        ]);
        vars
    }

    pub(super) fn window_dimensions(&self, artifacts: &Artifacts) -> Option<[u64; 2]> {
        if let Some(size) = self.params.window_size {
            return Some(size.map(u64::from));
        }
        if launcher(artifacts) == "legacy" && flag(&self.settings, "LaunchMaximized") {
            return None;
        }
        Some(["MinecraftWinWidth", "MinecraftWinHeight"].map(|key| {
            setting(&self.settings, key)
                .parse::<u64>()
                .unwrap_or(1)
                .max(1)
        }))
    }

    pub(super) fn game_fullscreen(&self, artifacts: &Artifacts) -> bool {
        launcher(artifacts) == "standard"
            && self
                .params
                .window_agent
                .as_ref()
                .is_some_and(|agent| agent.fullscreen)
    }

    pub(super) fn launch_script(
        &self,
        profile: &Profile,
        artifacts: &Artifacts,
    ) -> Result<String, String> {
        let variables = self.game_variables(profile, artifacts);
        let mut script = String::new();
        let mut line = |key: &str, value: &str| -> Result<(), String> {
            if value.contains(['\r', '\n', '\0']) {
                return Err("Invalid launch argument.".into());
            }
            script.push_str(key);
            script.push(' ');
            script.push_str(value);
            script.push('\n');
            Ok(())
        };
        for key in ["mainClass", "appletClass"] {
            let value = property(profile, key);
            if !value.is_empty() {
                line(key, value)?;
            }
        }
        match &self.params.quick_play {
            Some(QuickPlay::Server(value)) => {
                let (address, port) = target(value);
                line("serverAddress", address)?;
                line("serverPort", &port.to_string())?;
            }
            Some(QuickPlay::World(name) | QuickPlay::SelectedWorld { name, .. }) => {
                line("worldName", name)?;
            }
            None => {}
        }
        if self.game_fullscreen(artifacts) {
            line("param", "--fullscreen")?;
        }
        for arg in minecraft_arguments(profile) {
            line("param", &profile_tokens(arg, &variables))?;
        }
        if matches!(self.params.mode, LaunchMode::Demo(_)) {
            line("param", "--demo")?;
        }
        let name = setting(&self.settings, "name");
        line("windowTitle", &format!("Sheep Launcher: {name}"))?;
        if let Some([width, height]) = self.window_dimensions(artifacts) {
            line("windowParams", &format!("{width}x{height}"))?;
        } else {
            line("windowParams", "maximized")?;
        }
        line("launcherBrand", "SheepLauncher")?;
        line("launcherVersion", env!("CARGO_PKG_VERSION"))?;
        line("instanceName", name)?;
        line("instanceIconKey", name)?;
        line("instanceIconPath", "icon.png")?;
        line("userName", &self.account.name)?;
        line("sessionId", &variables["auth_session"])?;
        for trait_name in &artifacts.traits {
            line("traits", trait_name)?;
        }
        if artifacts.traits.contains("legacyServices") && flag(&self.settings, "OnlineFixes") {
            line("onlineFixes", "true")?;
        }
        line("launcher", launcher(artifacts))?;
        Ok(script)
    }

    pub(super) fn game_command(
        &self,
        java: &Java,
        artifacts: &Artifacts,
        args: &[String],
    ) -> Result<Command, String> {
        self.game_command_with_jars(java, artifacts, args, java::jar)
    }

    pub(super) fn game_command_with_jars(
        &self,
        java: &Java,
        artifacts: &Artifacts,
        args: &[String],
        jar: impl Fn(&str) -> Result<PathBuf, String>,
    ) -> Result<Command, String> {
        let mut classpath = Vec::new();
        if artifacts.traits.contains("legacyLaunch")
            || artifacts.traits.contains("alphaLaunch")
            || (artifacts.traits.contains("legacyServices") && flag(&self.settings, "OnlineFixes"))
        {
            classpath.push(jar("NewLaunchLegacy.jar")?);
        }
        classpath.push(jar("NewLaunch.jar")?);
        classpath.extend(artifacts.libraries.clone());
        classpath.push(artifacts.main_jar.clone());
        let wrapper = setting(&self.settings, "WrapperCommand").trim();
        let mut cmd = if wrapper.is_empty() {
            let mut cmd = Command::new(&java.path);
            cmd.env_clear()
                .envs(java::clean_environment())
                .envs(self.environment(&java.path, args))
                .current_dir(&self.game);
            cmd
        } else {
            let mut cmd = self.wrapper_command(wrapper, &java.path, args)?;
            cmd.arg(java::argument_path(&java.path));
            cmd
        };
        cmd.args(args);
        self.configure_window(&mut cmd, self.game_fullscreen(artifacts));
        cmd.arg(format!(
            "-Djava.library.path={}",
            java::argument_path(&self.path.join("natives")).display()
        ));
        cmd.arg("-cp")
            .arg(
                std::env::join_paths(classpath.iter().map(|path| java::argument_path(path)))
                    .map_err(|e| e.to_string())?,
            )
            .arg("org.prismlauncher.EntryPoint");
        Ok(cmd)
    }

    pub(super) fn configure_window(&self, cmd: &mut Command, fullscreen: bool) {
        if fullscreen {
            cmd.env("SHEEP_GAME_FULLSCREEN", "1");
        } else {
            cmd.env_remove("SHEEP_GAME_FULLSCREEN");
        }
        if let Some(path) = &self.params.tab_selection {
            cmd.env("MINECRAFT_WORKSPACE_TAB_SELECTION", path);
        }
        if let Some(policy) = &self.session.resource_settings {
            cmd.env("SHEEP_RESOURCE_SETTINGS", policy);
        }
        if let Some(marker) = &self.session.ready {
            cmd.env("SHEEP_PLAYER_READY", marker);
        }
        if let Some(agent) = &self.params.window_agent {
            cmd.arg("-Duser.language=en");
            if !fullscreen {
                cmd.arg("-Dapple.awt.UIElement=true");
            }
            cmd.arg(format!(
                "-agentpath:{}={},{},{:.6}",
                agent.path.display(),
                agent.window_id,
                agent.frontend_pid,
                agent.top_inset
            ));
        }
    }
}
