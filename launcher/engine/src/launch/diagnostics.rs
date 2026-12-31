use super::{prepare::Artifacts, script, *};
use crate::metadata::Profile;
use crate::platform_fs::Snapshot;
use std::fs;

const LIST_LIMIT: usize = 1024;
const ARGUMENT_LIMIT: usize = 128;

#[cfg(target_os = "macos")]
fn pressure_name(level: Option<u32>) -> &'static str {
    match level {
        Some(1) => "Green",
        Some(2) => "Yellow",
        Some(4) => "Red",
        _ => "Unknown",
    }
}

#[cfg(target_os = "macos")]
fn sysctl_text(key: &std::ffi::CStr) -> Option<String> {
    let mut buffer = [0u8; 512];
    let mut size = buffer.len();
    let status = unsafe {
        libc::sysctlbyname(
            key.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let value = std::ffi::CStr::from_bytes_until_nul(&buffer)
        .ok()?
        .to_str()
        .ok()?
        .trim();
    (!value.is_empty() && !value.chars().any(char::is_control)).then(|| value.to_owned())
}

#[cfg(target_os = "linux")]
fn cpu_model() -> Option<String> {
    use std::io::{BufRead, BufReader, Read};
    let file = fs::File::open("/proc/cpuinfo").ok()?;
    BufReader::new(file.take(8192))
        .lines()
        .map_while(Result::ok)
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == "model name" && !value.trim().is_empty())
                .then(|| value.trim().to_owned())
        })
}

fn argument_label(arg: &str) -> &str {
    match arg {
        "--username"
        | "--version"
        | "--gameDir"
        | "--assetsDir"
        | "--assetIndex"
        | "--uuid"
        | "--accessToken"
        | "--userType"
        | "--versionType"
        | "--userProperties"
        | "--session"
        | "--clientId"
        | "--xuid"
        | "--tweakClass"
        | "--gameAssets"
        | "--server"
        | "--port"
        | "--quickPlayMultiplayer"
        | "--quickPlaySingleplayer"
        | "--demo"
        | "--width"
        | "--height"
        | "${auth_player_name}"
        | "${auth_uuid}"
        | "${auth_access_token}"
        | "${auth_session}"
        | "${auth_xuid}"
        | "${clientid}"
        | "${user_type}"
        | "${user_properties}"
        | "${version_name}"
        | "${version_type}"
        | "${game_directory}"
        | "${game_assets}"
        | "${assets_root}"
        | "${assets_index_name}"
        | "${library_directory}"
        | "${profile_name}" => arg,
        _ => "[redacted]",
    }
}

impl Job {
    fn log_system_info(&self) {
        #[cfg(unix)]
        let system = rustix::system::uname();
        #[cfg(target_os = "macos")]
        let os = sysctl_text(c"kern.osproductversion")
            .map_or_else(|| "macOS".to_owned(), |version| format!("macOS {version}"));
        #[cfg(not(target_os = "macos"))]
        let os = std::env::consts::OS;
        #[cfg(windows)]
        self.log("LAUNCHER", &format!("OS: {os}"));
        #[cfg(unix)]
        self.log(
            "LAUNCHER",
            &format!(
                "OS: {os} | {} | {}",
                system.sysname().to_string_lossy(),
                system.release().to_string_lossy()
            ),
        );

        #[cfg(target_os = "macos")]
        let cpu = sysctl_text(c"machdep.cpu.brand_string");
        #[cfg(target_os = "linux")]
        let cpu = cpu_model();
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let cpu: Option<String> = None;
        self.log(
            "LAUNCHER",
            &format!("CPU: {}", cpu.as_deref().unwrap_or(std::env::consts::ARCH)),
        );

        #[cfg(target_os = "macos")]
        {
            let pressure = pressure_name(self.pressure_level());
            self.log("LAUNCHER", &format!("Memory pressure level: {pressure}"));
            objc2::rc::autoreleasepool(|_| {
                use objc2_metal::{MTLCopyAllDevices, MTLDevice};
                for device in MTLCopyAllDevices().to_vec() {
                    let name = device.name().to_string();
                    if !name.is_empty() && !name.chars().any(char::is_control) {
                        self.log("LAUNCHER", &format!("GPU: {name}"));
                    }
                }
            });
        }
    }

    fn diagnostic_label<'a>(&self, value: &'a str) -> &'a str {
        let identifier = value.strip_prefix("feature:").unwrap_or(value);
        if identifier.is_empty()
            || identifier.len() > 255
            || !identifier
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-+ ".contains(&b))
            || identifier.split(['.', ' ']).any(|part| {
                part.len() >= 32 || part.bytes().filter(u8::is_ascii_digit).count() >= 16
            })
        {
            return "[redacted]";
        }
        let target = match &self.params.quick_play {
            Some(QuickPlay::Server(address)) => script::target(address).0,
            Some(QuickPlay::World(name) | QuickPlay::SelectedWorld { name, .. }) => name,
            None => "",
        };
        let lower = value.to_ascii_lowercase();
        let private = |name: &str| {
            !name.is_empty()
                && name.len() <= value.len()
                && if name.len() <= 2 {
                    value.eq_ignore_ascii_case(name) && !value.bytes().all(|b| b.is_ascii_digit())
                } else {
                    lower.contains(&name.to_ascii_lowercase())
                }
        };
        if [
            self.account.name.as_str(),
            self.account.client_id.as_str(),
            target,
        ]
        .iter()
        .any(|name| private(name))
            || [
                self.session.instance.as_str(),
                setting(&self.settings, "name"),
            ]
            .iter()
            .any(|name| {
                (value.eq_ignore_ascii_case(name) && !value.bytes().all(|b| b.is_ascii_digit()))
                    || (name.contains(' ') && private(name))
            })
        {
            return "[redacted]";
        }
        value
    }

    fn diagnostic_file(&self, path: &Path) -> String {
        let root = self.engine.data.join("libraries");
        if let Ok(relative) = path.strip_prefix(root) {
            if let Some(name) = relative.to_str()
                && name.len() <= 512
                && name
                    .split('/')
                    .all(|part| self.diagnostic_label(part) == part)
            {
                return format!("libraries/{name}");
            }
            return "[redacted]".into();
        }
        self.diagnostic_label(
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default(),
        )
        .into()
    }

    fn log_entries(
        &self,
        heading: &str,
        entries: impl Iterator<Item = String>,
    ) -> Result<(), String> {
        self.log("LAUNCHER", heading);
        for (index, entry) in entries.take(LIST_LIMIT + 1).enumerate() {
            if self.cancelled() {
                return Err("Aborted".into());
            }
            if index == LIST_LIMIT {
                self.log("LAUNCHER", "  …");
                break;
            }
            self.log("LAUNCHER", &format!("  {entry}"));
        }
        self.log("LAUNCHER", "");
        Ok(())
    }

    fn log_mods(&self, section: &str, heading: &str) -> Result<(), String> {
        let Ok(folder) = self.engine.game_path(&self.game, section) else {
            return Ok(());
        };
        let Ok(files) = fs::read_dir(folder) else {
            return Ok(());
        };
        let mut mods = Vec::new();
        let mut truncated = false;
        for (index, entry) in files.take(LIST_LIMIT + 1).enumerate() {
            if self.cancelled() {
                return Err("Aborted".into());
            }
            if index == LIST_LIMIT {
                truncated = true;
                break;
            }
            let Ok(entry) = entry else { continue };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(meta) = entry.path().linked_snapshot() else {
                continue;
            };
            if !crate::content::allowed(section, &name, &meta) {
                continue;
            }
            let enabled = !name.ends_with(".disabled");
            let base = name.strip_suffix(".disabled").unwrap_or(&name);
            let stem = Path::new(base)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(base);
            mods.push((stem.to_owned(), enabled));
        }
        if mods.is_empty() && !truncated {
            return Ok(());
        }
        mods.sort_by_cached_key(|(name, _)| name.to_ascii_lowercase());
        self.log_entries(
            heading,
            mods.into_iter()
                .map(|(name, enabled)| {
                    let name = self.diagnostic_label(&name);
                    if enabled {
                        format!("[✔] {name}")
                    } else {
                        format!("[✘] {name} (disabled)")
                    }
                })
                .chain(truncated.then(|| "…".to_owned())),
        )
    }

    pub(super) fn log_launch_info(
        &self,
        profile: &Profile,
        artifacts: &Artifacts,
    ) -> Result<(), String> {
        if self.cancelled() {
            return Err("Aborted".into());
        }
        self.log("LAUNCHER", "");
        self.log_system_info();
        self.log("LAUNCHER", "");
        self.log(
            "LAUNCHER",
            &format!("Launcher: {}", script::launcher(artifacts)),
        );
        let class = script::property(profile, "mainClass");
        let class = if class.is_empty() {
            ""
        } else {
            self.diagnostic_label(class)
        };
        self.log("LAUNCHER", &format!("Main class: {class}"));
        self.log("LAUNCHER", "");
        self.log_mods("mods", "Mods:")?;
        self.log_mods("coremods", "Core Mods:")?;
        if !artifacts.jar_mods.is_empty() {
            self.log_entries(
                "Jar Mods:",
                artifacts.jar_mods.iter().map(|p| self.diagnostic_file(p)),
            )?;
        }
        if !artifacts.traits.is_empty() {
            self.log_entries(
                "Traits:",
                artifacts
                    .traits
                    .iter()
                    .map(|s| self.diagnostic_label(s).into()),
            )?;
        }
        for (name, _, _) in self.platform_libraries() {
            self.log("LAUNCHER", &format!("Using system {name}."));
        }
        self.log_entries(
            "Libraries:",
            artifacts
                .libraries
                .iter()
                .chain([&artifacts.main_jar])
                .map(|p| self.diagnostic_file(p)),
        )?;
        self.log_entries(
            "Native libraries:",
            artifacts.natives.iter().map(|p| self.diagnostic_file(p)),
        )?;
        self.log("LAUNCHER", "Natives path:");
        self.log("LAUNCHER", "  natives/");
        self.log("LAUNCHER", "");
        self.log("LAUNCHER", "Minecraft arguments:");
        let tweaker_count = profile
            .components
            .iter()
            .map(|c| array(&c["+tweakers"]).len())
            .sum::<usize>();
        let mut args = if tweaker_count <= ARGUMENT_LIMIT {
            script::minecraft_arguments(profile)
                .take(ARGUMENT_LIMIT + 1)
                .map(argument_label)
                .collect::<Vec<_>>()
        } else {
            script::base_arguments(profile)
                .take(ARGUMENT_LIMIT)
                .map(argument_label)
                .collect::<Vec<_>>()
        };
        if args.len() > ARGUMENT_LIMIT || tweaker_count > ARGUMENT_LIMIT {
            args.truncate(ARGUMENT_LIMIT);
            args.push("…");
        }
        match &self.params.quick_play {
            Some(QuickPlay::Server(_))
                if artifacts
                    .traits
                    .contains("feature:is_quick_play_multiplayer") =>
            {
                args.push("--quickPlayMultiplayer [redacted]");
            }
            Some(QuickPlay::Server(_)) => args.push("--server [redacted] --port [redacted]"),
            Some(_)
                if artifacts
                    .traits
                    .contains("feature:is_quick_play_singleplayer") =>
            {
                args.push("--quickPlaySingleplayer [redacted]");
            }
            _ => {}
        }
        self.log("LAUNCHER", &format!("  {}", args.join(" ")));
        self.log("LAUNCHER", "");
        let size = if flag(&self.settings, "LaunchMaximized") {
            "max (if available)".to_owned()
        } else {
            let width = crate::settings::number(&self.settings, "MinecraftWinWidth");
            let height = crate::settings::number(&self.settings, "MinecraftWinHeight");
            format!("{width} x {height}")
        };
        self.log("LAUNCHER", &format!("Window size: {size}"));
        self.log("LAUNCHER", "");
        if self.cancelled() {
            return Err("Aborted".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, runtime::Java};

    fn profile(components: Vec<Value>) -> Profile {
        Profile {
            minecraft: components[0].clone(),
            components,
            majors: vec![17],
            java_name: String::new(),
        }
    }

    fn artifacts(job: &Job, profile: &Profile) -> Artifacts {
        let java = Java {
            path: PathBuf::from("/bin/false"),
            version: "17.0.1".into(),
            arch: "aarch64".into(),
            vendor: "Fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        };
        Artifacts::new(&job.engine, &job.path, profile, &java, false).unwrap()
    }

    fn lines(events: &async_channel::Receiver<Event>) -> String {
        let mut lines = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let Event::Launch(event) = event {
                let LaunchState::Log {
                    level: LogLevel::Launcher,
                    message,
                } = event.state
                else {
                    panic!("Expected launcher output");
                };
                lines.push(message);
            }
        }
        lines.join("\n")
    }

    #[test]
    fn launch_info_reports_resolved_artifacts_and_redacts_private_values() {
        let (_temp, mut job, events) = super::super::tests::fixture();
        job.settings.insert("name".into(), "Private Pack".into());
        job.settings
            .insert("Env".into(), r#"{"KEY":"private-environment"}"#.into());
        job.settings.insert("LaunchMaximized".into(), "true".into());
        job.settings.insert("UseNativeGLFW".into(), "true".into());
        job.settings
            .insert("CustomGLFWPath".into(), "private-native.dylib".into());
        job.settings.insert("UseNativeSDL".into(), "true".into());
        fs::write(job.engine.data.join("private-native.dylib"), b"fixture").unwrap();
        job.params.window_size = Some([960, 480]);
        job.params.quick_play = Some(QuickPlay::Server("private.example:25566".into()));
        for (folder, files) in [
            (
                "mods",
                &[
                    "zeta.jar.disabled",
                    "Alpha-1.0.jar",
                    "ignored.txt",
                    "Wool.jar",
                ][..],
            ),
            ("coremods", &["core.zip"][..]),
        ] {
            fs::create_dir(job.game.join(folder)).unwrap();
            for name in files {
                fs::write(job.game.join(folder).join(name), b"fixture").unwrap();
            }
        }
        let profile = profile(vec![
            json!({"uid":"net.minecraft", "version":"1.0", "mainClass":"example.Base",
                "minecraftArguments":"--username ${auth_player_name} --uuid ${auth_uuid} --accessToken ${auth_access_token} --gameDir ${game_directory} --custom private-param --other=https://private.invalid/?key=private-query",
                "mainJar":{"name":"qa:client:1","MMC-hint":"local"}}),
            json!({"uid":"qa.loader","mainClass":"example.Loader",
                "+traits":["legacyLaunch","feature:is_quick_play_multiplayer"],
                "+tweakers":["${auth_session}","private-tweaker"]}),
        ]);
        let mut artifacts = artifacts(&job, &profile);
        artifacts
            .jar_mods
            .push(job.path.join("jarmods/addition.jar"));
        artifacts
            .libraries
            .push(job.engine.data.join("libraries/qa/lib/1/lib-1.jar"));
        artifacts
            .natives
            .push(job.engine.data.join("libraries/qa/native/1/native-1.jar"));
        artifacts
            .natives
            .push(job.path.join("libraries/fixture-game-token.jar"));
        job.log_launch_info(&profile, &artifacts).unwrap();
        let output = lines(&events);
        #[cfg(windows)]
        assert!(output.contains("OS: windows"));
        #[cfg(unix)]
        let kernel = rustix::system::uname();
        #[cfg(unix)]
        assert!(output.contains(&format!(
            " | {} | {}\nCPU: ",
            kernel.sysname().to_string_lossy(),
            kernel.release().to_string_lossy()
        )));
        #[cfg(target_os = "macos")]
        {
            assert!(output.contains("OS: macOS"));
            assert!(output.contains("Memory pressure level: "));
            assert_eq!(pressure_name(Some(1)), "Green");
            assert_eq!(pressure_name(Some(2)), "Yellow");
            assert_eq!(pressure_name(Some(4)), "Red");
            assert_eq!(pressure_name(None), "Unknown");
            use objc2_metal::{MTLCopyAllDevices, MTLDevice};
            for device in MTLCopyAllDevices().to_vec() {
                assert!(output.contains(&format!("GPU: {}", device.name())));
            }
        }
        for expected in [
            "Launcher: legacy\nMain class: example.Loader",
            "Mods:\n  [✔] Alpha-1.0\n  [✔] [redacted]\n  [✘] zeta (disabled)",
            "Core Mods:\n  [✔] core",
            "Jar Mods:\n  addition.jar",
            "Traits:\n  feature:is_quick_play_multiplayer\n  legacyLaunch",
            "Using system GLFW.",
            "Libraries:\n  libraries/qa/lib/1/lib-1.jar\n  client-1.jar",
            "Native libraries:\n  libraries/qa/native/1/native-1.jar",
            "Natives path:\n  natives/",
            "Minecraft arguments:\n  --username ${auth_player_name} --uuid ${auth_uuid} --accessToken ${auth_access_token} --gameDir ${game_directory}",
            "--tweakClass ${auth_session} --tweakClass [redacted] --quickPlayMultiplayer [redacted]",
            "Window size: max (if available)",
        ] {
            assert!(output.contains(expected), "Missing {expected}");
        }
        for private in [
            job.account.name.as_str(),
            job.account.id.as_str(),
            job.account.client_id.as_str(),
            job.account.access_token.as_str(),
            job.account.xuid.as_str(),
            job.path.to_str().unwrap(),
            "Private Pack",
            "private-",
            "private.",
            "25566",
            "ignored.txt",
            "Using system SDL.",
        ] {
            assert!(!output.contains(private));
        }
        job.params.window_size = None;
        job.log_launch_info(&profile, &artifacts).unwrap();
        assert!(lines(&events).contains("Window size: max (if available)"));

        job.settings.insert("name".into(), "Minecraft".into());
        job.account.name = "1".into();
        assert_eq!(
            job.diagnostic_label("net.minecraft.client.main.Main"),
            "net.minecraft.client.main.Main"
        );
        assert_eq!(job.diagnostic_label("lib-1.jar"), "lib-1.jar");
        assert_eq!(
            job.diagnostic_file(&artifacts.libraries[0]),
            "libraries/qa/lib/1/lib-1.jar"
        );
    }

    #[test]
    fn console_describes_settings_while_java_uses_the_embedded_pane() {
        let (_temp, mut job, events) = super::super::tests::fixture();
        let profile = profile(vec![json!({
            "uid":"net.minecraft","version":"1.0","mainClass":"example.Client",
            "mainJar":{"name":"qa:client:1","MMC-hint":"local"}
        })]);
        let mut artifacts = artifacts(&job, &profile);
        job.settings
            .insert("MinecraftWinWidth".into(), "740".into());
        job.settings
            .insert("MinecraftWinHeight".into(), "420".into());
        job.params.window_size = Some([360, 410]);
        for legacy in [false, true] {
            if legacy {
                artifacts.traits.insert("legacyLaunch".into());
            }
            for (maximized, expected) in [
                ("false", "Window size: 740 x 420"),
                ("true", "Window size: max (if available)"),
            ] {
                job.settings
                    .insert("LaunchMaximized".into(), maximized.into());
                job.log_launch_info(&profile, &artifacts).unwrap();
                let output = lines(&events);
                let sizes: Vec<_> = output
                    .lines()
                    .filter(|s| s.starts_with("Window size:"))
                    .collect();
                assert_eq!(sizes, [expected]);
                let script = job.launch_script(&profile, &artifacts).unwrap();
                assert!(script.lines().any(|s| s == "windowParams 360x410"));
            }
        }
    }

    #[test]
    fn tweaker_groups_override_prior_names_and_expand_after_merging() {
        let (_temp, job, _) = super::super::tests::fixture();
        let profile = profile(vec![
            json!({"uid":"net.minecraft","version":"1.0", "minecraftArguments":"--version ${version_name}",
                "+tweakers":["Old","Keep","Old","Keep"]}),
            json!({"+tweakers":["${version_name}.Tweaker","Old","Old"]}),
            json!({"+tweakers":["${auth_player_name}","Old","Old"]}),
        ]);
        let script = job
            .launch_script(&profile, &artifacts(&job, &profile))
            .unwrap();
        let params = script
            .lines()
            .filter_map(|line| line.strip_prefix("param "))
            .collect::<Vec<_>>();
        assert_eq!(
            params,
            [
                "--version",
                "1.0",
                "--tweakClass",
                "Keep",
                "--tweakClass",
                "Keep",
                "--tweakClass",
                "1.0.Tweaker",
                "--tweakClass",
                "Wool",
                "--tweakClass",
                "Old",
                "--tweakClass",
                "Old",
            ]
        );
    }

    #[test]
    fn cancelled_launch_skips_diagnostics() {
        let (_temp, job, events) = super::super::tests::fixture();
        let profile = profile(vec![json!({"uid":"net.minecraft","version":"1.0"})]);
        let artifacts = artifacts(&job, &profile);
        job.session.cancel.store(true, Ordering::Release);
        assert_eq!(
            job.log_launch_info(&profile, &artifacts),
            Err("Aborted".into())
        );
        assert!(lines(&events).is_empty());
    }
}
