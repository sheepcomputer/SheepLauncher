use gpui::{AppContext, Context, FocusHandle};
use serde::Deserialize;
use serde_json::json;

use super::{Dialog, TextInput, Workspace};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

fn default_file(path: &str) -> bool {
    path != "options.txt" && !path.starts_with("saves/")
}

#[derive(Deserialize)]
struct ArchivePreview {
    files: Vec<String>,
    #[serde(default)]
    sizes: Vec<u64>,
}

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
                .filter(|path| default_file(path))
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
            .any(|path| self.selected.contains(path) != default_file(path))
    }

    fn reset(&mut self) {
        self.selected = self
            .files
            .iter()
            .filter(|path| default_file(path))
            .cloned()
            .collect();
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

    pub(super) fn preview_export(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(backend) = self.sheep_backend().cloned() else {
            self.report_error("The Sheep backend is unavailable.".into(), cx);
            return;
        };
        let Some(Dialog::Export(export)) = &mut self.dialog else {
            return;
        };
        if let Some(selection) = &mut export.selection {
            selection.reset();
            export
                .search
                .update(cx, |search, cx| search.set_value(String::new(), cx));
            self.dialog_error = None;
            cx.notify();
            return;
        }
        let params = json!({"instanceId":export.id,"options":{"saves":true,"gameOptions":true},"preview":true});
        self.busy = true;
        self.dialog_error = None;
        export.loading = true;
        cx.notify();
        cx.spawn(async move |workspace, cx| {
            let result = backend
                .request("instances.export", params)
                .await
                .and_then(|response| {
                    serde_json::from_value::<ArchivePreview>(response)
                        .map_err(|_| "Could not read the export file list.".to_string())
                });
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.busy = false;
                if let Some(Dialog::Export(export)) = &mut workspace.dialog {
                    export.loading = false;
                    match result {
                        Ok(preview) => export.selection = Some(Selection::new(preview)),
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
            self.report_error("The Sheep backend is unavailable.".into(), cx);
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
        let mut options = serde_json::Map::new();
        options.insert("format".into(), json!(export.format));
        if export.format != "instance" {
            if !pack_name.is_empty() {
                options.insert("name".into(), json!(pack_name));
            }
            options.insert("version".into(), json!(export.version.read(cx).value()));
        }
        if export.format == "modrinth" {
            options.insert("summary".into(), json!(summary));
        }
        if export.format == "curseforge" {
            options.insert("author".into(), json!(export.author.read(cx).value()));
            options.insert("references".into(), json!(export.references));
        }
        if let Some(selection) = &export.selection
            && selection.changed()
        {
            options.insert(
                "saves".into(),
                json!(
                    selection
                        .selected
                        .iter()
                        .any(|path| path.starts_with("saves/"))
                ),
            );
            options.insert(
                "gameOptions".into(),
                json!(selection.selected.contains("options.txt")),
            );
            options.insert("selected".into(), json!(selection.selected));
        }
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
                    if let Some(path) = path.to_str() {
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
                            .request(
                                "instances.export",
                                json!({
                                    "instanceId": id,
                                    "path": path,
                                    "options": options,
                                }),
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
