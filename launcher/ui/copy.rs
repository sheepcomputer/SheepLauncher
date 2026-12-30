use crate::backend::Backend;
use gpui::{AppContext, Context, Entity, Subscription};
pub(super) use sheep_engine::CopyMode;
use sheep_engine::{CopyPart, CopyRequest};

use super::{Dialog, GroupChoice, Workspace, input::TextInput};
use crate::client::Instance;

pub(super) const CONTENT: [(&str, &str, CopyPart); 8] = [
    ("keepPlaytime", "Keep play time", CopyPart::Playtime),
    ("copySaves", "Copy saves", CopyPart::Saves),
    ("copyGameOptions", "Copy game options", CopyPart::Options),
    (
        "copyResourcePacks",
        "Copy resource packs",
        CopyPart::ResourcePacks,
    ),
    (
        "copyShaderPacks",
        "Copy shader packs",
        CopyPart::ShaderPacks,
    ),
    ("copyServers", "Copy servers", CopyPart::Servers),
    ("copyMods", "Copy mods", CopyPart::Mods),
    ("copyScreenshots", "Copy screenshots", CopyPart::Screenshots),
];
const SAVES: usize = 1;

pub(super) struct CopyDialog {
    pub(super) source: Instance,
    pub(super) name: Entity<TextInput>,
    pub(super) group: GroupChoice,
    pub(super) new_group: Entity<TextInput>,
    pub(super) choosing_group: bool,
    pub(super) icon: Option<String>,
    pub(super) choosing_icon: bool,
    pub(super) content: [bool; CONTENT.len()],
    pub(super) mode: CopyMode,
    pub(super) protect_saves: bool,
    pub(super) recursive: bool,
    _inputs: [Subscription; 2],
}

impl CopyDialog {
    pub(super) fn all_contents(&self) -> bool {
        self.content.iter().all(|&selected| selected)
    }

    pub(super) fn including_saves(&self) -> bool {
        self.content[SAVES]
    }

    pub(super) fn protected_saves(&self) -> bool {
        self.mode.uses_links() && self.including_saves() && self.protect_saves
    }

    pub(super) fn requires_recursion(&self) -> bool {
        self.mode == CopyMode::HardLinks
            || self.content[SAVES..].contains(&false)
            || self.protected_saves()
    }

    pub(super) fn ready(&self, cx: &Context<Workspace>) -> bool {
        !self.name.read(cx).value().trim().is_empty()
            && (self.group != GroupChoice::New
                || !self.new_group.read(cx).value().trim().is_empty())
    }

    fn parameters(&self, cx: &Context<Workspace>) -> CopyRequest {
        let group = match &self.group {
            GroupChoice::Ungrouped => "",
            GroupChoice::Existing(name) => name,
            GroupChoice::New => self.new_group.read(cx).value().trim(),
        };
        CopyRequest {
            name: self.name.read(cx).value().trim().to_owned(),
            group: Some(group.to_owned()),
            icon: self.icon.clone(),
            mode: self.mode,
            recursive: self.mode.uses_links() && (self.recursive || self.requires_recursion()),
            private_saves: self.protected_saves(),
            excluded: CONTENT
                .into_iter()
                .zip(self.content)
                .filter_map(|((_, _, part), selected)| (!selected).then_some(part))
                .collect(),
        }
    }
}

impl Workspace {
    pub(super) fn open_instance_copy(&mut self, source: Instance, cx: &mut Context<Self>) {
        if self.busy || source.locked || self.session_for(&source.id).is_some() {
            return;
        }

        let name = cx.new(|cx| {
            TextInput::new(format!("{} - Copy", source.name), "Instance name", cx)
                .accessible_label("Instance name")
                .accessible_id("copy-instance-name")
        });
        let new_group = cx.new(|cx| {
            TextInput::new("", "Group name", cx)
                .accessible_label("Group name")
                .accessible_id("copy-group-name")
        });
        let inputs = [&name, &new_group].map(|input| {
            cx.observe(input, |workspace, _, cx| {
                workspace.dialog_error = None;
                cx.notify();
            })
        });
        let group = source
            .group
            .clone()
            .map_or(GroupChoice::Ungrouped, GroupChoice::Existing);
        self.show_dialog(
            Dialog::Copy(Box::new(CopyDialog {
                source,
                name,
                group,
                new_group,
                choosing_group: false,
                icon: None,
                choosing_icon: false,
                content: [true; CONTENT.len()],
                mode: CopyMode::default(),
                protect_saves: true,
                recursive: false,
                _inputs: inputs,
            })),
            cx,
        );
    }

    pub(super) fn submit_copy(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Copy(copy)) = &self.dialog else {
            return;
        };
        if !copy.ready(cx) || self.sheep.creating.is_some() {
            return;
        }
        if self.session_for(&copy.source.id).is_some() {
            self.report_error("Stop the instance before copying it.".into(), cx);
            return;
        }
        self.edit_library(
            Some(copy.source.clone()),
            Backend::instances_copy,
            copy.parameters(cx),
            |workspace, id, cx| {
                workspace.close_dialog(cx);
                workspace.sheep.select_instance = Some(id);
            },
            cx,
        );
    }
}
