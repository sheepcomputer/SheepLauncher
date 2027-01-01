#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
mod backend;
#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
mod client;
#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
mod icons;
#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
mod keybindings;
#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
mod launch;
#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
mod platform;
#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
#[path = "../ui/mod.rs"]
mod workspace;

#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
gpui::actions!(launcher, [Quit, CloseAuxiliaryWindow]);

#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
fn configure_shortcuts(
    bindings: &keybindings::TabKeybindings,
    cx: &mut gpui::App,
) -> Result<(), String> {
    configure_launcher_shortcuts(bindings, cx);
    configure_focus_shortcut(bindings).inspect_err(|_| {
        #[cfg(not(windows))]
        platform::register_tabs_hotkey(None);
    })
}

#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
fn configure_launcher_shortcuts(bindings: &keybindings::TabKeybindings, cx: &mut gpui::App) {
    use gpui::{Action, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem};
    use keybindings::{PaneAction, TabCommand, WORKSPACE_KEY_CONTEXT};

    let workspace_context = KeyBindingContextPredicate::parse(WORKSPACE_KEY_CONTEXT).unwrap();
    let auxiliary_close_context =
        KeyBindingContextPredicate::parse("AuxiliaryWindow && !TextInput").unwrap();
    let close = if cfg!(windows) { "ctrl-w" } else { "cmd-w" };
    let mut keys = vec![KeyBinding::new(
        close,
        CloseAuxiliaryWindow,
        Some("AuxiliaryWindow"),
    )];
    let mut tab_items = Vec::new();
    let mut pane_items = Vec::new();
    for command in TabCommand::all() {
        let action: Box<dyn Action> = match command {
            TabCommand::New => Box::new(workspace::NewTab),
            TabCommand::Rename => Box::new(workspace::RenameTab),
            TabCommand::Close => Box::new(workspace::CloseTab),
            TabCommand::Next => Box::new(workspace::NextTab),
            TabCommand::Previous => Box::new(workspace::PreviousTab),
            TabCommand::Palette => Box::new(workspace::OpenCommandPalette),
            TabCommand::Settings => Box::new(workspace::OpenLauncherSettings),
            TabCommand::FocusTabBar => Box::new(workspace::FocusTabBar),
            TabCommand::Quit => Box::new(Quit),
            TabCommand::Pane(action) => Box::new(action),
            TabCommand::Group(action) => Box::new(action),
            TabCommand::Instance(action) => Box::new(action),
        };
        let context = matches!(
            command,
            TabCommand::Rename
                | TabCommand::Pane(_)
                | TabCommand::Group(_)
                | TabCommand::Instance(_)
        )
        .then(|| workspace_context.clone().into());
        for binding in bindings.bindings(command) {
            let keystroke = binding.gpui_binding();
            keys.push(
                KeyBinding::load(
                    &keystroke,
                    action.boxed_clone(),
                    context.clone(),
                    false,
                    None,
                    cx,
                )
                .expect("validated shortcut must round-trip through GPUI"),
            );
            if command == TabCommand::Pane(PaneAction::Close) && keystroke != close {
                keys.push(
                    KeyBinding::load(
                        &keystroke,
                        Box::new(CloseAuxiliaryWindow),
                        Some(auxiliary_close_context.clone().into()),
                        false,
                        None,
                        cx,
                    )
                    .expect("validated shortcut must round-trip through GPUI"),
                );
            }
        }
        if !matches!(
            command,
            TabCommand::Settings
                | TabCommand::Palette
                | TabCommand::Quit
                | TabCommand::Group(_)
                | TabCommand::Instance(_)
        ) {
            if command == TabCommand::FocusTabBar {
                tab_items.push(MenuItem::separator());
            }
            let items = if matches!(command, TabCommand::Pane(_)) {
                &mut pane_items
            } else {
                &mut tab_items
            };
            items.push(MenuItem::Action {
                name: command.label().into(),
                action,
                os_action: None,
                checked: false,
                disabled: false,
            });
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(keys);
    cx.set_menus([
        Menu {
            name: "Minecraft Workspace".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Settings…", workspace::OpenLauncherSettings),
                MenuItem::action("Command Palette…", workspace::OpenCommandPalette),
                MenuItem::separator(),
                MenuItem::action(TabCommand::Quit.label(), Quit),
            ],
        },
        Menu {
            name: "Tab".into(),
            disabled: false,
            items: tab_items,
        },
        Menu {
            name: "Pane".into(),
            disabled: false,
            items: pane_items,
        },
    ]);
    #[cfg(not(windows))]
    platform::set_launcher_menu_icons(cx);
}

#[cfg(any(target_os = "macos", all(clippy, workspace_linux_lint)))]
fn configure_focus_shortcut(bindings: &keybindings::TabKeybindings) -> Result<(), String> {
    let binding = bindings.binding(keybindings::TabCommand::FocusTabBar);
    let row = binding.map(keybindings::TabBinding::native_row);
    if platform::register_tabs_hotkey(row.as_deref()) {
        return Ok(());
    }
    Err(match binding {
        Some(binding) => format!(
            "macOS couldn’t register {} for the global Focus Tab Bar shortcut.",
            binding.display()
        ),
        None => "macOS couldn’t remove the global Focus Tab Bar shortcut.".into(),
    })
}

#[cfg(windows)]
fn configure_focus_shortcut(_: &keybindings::TabKeybindings) -> Result<(), String> {
    // GPUI handles the shortcut inside the launcher window.
    Ok(())
}

#[cfg(any(target_os = "macos", all(clippy, workspace_linux_lint)))]
fn listen_for_shutdown(cx: &gpui::App) {
    use async_signal::{Signal, Signals};
    use futures_lite::StreamExt;

    let mut signals = match Signals::new([Signal::Term, Signal::Int, Signal::Hup]) {
        Ok(signals) => signals,
        Err(error) => {
            eprintln!("Could not listen for shutdown signals: {error}");
            return;
        }
    };
    cx.spawn(async move |cx| match signals.next().await {
        Some(Ok(_)) => cx.update(|app| app.quit()),
        Some(Err(error)) => eprintln!("Could not receive a shutdown signal: {error}"),
        None => {}
    })
    .detach();
}

#[cfg(any(windows, target_os = "macos", all(clippy, workspace_linux_lint)))]
fn main() {
    // GPUI's DirectComposition target can obscure native OpenGL children.
    // Select the HWND swap chain before GPUI initializes its graphics session.
    #[cfg(windows)]
    // SAFETY: Windows supports process environment changes at startup.
    unsafe {
        std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "1");
    }

    use gpui::{QuitMode, TitlebarOptions, WindowOptions, prelude::*};
    #[cfg(not(windows))]
    use gpui::{point, px};

    use backend::{Configuration, Invocation, OpenRequest};
    fn fail(error: String) -> ! {
        eprintln!("{error}");
        std::process::exit(1)
    }
    let Some(mut invocation) = Invocation::from_args().unwrap_or_else(|e| fail(e)) else {
        return;
    };
    let support =
        client::WorkspaceStore::application_support().unwrap_or_else(|e| fail(e.to_string()));
    let mut config =
        Configuration::detect(&support, invocation.data.as_deref()).unwrap_or_else(|e| fail(e));
    let requests = backend::OpenQueue::new();
    let owner = config
        .claim_frontend(&mut invocation, requests.clone())
        .unwrap_or_else(|e| fail(e));
    if owner.is_none() && !matches!(invocation.request, OpenRequest::Activate) {
        config
            .forward(&invocation.request)
            .unwrap_or_else(|e| fail(e));
        return;
    }

    let application = gpui_platform::application()
        .with_assets(icons::LauncherIcons)
        .with_quit_mode(QuitMode::LastWindowClosed);
    let reopen = requests.clone();
    application.on_reopen(move |_| {
        reopen.push(OpenRequest::Activate);
    });
    let imports = requests.clone();
    application.on_open_urls(move |mut urls| {
        urls.retain(|url| OpenRequest::supports_import_url(url));
        for batch in urls.chunks(32) {
            imports.push(OpenRequest::Import {
                urls: batch.to_vec(),
            });
        }
    });
    application.run(move |cx| {
        let Some(owner) = owner else {
            let mut request = requests.pop().unwrap_or(OpenRequest::Activate);
            loop {
                config.forward(&request).unwrap_or_else(|e| fail(e));
                let Some(next) = requests.pop() else { break };
                request = next;
            }
            std::process::exit(0);
        };
        #[cfg(not(windows))]
        listen_for_shutdown(cx);
        gpui_component::init(cx);
        cx.set_reduce_motion(platform::reduce_motion());
        cx.on_action(|_: &Quit, cx| cx.quit());
        #[cfg(not(windows))]
        cx.on_app_quit(|_| {
            platform::prepare_windows_for_shutdown();
            std::future::ready(())
        })
        .detach();
        cx.open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Minecraft Workspace".into()),
                    appears_transparent: !cfg!(windows),
                    #[cfg(windows)]
                    traffic_light_position: None,
                    #[cfg(not(windows))]
                    traffic_light_position: Some(point(
                        px(workspace::WINDOW_CONTROLS_LEFT),
                        px(15.0),
                    )),
                }),
                is_minimizable: true,
                app_owns_titlebar_drag: !cfg!(windows),
                ..platform::overview_window_options(cx)
            },
            move |window, cx| cx.new(|cx| workspace::Workspace::new(window, owner, invocation, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(not(any(windows, target_os = "macos", all(clippy, workspace_linux_lint))))]
fn main() {
    eprintln!("Minecraft Workspace currently requires macOS or Windows.");
}
