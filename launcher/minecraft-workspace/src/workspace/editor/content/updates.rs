use crate::backend::Backend;
use gpui::{Context, Div, Role, Stateful, Task, Toggled, div, prelude::*, px};
use sheep_engine::downloads::{
    Check, Dependency, Install, InstallPlan, Outcome, PlannedFile, Review as DownloadReview,
    Selection, Target, Update, VersionRef,
};
use std::collections::{BTreeMap, BTreeSet};

use super::{Editor, FileSelection, Mods, Page, button, color, muted, primary, translate};
use crate::icons::inherited_glyph;
use crate::workspace::editor::downloads::{
    download_control, planned_file_display, resource_target,
};
use crate::workspace::view::add::{dropdown_menu, menu_choice};

const CHANNELS: [(&str, &str); 4] = [
    ("configured", "Use Settings"),
    ("release", "Release Only"),
    ("beta", "Release and Beta"),
    ("alpha", "Release, Beta and Alpha"),
];

#[derive(Default)]
pub(super) enum Updates {
    #[default]
    Closed,
    Options {
        files: Vec<Candidate>,
        channel: usize,
    },
    Checking,
    Problems(Review),
    Review(Review),
    Applying,
    Finished {
        message: String,
        failures: Vec<FileFailure>,
        retry: bool,
    },
}

pub(super) struct Candidate {
    name: String,
    file: FileSelection,
    enabled: bool,
}

#[derive(Default)]
pub(super) struct Review {
    rows: Vec<Replacement>,
    failures: Vec<FileFailure>,
    locked: usize,
    current_message: Option<String>,
}

pub(super) struct FileFailure {
    file: String,
    message: String,
}

struct Replacement {
    file: String,
    update: Update,
    request: DownloadReview,
    plan: InstallPlan,
    enabled: bool,
    checked: bool,
}

struct UpdateOptions {
    target: Target,
    channel: String,
    check_locked_availability: bool,
}

#[derive(Default)]
pub(super) struct ModUpdates {
    open: bool,
    saving: bool,
    scanning: bool,
    outcomes: BTreeMap<String, Result<Outcome, String>>,
    scan: Option<Task<()>>,
    review_ticket: u64,
    saving_locks: BTreeSet<String>,
}

impl ModUpdates {
    pub(super) fn rename_check(&mut self, from: &str, to: &str, revision: &str) {
        let outcome = self.outcomes.remove(from);
        self.outcomes.remove(to);
        if let Some(Ok(mut outcome)) = outcome {
            if let Outcome::Available(update) = &mut outcome {
                update.source.file.id = to.to_owned();
                update.source.file.revision = revision.to_owned();
            }
            self.outcomes.insert(to.to_owned(), Ok(outcome));
        }
    }

    pub(super) fn forget_checks<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        for id in ids {
            self.outcomes.remove(id);
        }
    }
}

async fn check_file(
    backend: &Backend,
    options: &UpdateOptions,
    file: FileSelection,
) -> Result<Outcome, String> {
    let request = Check {
        target: options.target.clone(),
        channel: options.channel.clone(),
        check_locked_availability: options.check_locked_availability,
        file,
    };
    backend
        .run(Backend::instances_download_check, request)
        .await
}

async fn prepare_replacement(
    backend: &Backend,
    options: &UpdateOptions,
    file: Candidate,
    update: Update,
    checked: bool,
) -> Result<Replacement, String> {
    let request = DownloadReview {
        target: options.target.clone(),
        selection: Selection::Replace {
            version: VersionRef {
                project_id: update.project_id.clone(),
                version_id: update.version_id.clone(),
            },
            source: update.source.clone(),
            channel: Some(options.channel.clone()),
        },
    };
    let plan = backend
        .run(Backend::instances_download_review, request.clone())
        .await?;
    Ok(Replacement {
        file: file.label(),
        update,
        request,
        plan,
        enabled: file.enabled,
        checked,
    })
}

impl Candidate {
    fn label(&self) -> String {
        if self.name == self.file.id {
            self.name.clone()
        } else {
            format!("{} · {}", self.name, self.file.id)
        }
    }
}

impl Editor {
    pub(super) fn can_start_resource_update(&self) -> bool {
        self.editable()
            && !self.content.saving
            && !self.content.loading
            && !self.content.mod_updates.saving
            && self.content.mod_updates.saving_locks.is_empty()
            && matches!(self.content.updates, Updates::Closed)
    }

    pub(super) fn open_update_options(&mut self, cx: &mut Context<Self>) {
        if !self.can_start_resource_update() {
            return;
        }
        let content = &self.content;
        let check_all = content.selected.is_empty();
        let files: Vec<_> = if check_all {
            content.listing.items.iter().collect()
        } else {
            content.selection().collect()
        };
        let files = files
            .into_iter()
            .filter(|item| item.can_toggle)
            .map(|item| Candidate {
                file: item.file_selection(),
                name: item.name.clone(),
                enabled: item.enabled,
            })
            .collect::<Vec<_>>();
        if files.is_empty() {
            return;
        }
        if content.section.uses_installed_download_toolbar() {
            let noun = content.section.info().0.to_lowercase();
            let current_message = if files.len() == 1 {
                format!("{} is up to date.", files[0].name)
            } else if check_all {
                format!("All {noun} are up to date.")
            } else {
                format!("All selected {noun} are up to date.")
            };
            let channel = CHANNELS
                .iter()
                .position(|(key, _)| *key == self.update_channel())
                .unwrap_or(0);
            self.check_update_candidates(files, channel, Some(current_message), cx);
        } else {
            self.content.updates = Updates::Options { files, channel: 0 };
            cx.notify();
        }
    }

    fn start_update_check(&mut self, cx: &mut Context<Self>) {
        if !self.editable() || self.backend.is_none() {
            return;
        }
        if !matches!(self.content.updates, Updates::Options { .. }) {
            return;
        }
        let Updates::Options { files, channel } = std::mem::take(&mut self.content.updates) else {
            return;
        };
        self.check_update_candidates(files, channel, None, cx);
    }

    fn check_update_candidates(
        &mut self,
        files: Vec<Candidate>,
        channel: usize,
        current_message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let request = UpdateOptions {
            target: resource_target(
                &self.instance.id,
                self.content.section.key(),
                self.content
                    .world
                    .as_ref()
                    .filter(|_| self.content.section == super::DataPacks),
            ),
            channel: CHANNELS[channel].0.to_owned(),
            check_locked_availability: false,
        };
        if self.content.section == Mods {
            self.content.mod_updates.scan = None;
            self.content.mod_updates.scanning = false;
        }
        self.content.generation = self.content.generation.wrapping_add(1);
        let ticket = self.content.generation;
        self.content.updates = Updates::Checking;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let mut review = Review {
                current_message,
                ..Review::default()
            };
            for file in files {
                let active = view
                    .update(cx, |editor, _| editor.checking_updates(ticket))
                    .unwrap_or(false);
                if !active {
                    return;
                }
                let file_name = file.label();
                match check_file(&backend, &request, file.file.clone()).await {
                    Ok(Outcome::Current) => {}
                    Ok(Outcome::Locked) => review.locked += 1,
                    Ok(Outcome::Available(update)) => {
                        let checked = file.enabled;
                        match prepare_replacement(&backend, &request, file, *update, checked).await
                        {
                            Ok(row) => review.rows.push(row),
                            Err(message) => review.failures.push(FileFailure {
                                file: file_name,
                                message,
                            }),
                        }
                    }
                    Err(message) => review.failures.push(FileFailure {
                        file: file_name,
                        message,
                    }),
                }
            }
            let _ = view.update(cx, |editor, cx| {
                if !editor.checking_updates(ticket) {
                    return;
                }
                editor.content.updates = if review.failures.is_empty() {
                    review.ready()
                } else {
                    Updates::Problems(review)
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn update_channel(&self) -> &str {
        self.content
            .listing
            .update_channel
            .as_deref()
            .unwrap_or(CHANNELS[0].0)
    }

    pub(super) fn check_mod_updates(&mut self, cx: &mut Context<Self>) {
        self.content.mod_updates.outcomes.clear();
        self.resume_mod_update_checks(cx);
    }

    pub(super) fn resume_mod_update_checks(&mut self, cx: &mut Context<Self>) {
        let content = &mut self.content;
        content.mod_updates.scan = None;
        content.mod_updates.scanning = false;
        if self.page != Page::Files(Mods) || !content.listing.mod_update_checks_enabled {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let files = content
            .listing
            .items
            .iter()
            .filter(|item| item.can_toggle && !content.mod_updates.outcomes.contains_key(&item.id))
            .map(|item| item.file_selection())
            .collect::<Vec<_>>();
        if files.is_empty() {
            return;
        }
        let request = UpdateOptions {
            target: resource_target(&self.instance.id, content.section.key(), None),
            channel: content
                .listing
                .update_channel
                .as_deref()
                .unwrap_or(CHANNELS[0].0)
                .to_owned(),
            check_locked_availability: true,
        };
        let generation = content.generation;
        content.mod_updates.scanning = true;
        content.mod_updates.scan = Some(cx.spawn(async move |view, cx| {
            for file in files {
                let active = view
                    .update(cx, |editor, _| {
                        editor.page == Page::Files(Mods) && editor.content.generation == generation
                    })
                    .unwrap_or(false);
                if !active {
                    return;
                }
                let id = file.id.clone();
                let result = check_file(&backend, &request, file).await;
                let _ = view.update(cx, |editor, cx| {
                    if editor.page == Page::Files(Mods) && editor.content.generation == generation {
                        editor.content.mod_updates.outcomes.insert(id, result);
                        cx.notify();
                    }
                });
            }
            let _ = view.update(cx, |editor, cx| {
                if editor.content.generation == generation {
                    editor.content.mod_updates.scanning = false;
                    cx.notify();
                }
            });
        }));
    }

    fn save_update_channel(&mut self, channel: &'static str, cx: &mut Context<Self>) {
        self.content.mod_updates.open = false;
        if self.update_channel() == channel
            || self.content.mod_updates.saving
            || self.content.saving
        {
            cx.notify();
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let generation = self.content.generation;
        let Some(folder) = self.content.folder() else {
            return;
        };
        self.content.mod_updates.saving = true;
        cx.spawn(async move |view, cx| {
            let response = backend
                .run(Backend::set_resource_channel, (folder, channel.to_owned()))
                .await;
            let _ = view.update(cx, |editor, cx| {
                if editor.content.generation != generation {
                    return;
                }
                editor.content.mod_updates.saving = false;
                match response {
                    Ok(_) => {
                        editor.content.listing.update_channel = Some(channel.into());
                        if editor.content.section == Mods {
                            editor.check_mod_updates(cx);
                        }
                    }
                    Err(error) => editor.content.notice = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn update_channel_dropdown(&self, cx: &Context<Self>) -> Div {
        let state = &self.content.mod_updates;
        let channel = self.update_channel();
        let options = CHANNELS.map(|(key, label)| {
            (
                key,
                if key == "configured" {
                    "Use Launcher Settings"
                } else {
                    label
                },
            )
        });
        let label = options
            .iter()
            .find(|(key, _)| *key == channel)
            .map_or(options[0].1, |(_, label)| *label);
        let width = 216.;
        let enabled = self.editable()
            && !self.content.loading
            && !self.content.show_saving()
            && !state.saving;
        let id = self
            .content
            .section
            .resource_accessibility_id("update-channel");
        let trigger = self.resource_control(
            button(id.clone(), "", enabled)
                .w(px(width))
                .justify_start()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(div().min_w_0().truncate().child(translate(label)))
                        .child(inherited_glyph("chevron-down").size(px(14.)).flex_none()),
                )
                .aria_label(format!("Check for updates: {label}"))
                .aria_expanded(state.open),
            id.clone(),
            enabled,
            cx,
            |editor, _, cx| {
                editor.content.mod_updates.open = !editor.content.mod_updates.open;
                cx.notify();
            },
        );
        dropdown_menu(
            trigger,
            state.open.then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(options.map(|(key, label)| {
                        let id = format!("{id}-{key}");
                        self.resource_control(
                            menu_choice(id.clone(), translate(label), key == channel)
                                .focusable()
                                .tab_stop(true)
                                .cursor_pointer(),
                            id,
                            true,
                            cx,
                            move |editor, _, cx| editor.save_update_channel(key, cx),
                        )
                    }))
            }),
            width,
            cx,
            |editor, cx| {
                editor.content.mod_updates.open = false;
                cx.notify();
            },
        )
    }

    pub(super) fn mod_update_icon(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let c = &self.content;
        let item = &c.listing.items[index];
        let outcome = c.mod_updates.outcomes.get(&item.id);
        let available = matches!(outcome, Some(Ok(Outcome::Available(_))));
        let locked = item.update_locked;
        let enabled = available
            && !locked
            && self.editable()
            && !c.loading
            && !c.show_saving()
            && !c.mod_updates.saving
            && !c.mod_updates.saving_locks.contains(&item.id);
        let id = format!("mod-update/{index}");
        let (label, tint) = match outcome {
            Some(Ok(Outcome::Available(update))) if locked => (
                format!(
                    "Update available for {} to {}. Updates locked by the modpack.",
                    item.name, update.new_version
                ),
                "window.accent",
            ),
            Some(Ok(Outcome::Available(update))) => (
                format!("Update {} to {}", item.name, update.new_version),
                "window.accent",
            ),
            Some(Ok(Outcome::Current)) => {
                (format!("{} is up to date", item.name), "window.mutedText")
            }
            Some(Ok(Outcome::Locked)) => (
                format!("Updates locked for {}", item.name),
                "window.mutedText",
            ),
            Some(Err(_)) => (
                format!("Could not check updates for {}", item.name),
                "window.mutedText",
            ),
            None if c.mod_updates.scanning && item.can_toggle => (
                format!("Checking updates for {}", item.name),
                "window.mutedText",
            ),
            None => (
                format!("No known update for {}", item.name),
                "window.mutedText",
            ),
        };
        let button = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(label.clone())
            .size(px(25.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .text_color(color(tint))
            .hover(|style| style.bg(color("window.accent").opacity(0.28)))
            .when(enabled, |icon| {
                icon.focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .focus_visible(|style| style.bg(color("window.accent").opacity(0.28)))
            })
            .when(!available, |icon| icon.opacity(0.65))
            .child(inherited_glyph("download").size(px(16.)));
        let tooltip = match outcome {
            Some(Ok(Outcome::Available(_))) => translate("Update Available!"),
            Some(Ok(Outcome::Current)) => translate("Up to date!"),
            _ => label.into(),
        };
        let button = crate::workspace::account_window::hint_below(button, tooltip);
        let item_id = item.id.clone();
        let generation = c.generation;
        self.resource_control(button, id, enabled, cx, move |editor, _, cx| {
            if editor.content.generation == generation {
                editor.review_mod_update(&item_id, cx);
            }
        })
    }

    pub(super) fn mod_update_lock(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let c = &self.content;
        let item = &c.listing.items[index];
        let locked = item.update_locked;
        let enabled = self.editable()
            && item.can_toggle
            && c.listing.mod_update_checks_enabled
            && !c.loading
            && !c.show_saving()
            && !c.mod_updates.saving_locks.contains(&item.id);
        let id = format!("mod-update-lock/{index}");
        let label = if locked {
            "Unlock updates"
        } else {
            "Lock updates"
        };
        let control = super::resource_row_icon_button(
            &id,
            format!("{label} for {}", item.name),
            if locked { "lock" } else { "lock-open" },
            enabled,
        )
        .aria_toggled(toggled(locked));
        let control = crate::workspace::account_window::hint_below(control, translate(label));
        let item_id = item.id.clone();
        let generation = c.generation;
        self.resource_control(control, id, enabled, cx, move |editor, _, cx| {
            if editor.content.generation == generation {
                editor.set_mod_update_lock(item_id.clone(), !locked, cx);
            }
        })
    }

    fn set_mod_update_lock(&mut self, id: String, locked: bool, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        let c = &mut self.content;
        if self.page != Page::Files(Mods)
            || c.loading
            || c.saving
            || !c.listing.mod_update_checks_enabled
        {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        if !c.mod_updates.saving_locks.insert(id.clone()) {
            return;
        }
        let generation = c.generation;
        cx.spawn(async move |view, cx| {
            let response = backend
                .run(Backend::set_mod_update_lock, (id.clone(), locked))
                .await;
            let _ = view.update(cx, |editor, cx| {
                let c = &mut editor.content;
                if c.generation != generation {
                    return;
                }
                c.mod_updates.saving_locks.remove(&id);
                match response {
                    Ok(_) => {
                        if let Some(item) = c.listing.items.iter_mut().find(|item| item.id == id) {
                            item.update_locked = locked;
                        }
                    }
                    Err(error) => c.notice = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn review_mod_update(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.editable()
            || self.page != Page::Files(Mods)
            || self.content.saving
            || self.content.loading
            || self.content.mod_updates.saving
            || !matches!(self.content.updates, Updates::Closed)
        {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        let Some(item) = self.content.listing.items.iter().find(|item| item.id == id) else {
            return;
        };
        let Some(Ok(Outcome::Available(update))) = self.content.mod_updates.outcomes.get(id) else {
            return;
        };
        if item.update_locked || self.content.mod_updates.saving_locks.contains(id) {
            return;
        }
        let update = (**update).clone();
        let file = Candidate {
            name: item.name.clone(),
            file: item.file_selection(),
            enabled: item.enabled,
        };
        let file_name = file.label();
        let request = UpdateOptions {
            target: resource_target(&self.instance.id, self.content.section.key(), None),
            channel: self.update_channel().to_owned(),
            check_locked_availability: false,
        };
        let generation = self.content.generation;
        self.content.mod_updates.review_ticket += 1;
        let ticket = self.content.mod_updates.review_ticket;
        self.content.updates = Updates::Checking;
        cx.spawn(async move |view, cx| {
            let response = prepare_replacement(&backend, &request, file, update, true).await;
            let _ = view.update(cx, |editor, cx| {
                if !editor.checking_updates(generation)
                    || editor.content.mod_updates.review_ticket != ticket
                {
                    return;
                }
                editor.content.updates = match response {
                    Ok(row) => Updates::Review(Review {
                        rows: vec![row],
                        ..Review::default()
                    }),
                    Err(message) => Updates::Finished {
                        message: "Could not prepare the mod update.".into(),
                        failures: vec![FileFailure {
                            file: file_name,
                            message,
                        }],
                        retry: true,
                    },
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn checking_updates(&self, ticket: u64) -> bool {
        self.page == Page::Files(self.content.section)
            && self.content.generation == ticket
            && matches!(self.content.updates, Updates::Checking)
    }

    fn continue_update_check(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.content.updates, Updates::Problems(_)) {
            return;
        }
        if let Updates::Problems(review) = std::mem::take(&mut self.content.updates) {
            self.content.updates = review.ready();
            cx.notify();
        }
    }

    fn apply_resource_updates(&mut self, cx: &mut Context<Self>) {
        if !self.editable() || self.content.applying_updates {
            return;
        }
        let Some(backend) = self.backend.clone() else {
            return;
        };
        if !matches!(&self.content.updates, Updates::Review(review) if review.rows.iter().any(|row| row.checked))
        {
            return;
        }
        let Updates::Review(review) = std::mem::take(&mut self.content.updates) else {
            return;
        };
        let section = self.content.section;
        self.content.updates = Updates::Applying;
        self.content.applying_updates = true;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let mut count = 0;
            let mut failures = review.failures;
            let mut retry = false;
            let mut mod_ids = Vec::new();
            for row in review.rows.into_iter().filter(|row| row.checked) {
                if section == Mods {
                    mod_ids.push(row.update.source.file.id.clone());
                }
                let request = Install {
                    review: row.request,
                    confirmed: Some(row.plan),
                };
                match backend
                    .run(Backend::instances_download_install, request)
                    .await
                {
                    Ok(result) => {
                        count += 1;
                        if result.metadata_warning {
                            failures.push(FileFailure {
                                file: row.file,
                                message:
                                    "Updated the file, but could not save its update metadata."
                                        .into(),
                            });
                        }
                    }
                    Err(message) => {
                        retry = true;
                        failures.push(FileFailure {
                            file: row.file,
                            message,
                        });
                    }
                }
            }
            let _ = view.update(cx, |editor, cx| {
                editor.content.applying_updates = false;
                if section.uses_installed_download_toolbar() {
                    editor.refresh_resources_in_place(mod_ids, cx);
                } else {
                    editor.load_content(section, false, cx);
                }
                editor.content.updates = Updates::Finished {
                    message: match count {
                        0 => "No resources were updated.".into(),
                        1 => "Updated 1 resource.".into(),
                        count => format!("Updated {count} resources."),
                    },
                    failures,
                    retry,
                };
                if count > 0 {
                    editor.rediscover(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn close_updates(&mut self, cx: &mut Context<Self>) {
        if self.applying_resource_updates() {
            return;
        }
        self.content.updates = Updates::Closed;
        cx.notify();
    }

    pub(super) fn updates_panel(&self, cx: &Context<Self>) -> Option<Div> {
        let panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .min_h_0()
            .id("resource-update-panel")
            .accessibility_id("resource-update-panel")
            .role(Role::Group)
            .aria_label("Resource updates");
        let editable = self.editable();
        let resource_packs = self.content.section.uses_pack_table();
        let resource = self.content.section.info().0.to_lowercase();
        let resource = resource.strip_suffix('s').unwrap_or(&resource);
        let panel = match &self.content.updates {
            Updates::Closed => return None,
            Updates::Options { files, channel } => {
                panel
                    .child(status(format!(
                        "Check {} for updates",
                        count_label(files.len(), "installed resource", "installed resources")
                    )))
                    .child(muted(
                        "Modrinth identifies these files using SHA-512 hashes.",
                    ))
                    .child(
                        div().id("resource-update-channels")
                            .accessibility_id("resource-update-channels")
                            .role(Role::Group)
                            .aria_label("Update channels")
                            .flex().flex_wrap().gap_2().children(
                            CHANNELS
                                .into_iter()
                                .enumerate()
                                .map(|(index, (key, label))| {
                                    let id = format!("resource-update-channel-{key}");
                                    let checked = *channel == index;
                                    download_control(
                                        button(id.clone(), label, editable)
                                            .role(Role::RadioButton)
                                            .aria_label(label)
                                            .aria_toggled(toggled(checked))
                                            .when(checked, |element| {
                                                element.bg(super::color("window.selection"))
                                            }),
                                        id,
                                        editable,
                                        cx,
                                        move |editor, _, cx| {
                                            if let Updates::Options { channel, .. } =
                                                &mut editor.content.updates
                                            {
                                                *channel = index;
                                                cx.notify();
                                            }
                                        },
                                    )
                                }),
                        ),
                    )
                    .child(div().flex().gap_2().child(cancel("Cancel", cx)).child(
                        download_control(
                            primary(
                                "resource-update-provider-modrinth",
                                "Check on Modrinth",
                                editable,
                            ),
                            "resource-update-provider-modrinth",
                            editable,
                            cx,
                            |editor, _, cx| editor.start_update_check(cx),
                        ),
                    ))
            }
            Updates::Checking => panel
                .child(status(if resource_packs { format!("Checking for {resource} updates…") } else { "Checking for updates…".into() }))
                .child(cancel("Cancel", cx)),
            Updates::Problems(review) => {
                panel
                    .child(status("Some resources could not be checked."))
                    .child(failure_list(&review.failures))
                    .child(div().flex().gap_2().child(cancel("Cancel", cx)).child(
                        download_control(
                            primary(
                                "resource-update-continue",
                                "Continue Without These Files",
                                true,
                            ),
                            "resource-update-continue",
                            true,
                            cx,
                            |editor, _, cx| editor.continue_update_check(cx),
                        ),
                    ))
            }
            Updates::Review(review) => {
                let selected = review.rows.iter().filter(|row| row.checked).count();
                let apply = editable && selected > 0;
                panel
                    .child(status(if resource_packs { format!("Review {resource} updates") } else { "Review resource updates".into() }))
                    .child(muted("Replacements keep the current filename and enabled state. Original files are backed up in the instance."))
                    .child(info("resource-update-selection", format!("{selected} of {} selected", review.rows.len())))
                    .when(review.locked > 0, |panel| {
                        panel.child(info("resource-update-locked", skipped_locked(review.locked)))
                    })
                    .child(
                        div().id("resource-update-list")
                            .accessibility_id("resource-update-list")
                            .role(Role::Group)
                            .aria_label("Available updates")
                            .overflow_y_scroll().flex_1().flex().flex_col().gap_3()
                            .children(review.rows.iter().enumerate().map(|(index, row)| replacement_row(index, row, editable, resource_packs, cx))),
                    )
                    .child(
                        div().flex().gap_2().child(cancel("Cancel", cx)).child(download_control(
                            primary(
                                "resource-update-apply",
                                if resource_packs { "Update Checked Packs" } else { "Update Checked Files" },
                                apply,
                            ),
                            "resource-update-apply",
                            apply,
                            cx,
                            |editor, _, cx| editor.apply_resource_updates(cx),
                        )),
                    )
            }
            Updates::Applying => panel
                .child(status("Applying resource updates…"))
                .child(muted("Keep this editor open until the update finishes.")),
            Updates::Finished { message, failures, retry } => panel
                .child(status(message.clone()))
                .when(!failures.is_empty(), |panel| {
                    panel.child(failure_list(failures))
                })
                .when(*retry, |panel| {
                    panel.child(info("resource-update-retry", "Check for updates again before retrying failed files. Update plans may have changed."))
                })
                .child(cancel("Done", cx)),
        };
        Some(div().flex().flex_col().min_h_0().flex_1().child(panel))
    }
}

impl Review {
    fn ready(self) -> Updates {
        if self.rows.is_empty() {
            let message = if !self.failures.is_empty() {
                "No updates found for the resources that could be checked.".into()
            } else if self.locked > 0 {
                format!("No updates found. {}", skipped_locked(self.locked))
            } else {
                self.current_message
                    .unwrap_or_else(|| "The checked resources are up to date.".into())
            };
            Updates::Finished {
                message,
                failures: self.failures,
                retry: false,
            }
        } else {
            Updates::Review(self)
        }
    }
}

fn toggled(selected: bool) -> Toggled {
    if selected {
        Toggled::True
    } else {
        Toggled::False
    }
}

fn status(label: impl Into<gpui::SharedString>) -> impl IntoElement {
    let label = label.into();
    div()
        .id("resource-update-status")
        .accessibility_id("resource-update-status")
        .role(Role::Status)
        .aria_label(label.clone())
        .text_lg()
        .child(label)
}

fn count_label(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count == 1 { singular } else { plural })
}

fn skipped_locked(count: usize) -> String {
    format!(
        "Skipped {}.",
        count_label(count, "locked resource", "locked resources")
    )
}

fn info(
    id: impl Into<gpui::SharedString>,
    label: impl Into<gpui::SharedString>,
) -> impl IntoElement {
    let id = id.into();
    let label = label.into();
    muted(label.clone())
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::Label)
        .aria_label(label)
}

fn replacement_row(
    index: usize,
    row: &Replacement,
    editable: bool,
    resource_pack: bool,
    cx: &Context<Editor>,
) -> Div {
    let id = format!("resource-update-row-{index}");
    let update = &row.update;
    let channel = match update.release_type.as_str() {
        "release" => "Release",
        "beta" => "Beta",
        "alpha" => "Alpha",
        other => other,
    };
    let label = format!(
        "{} · {} → {} · {channel} · Modrinth",
        update.name, update.current_version, update.new_version
    );
    let accessible_label = format!(
        "Update {}, from {} to {}, {channel}, Modrinth",
        row.file, update.current_version, update.new_version
    );
    let state = if row.enabled { "Enabled" } else { "Disabled" };
    let toggle = if resource_pack {
        super::resource_checkbox(&id, toggled(row.checked), editable)
            .p_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().child(update.name.clone()))
                    .child(muted(format!(
                        "{} → {} · {channel} · Modrinth",
                        update.current_version, update.new_version
                    ))),
            )
    } else {
        button(id.clone(), label, editable)
            .role(Role::CheckBox)
            .aria_toggled(toggled(row.checked))
            .when(row.checked, |element| {
                element.bg(super::color("window.selection"))
            })
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(download_control(
            toggle.aria_label(accessible_label),
            id,
            editable,
            cx,
            move |editor, _, cx| {
                if let Updates::Review(review) = &mut editor.content.updates
                    && let Some(row) = review.rows.get_mut(index)
                {
                    row.checked = !row.checked;
                    cx.notify();
                }
            },
        ))
        .child(info(
            format!("resource-update-file-{index}"),
            format!("{} · {state}", row.file),
        ))
        .children(dependency_files(
            index,
            "required",
            "Required files to install",
            &row.plan.dependencies,
        ))
        .children(dependency_files(
            index,
            "installed",
            "Required files already installed",
            &row.plan.satisfied_dependencies,
        ))
        .when(row.plan.manual_count > 0, |row_view| {
            let count = count_label(
                row.plan.manual_count,
                "required dependency",
                "required dependencies",
            );
            let verb = if row.plan.manual_count == 1 {
                "needs"
            } else {
                "need"
            };
            row_view
                .child(info(
                    format!("resource-update-manual-warning-{index}"),
                    format!("{count} {verb} manual installation or verification before launching."),
                ))
                .children(manual_references(index, &row.plan.manual_dependencies))
                .when(
                    row.plan.manual_count > row.plan.manual_dependencies.len(),
                    |row_view| {
                        let remaining = row.plan.manual_count - row.plan.manual_dependencies.len();
                        row_view.child(info(
                            format!("resource-update-manual-more-{index}"),
                            format!(
                                "{} omitted from this preview.",
                                count_label(
                                    remaining,
                                    "additional reference",
                                    "additional references"
                                )
                            ),
                        ))
                    },
                )
        })
        .when(!update.changelog.trim().is_empty(), |row_view| {
            row_view.child(info(
                format!("resource-update-changelog-{index}"),
                format!("Changelog\n{}", update.changelog),
            ))
        })
}

fn dependency_files(
    index: usize,
    kind: &str,
    label: &'static str,
    files: &[PlannedFile],
) -> Option<impl IntoElement> {
    if files.is_empty() {
        return None;
    }
    let id = format!("resource-update-{kind}-dependencies-{index}");
    Some(
        div()
            .id(id.clone())
            .accessibility_id(id)
            .role(Role::Group)
            .aria_label(label)
            .flex()
            .flex_col()
            .child(muted(label))
            .children(files.iter().enumerate().map(|(file_index, file)| {
                info(
                    format!("resource-update-{kind}-dependency-{index}-{file_index}"),
                    planned_file_display(file),
                )
            })),
    )
}

fn manual_references(
    index: usize,
    references: &[Dependency],
) -> impl Iterator<Item = impl IntoElement> + '_ {
    references
        .iter()
        .enumerate()
        .map(move |(reference_index, dependency)| {
            let reference = match (
                dependency.project_id.as_str(),
                dependency.version_id.as_str(),
            ) {
                ("", "") => "Modrinth reference unavailable".into(),
                (project, "") => format!("Modrinth project {project}"),
                ("", version) => format!("Modrinth version {version}"),
                (project, version) => format!("Modrinth project {project} · Version {version}"),
            };
            info(
                format!("resource-update-manual-reference-{index}-{reference_index}"),
                reference,
            )
        })
}

fn failure_list(failures: &[FileFailure]) -> impl IntoElement {
    div()
        .id("resource-update-failures")
        .accessibility_id("resource-update-failures")
        .role(Role::Group)
        .aria_label("Update failures")
        .overflow_y_scroll()
        .max_h(px(360.))
        .flex()
        .flex_col()
        .gap_2()
        .children(failures.iter().enumerate().map(|(index, failure)| {
            let id = format!("resource-update-failure-{index}");
            let label = format!("{} · {}", failure.file, failure.message);
            div()
                .id(id.clone())
                .accessibility_id(id)
                .role(Role::Alert)
                .aria_label(label)
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(failure.file.clone()),
                )
                .child(muted(failure.message.clone()))
        }))
}

fn cancel(label: &'static str, cx: &Context<Editor>) -> impl IntoElement {
    download_control(
        button("resource-update-close", label, true),
        "resource-update-close",
        true,
        cx,
        |editor, _, cx| editor.close_updates(cx),
    )
}
