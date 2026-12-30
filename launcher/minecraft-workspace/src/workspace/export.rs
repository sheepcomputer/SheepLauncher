use crate::backend::Backend;
use gpui::{AppContext, Context, FocusHandle};
use sheep_engine::{ArchivePreview, ExportFormat, ExportRequest, ExportSelection};

use super::{Dialog, TextInput, Workspace};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub(super) struct Selection {
    pub(super) files: Vec<String>,
    pub(super) nodes: Vec<(String, Range<usize>)>,
    pub(super) selected: BTreeSet<String>,
    expanded: BTreeSet<String>,
    pub(super) sizes: BTreeMap<String, u64>,
}

impl Selection {
    fn new(ArchivePreview { mut files, sizes }: ArchivePreview) -> Self {
        let sizes = files.iter().cloned().zip(sizes).collect();
        files.sort_unstable();
        files.dedup();
        let mut nodes = BTreeMap::<String, Range<usize>>::new();
        for (index, path) in files.iter().enumerate() {
            for end in path
                .match_indices('/')
                .map(|(slash, _)| slash + 1)
                .chain(std::iter::once(path.len()))
            {
                nodes
                    .entry(path[..end].to_owned())
                    .and_modify(|range| range.end = index + 1)
                    .or_insert(index..index + 1);
            }
        }
        Self {
            selected: files
                .iter()
                .filter(|path| ArchivePreview::default_file(path))
                .cloned()
                .collect(),
            files,
            nodes: nodes.into_iter().collect(),
            expanded: BTreeSet::new(),
            sizes,
        }
    }

    pub(super) fn changed(&self) -> bool {
        self.files
            .iter()
            .any(|path| self.selected.contains(path) != ArchivePreview::default_file(path))
    }

    fn reset(&mut self) {
        self.selected = self
            .files
            .iter()
            .filter(|path| ArchivePreview::default_file(path))
            .cloned()
            .collect();
    }

    fn refresh(&mut self, preview: ArchivePreview) {
        let mut next = Self::new(preview);
        // New files haven't been reviewed. Keep only the user's existing
        // selections, even when the new files would be selected by default.
        self.selected.retain(|path| next.sizes.contains_key(path));
        self.expanded.retain(|path| {
            next.nodes
                .binary_search_by(|(node, _)| node.cmp(path))
                .is_ok()
        });
        next.selected = std::mem::take(&mut self.selected);
        next.expanded = std::mem::take(&mut self.expanded);
        *self = next;
    }

    pub(super) fn visible(&self, path: &str) -> bool {
        path.trim_end_matches('/')
            .match_indices('/')
            .all(|(slash, _)| self.expanded.contains(&path[..=slash]))
    }

    pub(super) fn expanded(&self, path: &str) -> bool {
        self.expanded.contains(path)
    }

    pub(super) fn set_expanded(&mut self, index: usize, expanded: bool) {
        let (path, _) = &self.nodes[index];
        if expanded {
            self.expanded.insert(path.clone());
        } else {
            self.expanded.remove(path);
        }
    }

    pub(super) fn toggle_selected(&mut self, index: usize) {
        let files = &self.files[self.nodes[index].1.clone()];
        if files.iter().all(|file| self.selected.contains(file)) {
            for file in files {
                self.selected.remove(file);
            }
        } else {
            self.selected.extend(files.iter().cloned());
        }
    }
}

pub(super) struct ExportDialog {
    pub(super) format: &'static str,
    pub(super) format_open: bool,
    pub(super) pack_name: gpui::Entity<TextInput>,
    pub(super) version: gpui::Entity<TextInput>,
    pub(super) summary: gpui::Entity<TextInput>,
    pub(super) search: gpui::Entity<TextInput>,
    pub(super) author: gpui::Entity<TextInput>,
    pub(super) references: bool,
    pub(super) selection: Option<Selection>,
    loading: bool,
    id: String,
    pub(super) name: String,
    pub(super) focus: FocusHandle,
    writing: bool,
}

impl ExportDialog {
    pub(super) fn status(&self) -> &'static str {
        if self.loading {
            "Reading selected folders…"
        } else if self.writing {
            "Exporting instance…"
        } else {
            "Choosing an archive destination…"
        }
    }
}

impl Workspace {
    pub(super) fn change_export(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ExportDialog),
    ) {
        if !self.busy
            && let Some(Dialog::Export(export)) = &mut self.dialog
        {
            change(export);
            self.dialog_error = None;
            cx.notify();
        }
    }

    pub(super) fn open_instance_export(
        &mut self,
        id: String,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let pack_name = cx.new(|cx| {
            TextInput::new(&name, "Pack name", cx)
                .accessible_id("export-pack-name")
                .accessible_label(super::preferences::translate("Pack name"))
        });
        let summary = cx.new(|cx| {
            TextInput::new("", "Optional summary", cx)
                .visible_rows(2.)
                .accessible_id("export-summary")
                .accessible_label(super::preferences::translate("Pack summary"))
        });
        let search = cx.new(|cx| {
            TextInput::new("", "Search files…", cx)
                .accessible_id("export-file-search")
                .accessible_label(super::preferences::translate("Search files"))
        });
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        let version = cx.new(|cx| {
            TextInput::new("1.0.0", "Pack version", cx)
                .accessible_id("export-version")
                .accessible_label(super::preferences::translate("Pack version"))
        });
        let author = cx.new(|cx| {
            TextInput::new("", "Author", cx)
                .accessible_id("export-author")
                .accessible_label(super::preferences::translate("Pack author"))
        });
        self.show_dialog(
            Dialog::Export(Box::new(ExportDialog {
                id,
                name,
                pack_name,
                version,
                summary,
                search,
                author,
                format: "instance",
                format_open: false,
                references: false,
                selection: None,
                loading: false,
                focus: cx.focus_handle(),
                writing: false,
            })),
            cx,
        );
        self.preview_export(cx);
    }

    pub(super) fn reset_export_selection(&mut self, cx: &mut Context<Self>) {
        if !self.busy
            && let Some(Dialog::Export(export)) = &mut self.dialog
            && let Some(selection) = &mut export.selection
        {
            selection.reset();
            export
                .search
                .update(cx, |search, cx| search.set_value(String::new(), cx));
            self.dialog_error = None;
            cx.notify();
        }
    }

    pub(super) fn preview_export(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(backend) = self.sheep_backend().cloned() else {
            self.report_error("The launcher is still starting.".into(), cx);
            return;
        };
        let Some(Dialog::Export(export)) = &mut self.dialog else {
            return;
        };
        let id = export.id.clone();
        self.busy = true;
        self.dialog_error = None;
        export.loading = true;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = backend.run(Backend::instances_export_preview, id).await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.busy = false;
                if let Some(Dialog::Export(export)) = &mut workspace.dialog {
                    export.loading = false;
                    match result {
                        Ok(preview) => match &mut export.selection {
                            Some(selection) => selection.refresh(preview),
                            None => export.selection = Some(Selection::new(preview)),
                        },
                        Err(error) => workspace.dialog_error = Some(error),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn submit_export(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Export(export)) = &self.dialog else {
            return;
        };
        let Some(backend) = self.sheep_backend().cloned() else {
            self.report_error("The launcher is still starting.".into(), cx);
            return;
        };
        #[allow(deprecated)]
        let Some(directory) = std::env::home_dir() else {
            self.report_error("Couldn’t find your home folder.".into(), cx);
            return;
        };
        let pack_name = export.pack_name.read(cx).value().trim();
        let summary = export.summary.read(cx).value();
        if export.format != "instance" && pack_name.encode_utf16().count() > 256 {
            self.dialog_error = Some("The pack name is too long.".into());
            cx.notify();
            return;
        }
        if export.format == "modrinth" && summary.encode_utf16().count() > 4096 {
            self.dialog_error = Some("The pack summary is too long.".into());
            cx.notify();
            return;
        }
        let mut name = if export.format == "instance" || pack_name.is_empty() {
            export.name.as_str()
        } else {
            pack_name
        }
        .replace(['/', ':'], "-")
        .trim_matches(|character: char| character == '.' || character.is_whitespace())
        .to_owned();
        name.truncate(name.floor_char_boundary(240));
        let extension = if export.format == "modrinth" {
            "mrpack"
        } else {
            "zip"
        };
        let filename = format!(
            "{}.{extension}",
            if name.is_empty() { "Instance" } else { &name }
        );
        let prompt = cx.prompt_for_new_path(&directory, Some(&filename));
        let id = export.id.clone();
        let format = match export.format {
            "modrinth" => ExportFormat::Modrinth {
                name: pack_name.to_owned(),
                version: export.version.read(cx).value().to_owned(),
                summary: summary.to_owned(),
            },
            "curseforge" => ExportFormat::CurseForge {
                name: pack_name.to_owned(),
                version: export.version.read(cx).value().to_owned(),
                author: export.author.read(cx).value().to_owned(),
                references: export.references,
            },
            _ => ExportFormat::Instance,
        };
        let selection = export.selection.as_ref().map(|selection| ExportSelection {
            files: selection.selected.clone(),
            include_directories: !selection.changed(),
        });
        self.busy = true;
        self.dialog_error = None;
        cx.notify();

        cx.spawn(async move |workspace, cx| {
            let path = match prompt.await {
                Ok(Ok(path)) => Ok(path),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Err("Couldn’t open the save panel.".into()),
            };
            let result = match path {
                Ok(Some(mut path)) => {
                    if !path
                        .extension()
                        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(extension))
                    {
                        path.as_mut_os_string().push(format!(".{extension}"));
                    }
                    if path.to_str().is_some() {
                        if workspace
                            .update(cx, |workspace, cx| {
                                if let Some(Dialog::Export(export)) = &mut workspace.dialog {
                                    export.writing = true;
                                    cx.notify();
                                }
                            })
                            .is_err()
                        {
                            return;
                        }
                        backend
                            .run(
                                Backend::instances_export,
                                ExportRequest {
                                    instance_id: id,
                                    path,
                                    format,
                                    selection,
                                },
                            )
                            .await
                            .map(|_| true)
                    } else {
                        Err("The archive filename must be valid UTF-8.".into())
                    }
                }
                Ok(None) => Ok(false),
                Err(error) => Err(error),
            };
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.busy = false;
                if let Some(Dialog::Export(export)) = &mut workspace.dialog {
                    export.writing = false;
                }
                match result {
                    Ok(true) => {
                        workspace.close_dialog(cx);
                    }
                    Ok(false) => {}
                    Err(error) => workspace.report_error(error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_export_keeps_reviewed_files_and_expansion_without_adding_files() {
        let mut selection = Selection::new(ArchivePreview {
            files: ["config/keep", "config/skip", "mods/stale", "options.txt"]
                .map(str::to_owned)
                .into(),
            sizes: vec![1, 2, 3, 4],
        });
        selection
            .expanded
            .extend(["config/".into(), "mods/".into()]);
        selection.selected.remove("config/skip");
        selection.selected.insert("options.txt".into());
        selection.refresh(ArchivePreview {
            files: ["config/new", "options.txt", "config/skip", "config/keep"]
                .map(str::to_owned)
                .into(),
            sizes: vec![10, 40, 20, 11],
        });
        assert_eq!(
            selection.selected,
            BTreeSet::from(["config/keep".into(), "options.txt".into()])
        );
        assert_eq!(selection.expanded, BTreeSet::from(["config/".into()]));
        assert_eq!(selection.sizes["config/keep"], 11);
        assert!(!selection.sizes.contains_key("mods/stale"));
        assert!(selection.changed());
        selection.reset();
        assert!(!selection.changed());
        assert!(selection.selected.contains("config/new"));
        assert!(!selection.selected.contains("options.txt"));
    }

    #[test]
    fn export_debug_display_settings_independently_of_options_and_nested_config() {
        let mut selection = Selection::new(ArchivePreview {
            files: [
                "options.txt",
                "debug-profile.json",
                "config/debug-profile.json",
            ]
            .map(str::to_owned)
            .to_vec(),
            sizes: vec![11, 22, 33],
        });
        let index = selection
            .nodes
            .iter()
            .position(|(path, _)| path == "debug-profile.json")
            .unwrap();
        let standard = BTreeSet::from(["config/debug-profile.json".to_owned()]);
        assert_eq!(selection.selected, standard);
        assert_eq!(selection.sizes["debug-profile.json"], 22);
        assert!(!selection.changed());
        selection.toggle_selected(index);
        assert!(selection.changed());
        assert!(selection.selected.contains("debug-profile.json"));
        assert!(!selection.selected.contains("options.txt"));
        assert!(selection.selected.contains("config/debug-profile.json"));
        selection.reset();
        assert_eq!(selection.selected, standard);
        assert!(!selection.changed());
    }
}
