use super::{Edits, Preferences, launcher, services};
use crate::backend::Backend;
use gpui::{AnyWindowHandle, Context, Window};
use sheep_engine::{GlobalSettings, Reply};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct GlobalState {
    loading: u64,
    pending: Option<PendingSettings>,
    pub(super) pin_save_failed: bool,
    close_after_save: Option<AnyWindowHandle>,
}

struct PendingSettings {
    backend: Arc<Backend>,
    changes: Edits,
    reply: async_channel::Receiver<Reply<GlobalSettings>>,
}

impl GlobalState {
    pub(super) fn saving(&self) -> bool {
        self.pending.is_some()
    }
}

pub(super) fn local_only(key: &str) -> bool {
    key == crate::workspace::restoration::KEY
        || key == crate::workspace::instance_cards::KEY
        || key == crate::workspace::background::PAUSE_KEY
        || key == crate::workspace::pane_animation::KEY
        || crate::workspace::pane_appearance::is_key(key)
        || crate::workspace::toolbar::is_key(key)
        || crate::workspace::tab_icons::is_key(key)
        || crate::workspace::theme::glass::is_key(key)
        || matches!(
            key,
            "AccentSource"
                | "AccentColor"
                | "Theme"
                | "LightTheme"
                | "DarkTheme"
                | "ColorScheme"
                | "InterfaceStyle"
                | "TintWithTheme"
                | "IconTheme"
                | "DockIcon"
                | "Language"
                | crate::workspace::console_pane::KEY
                | "ConsoleWrapLines"
                | "ConsoleColors"
                | "ConsoleFont"
                | "ConsoleFontSize"
                | super::notifications::POSITION_KEY
        )
}

fn mirror(key: &str) -> bool {
    matches!(
        key,
        "ShowConsole"
            | "AutoCloseConsole"
            | "ShowConsoleOnError"
            | "ConsoleMaxLines"
            | "ConsoleOverflowStop"
            | "EditInstanceOnDoubleClick"
            | "InstRenamingMode"
            | "IconsDir"
    )
}

fn legacy_edits(config: &str, values: &Edits) -> Edits {
    if crate::client::setting(config, "PrismSettingsMigrated").is_some() {
        return Edits::new();
    }
    [
        "InstSortMode",
        "ShowConsole",
        "AutoCloseConsole",
        "ShowConsoleOnError",
        "ConsoleMaxLines",
        "ConsoleOverflowStop",
    ]
    .into_iter()
    .filter_map(|key| {
        let local = crate::client::setting(config, key)?;
        let valid = match key {
            "InstSortMode" => matches!(local.as_str(), "Name" | "LastLaunch" | "Playtime"),
            "ConsoleMaxLines" => local
                .parse::<u32>()
                .is_ok_and(|v| (10000..=1000000).contains(&v)),
            _ => matches!(local.as_str(), "true" | "false"),
        };
        (valid && values.get(key)? != &local).then_some((key, local))
    })
    .collect()
}

impl Preferences {
    pub(super) fn load_global_settings(&mut self, cx: &mut Context<Self>) {
        self.global.loading += 1;
        let generation = self.global.loading;
        let Some(backend) = self.sheep.clone() else {
            return;
        };
        cx.spawn(async move |weak, cx| {
            let result = backend.settings().await;
            let _ = weak.update(cx, |this, cx| {
                if this.global.loading != generation {
                    return;
                }
                if let Err(error) = this.receive_settings(&backend, result, &Edits::new(), cx) {
                    this.operation_error = Some(error);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn receive_settings(
        &mut self,
        backend: &Backend,
        result: Reply<GlobalSettings>,
        sent: &Edits,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let snapshot = result?;
        if let Some(pins) = sent.get("PinnedJavaPaths") {
            if snapshot.values.get("PinnedJavaPaths") != Some(pins) {
                return Err("The pinned Java settings were not saved.".into());
            }
            let resolved = snapshot
                .pinned_java_resolved
                .ok_or("Could not check the saved Java pins.")?;
            if self.values["PinnedJavaPaths"] == *pins {
                self.runtime.pin_results = resolved;
                self.runtime.pending_pin = None;
            }
        } else if snapshot.values.get("PinnedJavaPaths") != self.initial.get("PinnedJavaPaths") {
            self.runtime.pin_results.clear();
        }
        for key in services::SERVER_KEYS
            .map(|(key, _)| key)
            .into_iter()
            .chain([services::USER_AGENT_KEY])
        {
            if let Some(default) = snapshot.input_defaults.get(key) {
                self.inputs[key].update(cx, |field, cx| field.set_hint(default.clone(), cx));
            }
        }
        self.java_downloader = snapshot.java_downloader;
        self.system_memory_mib = snapshot.system_memory_mib;
        if sent.contains_key("JavaDir") {
            self.runtime.reset_backend();
            self.java_runtimes = None;
        }
        self.load_managed_java_if_needed(cx);
        let mut values: Edits = self
            .initial
            .keys()
            .filter_map(|&k| snapshot.values.get(k).map(|v| (k, v.clone())))
            .collect();
        launcher::normalize_preferences(&mut values);
        let config = self
            .launcher
            .read_preferences()
            .map_err(|e| e.to_string())?;
        if sent.is_empty() {
            let mut legacy = legacy_edits(&config, &values);
            legacy.retain(|key, _| self.values[key] == self.initial[key]);
            if !legacy.is_empty() {
                return self.save_global_settings(legacy, cx);
            }
        }
        let mut cached = Edits::new();
        cached.insert("PrismSettingsMigrated", "true".into());
        for (key, value) in values {
            if value == "••••••••"
                && matches!(key, "ProxyPass" | "FlameKeyOverride" | "ModrinthToken")
            {
                if let Some(draft) = sent.get(key) {
                    self.initial.insert(key, draft.clone());
                    continue;
                }
                if !self.initial[key].is_empty() {
                    continue;
                }
            }
            let edited = self.values[key] != self.initial[key];
            let replace = sent.get(key).map_or(!edited, |v| v == &self.values[key]);
            if replace && self.values[key] != value {
                self.update_value(key, &value, cx);
                if key == "WorldTools" {
                    self.world_tools = services::WorldTools::new(&value, cx);
                }
            }
            if mirror(key) {
                let local = if key == "IconsDir" && value != "icons" {
                    backend
                        .data_directory()
                        .join(&value)
                        .to_string_lossy()
                        .into_owned()
                } else {
                    value.clone()
                };
                cached.insert(key, local);
            }
            self.initial.insert(key, value);
        }
        cached.retain(|key, value| crate::client::setting(&config, key).as_ref() != Some(value));
        crate::client::save_global_preferences(&self.launcher, &cached)
            .map_err(|e| e.to_string())?;
        if !cached.is_empty() {
            let _ = self.owner.update(cx, |owner, cx| {
                owner.load_library(cx);
                cx.notify();
            });
        }
        Ok(())
    }

    pub(super) fn save_global_settings(
        &mut self,
        changes: Edits,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let result = self.queue_global_settings(changes, cx);
        self.global.pin_save_failed = self.runtime.pending_pin.is_some() && result.is_err();
        result
    }

    fn queue_global_settings(
        &mut self,
        mut changes: Edits,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.runtime.pending_pin.is_some()
            && self.values["PinnedJavaPaths"] == self.initial["PinnedJavaPaths"]
        {
            changes.insert("PinnedJavaPaths", self.values["PinnedJavaPaths"].clone());
        }
        if changes.is_empty() || self.global.saving() {
            return Ok(());
        }
        if (changes.contains_key("InstanceDir") || changes.contains_key("AdditionalInstanceDirs"))
            && self
                .owner
                .upgrade()
                .is_some_and(|owner| owner.read(cx).has_open_editors(cx))
        {
            return Err("Close the instance editor before switching instance folders.".into());
        }
        let backend = self
            .sheep
            .clone()
            .ok_or("The launcher is still starting. Try saving again shortly.")?;
        let updates = changes
            .iter()
            .map(|(&key, value)| (key.to_owned(), value.clone()))
            .collect();
        let response = backend.queue(Backend::settings_update, updates)?;
        self.global.pending = Some(PendingSettings {
            backend,
            changes,
            reply: response.clone(),
        });
        self.global.loading += 1;
        cx.spawn(async move |weak, cx| {
            let result = response
                .recv()
                .await
                .unwrap_or_else(|_| Err("The launcher stopped before saving settings.".into()));
            let _ = weak.update(cx, |this, cx| {
                let Some(pending) = this.global.pending.take() else {
                    return;
                };
                let result = this.receive_global_save(pending, result, cx);
                if let Err(error) = result {
                    this.global.pin_save_failed = this.runtime.pending_pin.is_some();
                    this.save_error = Some(error);
                    if let Some(handle) = this.global.close_after_save.take() {
                        let prefs = cx.weak_entity();
                        cx.defer(move |cx| {
                            let _ = handle.update(cx, |_, window, cx| {
                                let _ =
                                    prefs.update(cx, |prefs, cx| prefs.confirm_discard(window, cx));
                            });
                        });
                    }
                } else {
                    if this.pending_save.is_none() {
                        this.autosave(cx);
                    }
                    if !this.global.saving()
                        && let Some(handle) = this.global.close_after_save.take()
                    {
                        cx.defer(move |cx| {
                            let _ = handle.update(cx, |_, window, cx| {
                                window.dispatch_action(Box::new(crate::CloseAuxiliaryWindow), cx)
                            });
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }

    fn receive_global_save(
        &mut self,
        pending: PendingSettings,
        result: Reply<GlobalSettings>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self
            .sheep
            .as_ref()
            .is_some_and(|b| Arc::ptr_eq(b, &pending.backend))
        {
            return Err("Reopen Launcher Settings and save your changes again.".into());
        }
        self.receive_settings(&pending.backend, result, &pending.changes, cx)
    }

    pub(super) fn finish_pending_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = self.global.pending.take() {
            let result = pending
                .reply
                .recv_blocking()
                .unwrap_or_else(|_| Err("The launcher stopped before saving settings.".into()));
            if let Err(error) = self.receive_global_save(pending, result, cx) {
                self.save_error = Some(error);
            }
        }
    }

    pub(super) fn wait_for_settings(&mut self, window: &Window, _cx: &mut Context<Self>) -> bool {
        if self.global.saving() {
            self.global.close_after_save = Some(window.window_handle());
        }
        self.global.saving()
    }
}
