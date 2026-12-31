use crate::workspace::account_window::skins::SkinAction;
mod actions;

use super::{
    AccountsWindow,
    chrome::{Symbol, tool},
    preview,
    skins::{self, Model, Skin},
    stage,
    view::{account_button, control},
};
use crate::{
    backend::{Account, Backend},
    icons::glyph,
    workspace::{
        TextInput,
        preferences::{shell, translate},
        scrollbar::with_scrollbar,
        theme::color,
    },
};
use actions::{Action, Prompt};
use gpui::{
    App, Context, CursorStyle, DispatchPhase, Div, FontWeight, IntoElement, MouseButton,
    MouseMoveEvent, ObjectFit, Pixels, Point, RenderImage, Role, ScrollHandle, Task, Window,
    canvas, div, img, point, prelude::*, px, relative,
};
use preview::Orbit;
use std::{
    collections::HashMap,
    f32::consts::PI,
    path::PathBuf,
    sync::{Arc, Weak},
    time::Duration,
};

enum SkinPickerFolder {
    Downloads,
    Skins,
}

const THUMBNAIL_YAW: f32 = 0.28;
const DRAG_SENSITIVITY: f32 = 0.018;

struct Tile {
    skin: Skin,
    thumbnail: Option<Arc<RenderImage>>,
}

impl Tile {
    fn new(skin: Skin) -> Self {
        let thumbnail = preview::render(
            skin.png(skin.model),
            skin.model == Model::Slim,
            None,
            THUMBNAIL_YAW,
        );
        Self { skin, thumbnail }
    }
}

struct PreviewRequest {
    skin: Skin,
    model: Model,
    cape: Option<Arc<[u8]>>,
    orbit: Orbit,
}

struct SettledPreview {
    request: Arc<PreviewRequest>,
    frame: Option<Arc<RenderImage>>,
    _task: Task<()>,
}

enum CapeTexture {
    Ready(Arc<[u8]>),
    Unavailable,
}

#[derive(Default)]
struct Capes {
    backend: Option<Arc<Backend>>,
    textures: HashMap<String, CapeTexture>,
    next_request: u64,
    in_flight: Option<u64>,
    revision: u64,
    selection: Option<Option<String>>,
    thumbnail_skin: Option<(Skin, Model)>,
    thumbnails: HashMap<Option<String>, Arc<RenderImage>>,
}

impl Capes {
    fn clear(&mut self, cx: &mut App) {
        self.revision += 1;
        self.textures.clear();
        self.selection = None;
        self.clear_thumbnails(cx);
    }

    fn clear_thumbnails(&mut self, cx: &mut App) {
        self.thumbnail_skin = None;
        for image in self.thumbnails.drain().map(|(_, image)| image) {
            cx.drop_image(image, None);
        }
    }

    fn selected_id<'a>(&'a self, profile: &'a Account) -> Option<&'a str> {
        if let Some(selection) = &self.selection {
            return selection.as_deref();
        }
        profile
            .capes
            .iter()
            .find(|cape| cape.active)
            .map(|cape| cape.id.as_str())
    }

    fn png(&self, id: &str) -> Option<&Arc<[u8]>> {
        match self.textures.get(id)? {
            CapeTexture::Ready(png) => Some(png),
            CapeTexture::Unavailable => None,
        }
    }

    fn thumbnail(
        &mut self,
        id: Option<&str>,
        skin: &Skin,
        model: Model,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        if !matches!(&self.thumbnail_skin, Some((previous, previous_model)) if previous == skin && *previous_model == model)
        {
            self.clear_thumbnails(cx);
            self.thumbnail_skin = Some((skin.clone(), model));
        }
        let key = id.map(str::to_owned);
        if let Some(image) = self.thumbnails.get(&key) {
            return Some(image.clone());
        }
        let png = match id {
            Some(id) => Some(self.png(id)?.as_ref()),
            None => None,
        };
        let image = preview::render(skin.png(model), model == Model::Slim, png, PI)?;
        self.thumbnails.insert(key, image.clone());
        Some(image)
    }
}

pub(super) struct Wardrobe {
    imported: Vec<(usize, Tile)>,
    next_import_id: usize,
    loading_imports: bool,
    directory: Option<PathBuf>,
    imports_backend: Option<Weak<Backend>>,
    picker_directory: Option<PathBuf>,
    profile_id: Option<String>,
    profile_texture: Option<Vec<u8>>,
    profile_model: Model,
    profile_tile: Option<Tile>,
    selection: Option<Skin>,
    model_override: Option<Model>,
    capes: bool,
    cape_gallery: Capes,
    search: gpui::Entity<TextInput>,
    scroll: ScrollHandle,
    orbit: Orbit,
    drag: Option<(Point<Pixels>, Orbit)>,
    settled: Option<SettledPreview>,
    frame: Option<Arc<RenderImage>>,
    notice: Option<String>,
    dismissed_cape_notice: bool,
    prompt: Option<Prompt>,
    working: bool,
    revision: u64,
}

impl Wardrobe {
    pub(super) fn new(cx: &mut Context<AccountsWindow>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new("", translate("Search skins"), cx)
                .inline()
                .accessible_id("skin-search")
                .accessible_label("Search skins")
        });
        cx.observe(&search, |this, _, cx| {
            this.wardrobe.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        })
        .detach();
        Self {
            search,
            imported: Vec::new(),
            next_import_id: 0,
            loading_imports: false,
            directory: None,
            imports_backend: None,
            picker_directory: None,
            profile_id: None,
            profile_texture: None,
            profile_model: Model::Classic,
            profile_tile: None,
            selection: None,
            model_override: None,
            capes: false,
            cape_gallery: Capes::default(),
            scroll: ScrollHandle::new(),
            orbit: Orbit::FRONT,
            drag: None,
            settled: None,
            frame: None,
            notice: None,
            dismissed_cape_notice: false,
            prompt: None,
            working: false,
            revision: 0,
        }
    }

    pub(super) fn set_directory(
        &mut self,
        directory: Option<PathBuf>,
        cx: &mut Context<AccountsWindow>,
    ) {
        if self.directory == directory {
            return;
        }
        self.directory = directory;
        self.clear_imports(cx);
        cx.notify();
    }

    fn clear_imports(&mut self, cx: &mut App) {
        self.imports_backend = None;
        self.loading_imports = false;
        self.prompt = None;
        self.revision += 1;
        if self.working {
            self.notice = None;
            self.working = false;
        }
        if self.saved() {
            self.selection = None;
            self.model_override = None;
        }
        self.picker_directory = None;
        for image in self
            .imported
            .drain(..)
            .filter_map(|(_, tile)| tile.thumbnail)
        {
            cx.drop_image(image, None);
        }
    }

    fn set_profile(&mut self, profile: &Account, cx: &mut App) {
        let texture = profile.skin.as_deref();
        let model = Model::from_variant(profile.skin_variant.as_deref());
        let changed_account = self.profile_id.as_deref() != Some(profile.id.as_str());
        let renamed = self
            .profile_tile
            .as_ref()
            .is_some_and(|tile| tile.skin.name.as_ref() != profile.name.as_str());
        if !changed_account
            && !renamed
            && self.profile_texture.as_deref() == texture
            && self.profile_model == model
        {
            return;
        }
        if changed_account {
            self.search
                .update(cx, |input, cx| input.set_value(String::new(), cx));
            self.profile_id = Some(profile.id.clone());
            self.prompt = None;
            self.selection = None;
            self.model_override = None;
            self.cape_gallery.clear(cx);
            self.notice = None;
            self.set_tab(false);
        }
        self.profile_texture = profile.skin.clone();
        self.profile_model = model;
        if let Some(old) = self.profile_tile.take().and_then(|tile| tile.thumbnail) {
            cx.drop_image(old, None);
        }
        self.profile_tile = profile
            .skin
            .clone()
            .and_then(|png| Skin::from_png(profile.name.clone(), model, png))
            .map(Tile::new);
    }

    fn selected_skin(&self) -> &Skin {
        self.selection.as_ref().unwrap_or_else(|| {
            self.profile_tile
                .as_ref()
                .map_or(&skins::FALLBACK, |tile| &tile.skin)
        })
    }

    fn choose_skin(&mut self, skin: Skin) {
        self.selection = Some(skin);
        self.model_override = None;
        self.notice = None;
    }

    fn choose_cape(&mut self, cape: Option<String>, active: Option<&str>) {
        self.cape_gallery.selection = (cape.as_deref() != active).then_some(cape);
        self.reset_view();
    }

    fn update_import(&mut self, previous: Option<&str>, skin: Option<Skin>, cx: &mut App) {
        let filename = previous.or_else(|| skin.as_ref()?.filename.as_deref());
        if let Some(index) = self
            .imported
            .iter()
            .position(|(_, tile)| filename == tile.skin.filename.as_deref())
        {
            if let Some(image) = self.imported[index].1.thumbnail.take() {
                cx.drop_image(image, None);
            }
            if let Some(skin) = skin {
                self.imported[index].1 = Tile::new(skin);
            } else {
                self.imported.remove(index);
            }
        } else if let Some(skin) = skin {
            self.imported
                .insert(0, (self.next_import_id, Tile::new(skin)));
            self.next_import_id += 1;
        }
    }

    fn set_tab(&mut self, capes: bool) {
        if capes && !self.capes {
            self.cape_gallery
                .textures
                .retain(|_, texture| !matches!(texture, CapeTexture::Unavailable));
        }
        self.capes = capes;
        self.dismissed_cape_notice = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.reset_view();
    }

    fn default_orbit(&self) -> Orbit {
        if self.capes {
            Orbit::BACK
        } else {
            Orbit::FRONT
        }
    }

    fn reset_view(&mut self) {
        self.orbit = self.default_orbit();
        self.drag = None;
    }

    pub(super) fn release(&mut self, cx: &mut App) {
        self.settled = None;
        self.cape_gallery.clear(cx);
        for frame in self
            .frame
            .take()
            .into_iter()
            .chain(self.profile_tile.take().and_then(|tile| tile.thumbnail))
            .chain(
                self.imported
                    .drain(..)
                    .filter_map(|(_, tile)| tile.thumbnail),
            )
        {
            cx.drop_image(frame, None);
        }
    }
}

impl AccountsWindow {
    fn load_capes(&mut self, profile: &Account, cx: &mut Context<Self>) {
        let backend = self.session.backend.clone();
        let gallery = &mut self.wardrobe.cape_gallery;
        let same_backend = match (&gallery.backend, &backend) {
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            (None, None) => true,
            _ => false,
        };
        if !same_backend {
            gallery.clear(cx);
            gallery.backend = backend.clone();
            gallery.in_flight = None;
        }
        let owns = |id: &str| profile.capes.iter().any(|cape| cape.id == id);
        gallery.textures.retain(|id, _| owns(id));
        gallery.thumbnails.retain(|id, image| {
            if id.as_deref().is_some_and(|id| !owns(id)) {
                cx.drop_image(image.clone(), None);
                false
            } else {
                true
            }
        });
        if gallery
            .selection
            .as_ref()
            .and_then(|selection| selection.as_deref())
            .is_some_and(|id| !owns(id))
        {
            gallery.selection = None;
        }
        let Some(backend) = backend else {
            return;
        };
        if !self.wardrobe.capes || gallery.in_flight.is_some() {
            return;
        }
        let Some(cape) = profile
            .capes
            .iter()
            .filter(|cape| !gallery.textures.contains_key(&cape.id))
            .min_by_key(|cape| !cape.active)
        else {
            return;
        };
        let account_id = profile.id.clone();
        let cape_id = cape.id.clone();
        gallery.next_request += 1;
        let request = gallery.next_request;
        let revision = gallery.revision;
        gallery.in_flight = Some(request);
        cx.spawn(async move |view, cx| {
            let png = backend
                .cape(&account_id, &cape_id)
                .await
                .ok()
                .filter(|png| preview::valid_cape(png));
            let _ = view.update(cx, |this, cx| {
                let gallery = &mut this.wardrobe.cape_gallery;
                if gallery.in_flight != Some(request) {
                    return;
                }
                gallery.in_flight = None;
                if gallery.revision == revision {
                    let texture = png.map_or(CapeTexture::Unavailable, |png| {
                        CapeTexture::Ready(png.into())
                    });
                    gallery.textures.insert(cape_id, texture);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_skins(&mut self, cx: &mut Context<Self>) {
        let Some(backend) = self.session.backend.clone() else {
            if self.wardrobe.imports_backend.is_some() {
                self.wardrobe.clear_imports(cx);
            }
            return;
        };
        let connection = Arc::downgrade(&backend);
        if self
            .wardrobe
            .imports_backend
            .as_ref()
            .is_some_and(|old| Weak::ptr_eq(old, &connection))
        {
            return;
        }
        if self.wardrobe.imports_backend.is_some() {
            self.wardrobe.clear_imports(cx);
        }
        self.wardrobe.imports_backend = Some(connection);
        self.wardrobe.loading_imports = true;
        let revision = self.wardrobe.revision;
        let directory = self.wardrobe.directory.clone();
        cx.spawn(async move |view, cx| {
            let result = skins::local_skins(&backend).await;
            let _ = view.update(cx, |this, cx| {
                if this.wardrobe.revision != revision
                    || this.wardrobe.directory != directory
                    || !this
                        .session
                        .backend
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &backend))
                {
                    return;
                }
                this.wardrobe.loading_imports = false;
                match result {
                    Ok((folder, imported)) => {
                        this.wardrobe.picker_directory = Some(folder);
                        for skin in imported.into_iter().rev() {
                            this.wardrobe.update_import(None, Some(skin), cx);
                        }
                    }
                    Err(error) => this.wardrobe.notice = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn appearance(
        &mut self,
        profile: &Account,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.wardrobe.set_profile(profile, cx);
        self.load_capes(profile, cx);
        self.load_skins(cx);
        if let Some(prompt) = &self.wardrobe.prompt {
            if self.focus.is_focused(window) {
                window.focus(&prompt.focus(cx), cx);
            }
            return self.skin_prompt(profile, prompt, cx);
        }
        let compact = window.viewport_size().width < px(905.);
        let skin = self.wardrobe.selected_skin().clone();
        let model = self.wardrobe.model_override.unwrap_or(skin.model);
        let selected_cape = self
            .wardrobe
            .cape_gallery
            .selected_id(profile)
            .map(str::to_owned);
        let cape_png = selected_cape
            .as_deref()
            .and_then(|id| self.wardrobe.cape_gallery.png(id))
            .cloned();
        let preview = self.doll(&skin, model, cape_png.as_ref(), window, cx);
        let library = self.library(&skin, model, selected_cape.as_deref(), profile, compact, cx);
        let can_reset = self.wardrobe.orbit != self.wardrobe.default_orbit();
        let panel = div()
            .w(relative(0.46))
            .flex_none()
            .min_h_0()
            .rounded(px(13.))
            .border_1()
            .border_color(color("window.border"))
            .bg(color("controls.card"))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(preview)
            .child(
                div()
                    .h(px(55.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(color("window.mutedText"))
                            .text_size(px(12.))
                            .child(translate("Drag to rotate")),
                    )
                    .child(control(
                        account_button("reset-view", "Reset View", can_reset, false)
                            .h(px(25.))
                            .px(px(8.))
                            .text_size(px(11.)),
                        "reset-view",
                        can_reset,
                        cx,
                        |this, _, cx| {
                            this.wardrobe.reset_view();
                            cx.notify();
                        },
                    )),
            )
            .child(self.model_controls(model, compact, cx));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(14.))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                if let [path] = paths.paths() {
                    this.import_skin(path.clone(), cx);
                }
            }))
            .child(library)
            .child(panel)
    }

    fn model_controls(&self, current: Model, compact: bool, cx: &Context<Self>) -> Div {
        let changed = self.wardrobe.selection.is_some()
            || self.wardrobe.model_override.is_some()
            || self.wardrobe.cape_gallery.selection.is_some();
        let models = [Model::Classic, Model::Slim].into_iter().map(|model| {
            let selected = current == model;
            let id = if model == Model::Slim {
                "skin-slim"
            } else {
                "skin-classic"
            };
            let button = account_button(id, model.label(), true, selected)
                .px_0()
                .w(px(if compact { 63. } else { 78. }))
                .h(px(27.))
                .border_0()
                .rounded(px(6.))
                .role(Role::RadioButton)
                .aria_toggled(if selected {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                });
            control(button, id, true, cx, move |this, _, cx| {
                this.wardrobe.model_override =
                    (model != this.wardrobe.selected_skin().model).then_some(model);
                cx.notify();
            })
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .px(px(if compact { 12. } else { 17. }))
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb(px(15.))
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(14.))
                            .child(translate("Model")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(color("window.border"))
                            .bg(color("controls.button"))
                            .p(px(2.))
                            .children(models),
                    ),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(color("window.border"))
                    .pt(px(16.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(5.))
                    .child(control(
                        account_button("skin-undo", "Undo", changed, false)
                            .h(px(29.))
                            .px(px(7.))
                            .text_size(px(12.)),
                        "skin-undo",
                        changed,
                        cx,
                        |this, _, cx| {
                            this.wardrobe.clear_selection();
                            cx.notify();
                        },
                    ))
                    .when(
                        !self.wardrobe.capes && self.wardrobe.profile_id.is_some(),
                        |row| {
                            row.child(self.skin_action(Action::Reset, cx))
                                .child(self.skin_action(Action::Apply, cx))
                        },
                    )
                    .when(
                        self.wardrobe.capes || self.wardrobe.profile_id.is_none(),
                        |row| {
                            row.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(color("window.mutedText"))
                                    .child(translate("Local preview")),
                            )
                        },
                    ),
            )
    }

    fn library_toolbar(&self, compact: bool, cx: &Context<Self>) -> Div {
        let picker = self.wardrobe.picker_directory.is_some();
        let available = picker && !self.wardrobe.working && !self.session.busy;
        div()
            .flex()
            .items_center()
            .flex_none()
            .h(px(42.))
            .gap(px(if compact { 12. } else { 22. }))
            .children(
                [("Skins", false), ("Capes", true)]
                    .into_iter()
                    .map(|(label, capes)| {
                        let active = self.wardrobe.capes == capes;
                        let button = div()
                            .id(label)
                            .role(Role::RadioButton)
                            .aria_label(translate(label))
                            .aria_toggled(if active {
                                gpui::Toggled::True
                            } else {
                                gpui::Toggled::False
                            })
                            .focusable()
                            .tab_stop(true)
                            .cursor_pointer()
                            .flex_none()
                            .h_full()
                            .flex()
                            .items_center()
                            .px(px(3.))
                            .border_b_2()
                            .border_color(gpui::transparent_black())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(if compact { 14. } else { 16. }))
                            .text_color(color("window.mutedText"))
                            .hover(|s| s.text_color(color("controls.text")))
                            .focus_visible(|s| s.border_color(color("window.accent")))
                            .when(active, |d| {
                                d.border_color(color("window.accent"))
                                    .text_color(color("controls.text"))
                            })
                            .child(translate(label));
                        control(
                            button,
                            if capes { "cape-tab" } else { "skin-tab" },
                            true,
                            cx,
                            move |this, _, cx| {
                                this.wardrobe.set_tab(capes);
                                cx.notify();
                            },
                        )
                    }),
            )
            .child(div().flex_1())
            .when(!self.wardrobe.capes, |row| {
                row.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(control(
                            tool(
                                "open-skins",
                                "Open Skins Folder",
                                Symbol::Folder,
                                false,
                                picker,
                            ),
                            "open-skins",
                            picker,
                            cx,
                            |this, _, cx| {
                                if let Some(directory) = &this.wardrobe.picker_directory {
                                    cx.open_with_system(directory);
                                }
                            },
                        ))
                        .child(control(
                            tool(
                                "import-skin",
                                "Import Skin",
                                Symbol::Import,
                                !compact,
                                available,
                            ),
                            "import-skin",
                            available,
                            cx,
                            |this, window, cx| {
                                this.browse_skin(window, SkinPickerFolder::Skins, cx)
                            },
                        )),
                )
            })
    }

    pub(super) fn account_notification(&mut self, cx: &Context<Self>) -> Option<Div> {
        use crate::workspace::notification::Notification;

        if let Some(error) = self.session.error.clone() {
            return Some(self.dismissals.single(
                "accounts-notification",
                "Accounts notification",
                Notification::new("accounts-error", error.clone()),
                &self.session.owner,
                cx,
                move |window: &mut Self, cx| {
                    if window.session.error.as_ref() == Some(&error) {
                        window.session.error = None;
                        cx.notify();
                    }
                },
            ));
        }
        let profile = self.selected_profile().filter(|profile| !profile.offline)?;
        let gallery = &self.wardrobe.cape_gallery;
        let cape_error = self.wardrobe.prompt.is_none()
            && self.wardrobe.capes
            && !profile.capes.is_empty()
            && gallery.in_flight.is_none()
            && (gallery.backend.is_none()
                || gallery
                    .textures
                    .values()
                    .any(|texture| matches!(texture, CapeTexture::Unavailable)));
        if !cape_error {
            self.wardrobe.dismissed_cape_notice = false;
        }
        let message = if cape_error && !self.wardrobe.dismissed_cape_notice {
            Notification::status(
                "cape-notice",
                translate("Some cape previews are unavailable."),
            )
        } else {
            Notification::status("skin-notice", self.wardrobe.notice.clone()?)
        };
        let cape = message.id == "cape-notice";
        let text = message.text.clone();
        Some(self.dismissals.single(
            "wardrobe-notification",
            "Accounts notification",
            message,
            &self.session.owner,
            cx,
            move |window: &mut Self, cx| {
                if cape {
                    window.wardrobe.dismissed_cape_notice = true;
                } else if window.wardrobe.notice.as_deref() == Some(text.as_ref()) {
                    window.wardrobe.notice = None;
                }
                cx.notify();
            },
        ))
    }

    fn library(
        &mut self,
        skin: &Skin,
        model: Model,
        selected_cape: Option<&str>,
        profile: &Account,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut tiles = Vec::new();
        let capes = &profile.capes;

        if self.wardrobe.capes {
            let gallery = &mut self.wardrobe.cape_gallery;
            let active = capes
                .iter()
                .find(|cape| cape.active)
                .map(|cape| cape.id.clone());
            let no_cape = gallery.thumbnail(None, skin, model, cx);
            tiles.push(
                cape_tile(
                    0,
                    &translate("No Cape"),
                    no_cape,
                    selected_cape.is_none(),
                    !capes.is_empty(),
                )
                .when(!capes.is_empty(), |tile| {
                    let active = active.clone();
                    tile.on_click(cx.listener(move |this, _, _, cx| {
                        this.wardrobe.choose_cape(None, active.as_deref());
                        cx.notify();
                    }))
                }),
            );
            for (index, cape) in capes.iter().enumerate() {
                let image = gallery.thumbnail(Some(&cape.id), skin, model, cx);
                let enabled = image.is_some();
                tiles.push(
                    cape_tile(
                        index + 1,
                        &cape.name,
                        image,
                        selected_cape == Some(cape.id.as_str()),
                        enabled,
                    )
                    .when(enabled, |tile| {
                        let id = cape.id.clone();
                        let active = active.clone();
                        tile.on_click(cx.listener(move |this, _, _, cx| {
                            this.wardrobe
                                .choose_cape(Some(id.clone()), active.as_deref());
                            cx.notify();
                        }))
                    }),
                );
            }
        } else {
            let entries = self
                .wardrobe
                .profile_tile
                .iter()
                .map(|tile| ("skin-profile".to_owned(), tile))
                .chain(
                    self.wardrobe
                        .imported
                        .iter()
                        .map(|(id, tile)| (format!("skin-saved/{id}"), tile)),
                );
            let query = self.wardrobe.search.read(cx).value().trim().to_lowercase();
            if query.is_empty() {
                tiles.push(self.add_skin_tile(cx));
            }
            for (index, (id, entry)) in entries.enumerate() {
                if !query.is_empty() && !entry.skin.name.to_lowercase().contains(&query) {
                    continue;
                }
                let choice = entry.skin.clone();
                let selected = skin == &choice;
                let enabled = !self.wardrobe.working && !self.session.busy;
                tiles.push(control(
                    tile(
                        index,
                        &entry.skin.name,
                        entry.thumbnail.clone(),
                        selected,
                        enabled,
                    )
                    .role(Role::RadioButton)
                    .aria_toggled(if selected {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    }),
                    id,
                    enabled,
                    cx,
                    move |this, _, cx| {
                        this.wardrobe.choose_skin(choice.clone());
                        cx.notify();
                    },
                ));
            }
        }
        let mut grid = div()
            .id("appearance-grid")
            .accessibility_id("appearance-grid")
            .role(Role::Group)
            .aria_label(translate(if self.wardrobe.capes {
                "Capes"
            } else {
                "Skins"
            }))
            .when(
                if self.wardrobe.capes {
                    self.wardrobe.cape_gallery.in_flight.is_some()
                } else {
                    self.wardrobe.loading_imports
                },
                |grid| grid.a11y_synthetic_children(|tree| tree.parent_node().set_busy()),
            )
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.wardrobe.scroll)
            .flex()
            .flex_col()
            .when(tiles.len() > 9, |grid| grid.pr(px(12.)));
        let no_matches = tiles.is_empty() && !self.wardrobe.loading_imports;
        let mut tiles = tiles.into_iter();
        while tiles.len() > 0 {
            grid = grid.child(
                div()
                    .grid()
                    .grid_cols(3)
                    .grid_rows(1)
                    .gap(px(9.))
                    .flex_none()
                    .min_h(px(119.))
                    .max_h(px(201.))
                    .h(relative(1. / 3.))
                    .pb(px(9.))
                    .children(tiles.by_ref().take(3)),
            );
        }
        if no_matches {
            grid = grid.child(
                div()
                    .text_color(color("window.mutedText"))
                    .child(translate("No matching skins")),
            );
        }
        if self.wardrobe.capes && capes.is_empty() {
            grid = grid.child(
                div()
                    .text_color(color("window.mutedText"))
                    .child(translate("This account has no capes.")),
            );
        }
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(9.))
            .pt(px(3.))
            .child(self.library_toolbar(compact, cx))
            .when(!self.wardrobe.capes, |ui| {
                ui.child(shell::search_field(self.wardrobe.search.clone()).flex_none())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .flex_wrap()
                            .child(self.skin_action(Action::Url, cx))
                            .child(self.skin_action(Action::Player, cx))
                            .child(div().flex_1())
                            .child(self.skin_action(Action::Rename, cx))
                            .child(self.skin_action(Action::Delete, cx)),
                    )
            })
            .child(with_scrollbar(
                "appearance-scroll",
                &self.wardrobe.scroll,
                grid,
            ))
    }

    fn add_skin_tile(&self, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let enabled = self.wardrobe.picker_directory.is_some()
            && !self.wardrobe.working
            && !self.session.busy;
        let label = translate("Add New Skin");
        let button = tile_frame("add-new-skin", label.clone(), enabled)
            .role(Role::Button)
            .when(enabled, |tile| {
                tile.hover(|d| d.bg(color("controls.navHover")))
            })
            .border_dashed()
            .border_color(color("window.mutedText").opacity(0.5))
            .justify_center()
            .text_color(color("window.mutedText"))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(!enabled, |tile| {
                tile.opacity(crate::workspace::theme::DISABLED_OPACITY)
            })
            .child(glyph("new-tab", color("window.mutedText").into()).size(px(24.)))
            .child(label);
        control(button, "add-new-skin", enabled, cx, |this, window, cx| {
            this.browse_skin(window, SkinPickerFolder::Downloads, cx)
        })
    }

    fn browse_skin(&mut self, window: &Window, start: SkinPickerFolder, cx: &mut Context<Self>) {
        let revision = self.wardrobe.revision;
        let Some(folder) = &self.wardrobe.picker_directory else {
            return;
        };
        let picker = match start {
            SkinPickerFolder::Downloads => crate::platform::pick_download_file(cx, window),
            SkinPickerFolder::Skins => crate::platform::pick_files_in(cx, window, folder, false),
        };
        let prompt = match picker {
            Ok(prompt) => prompt,
            Err(error) => {
                self.wardrobe.notice = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        cx.spawn(async move |view, cx| {
            if let Ok(paths) = prompt.recv().await
                && let [path] = paths.as_slice()
            {
                let _ = view.update(cx, |this, cx| {
                    if revision == this.wardrobe.revision {
                        this.import_skin(path.clone(), cx);
                    }
                });
            }
        })
        .detach();
    }

    fn import_skin(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.wardrobe.picker_directory.is_none() || self.wardrobe.capes {
            return;
        }
        self.edit_skin_with_prompt(SkinAction::Import(path), None, cx);
    }

    fn doll(
        &mut self,
        skin: &Skin,
        model: Model,
        cape: Option<&Arc<[u8]>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let frame = self.preview_frame(skin, model, cape, cx);
        if let Some(old) = self.wardrobe.frame.take()
            && frame.as_ref().is_none_or(|new| !Arc::ptr_eq(new, &old))
        {
            cx.drop_image(old, Some(window));
        }
        self.wardrobe.frame = frame.clone();
        div()
            .id("skin-preview")
            .accessibility_id("skin-preview")
            .flex_1()
            .min_w_0()
            .relative()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .when(frame.is_some(), |d| d.child(stage::background()))
            .when_some(frame, |d, image| {
                d.cursor(if self.wardrobe.drag.is_some() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .focusable()
                .tab_stop(true)
                .role(Role::Image)
                .aria_label(translate("Skin Preview"))
                .aria_description(translate(
                    "Drag or use the arrow keys to rotate. Press Home to reset the view.",
                ))
                .child(img(image).size_full().object_fit(ObjectFit::Contain))
                .child(self.capture_preview_drag(cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                        if e.click_count == 2 {
                            this.wardrobe.reset_view();
                        } else {
                            this.wardrobe.drag = Some((e.position, this.wardrobe.orbit));
                        }
                        cx.notify();
                    }),
                )
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    const STEP: f32 = PI / 18.;
                    let (yaw, pitch) = match event.keystroke.key.as_str() {
                        "left" => (-STEP, 0.),
                        "right" => (STEP, 0.),
                        "up" => (0., -STEP),
                        "down" => (0., STEP),
                        "home" => {
                            this.wardrobe.reset_view();
                            cx.stop_propagation();
                            cx.notify();
                            return;
                        }
                        _ => return,
                    };
                    this.wardrobe.orbit = this.wardrobe.orbit.turned(yaw, pitch);
                    cx.stop_propagation();
                    cx.notify();
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.wardrobe.drag = None;
                        cx.notify();
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.wardrobe.drag.take().is_some() {
                            cx.notify();
                        }
                    }),
                )
            })
    }

    fn preview_frame(
        &mut self,
        skin: &Skin,
        model: Model,
        cape: Option<&Arc<[u8]>>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let orbit = self.wardrobe.orbit;
        let png = skin.png(model);
        if self.wardrobe.settled.as_ref().is_some_and(|preview| {
            let request = &preview.request;
            request.orbit != orbit
                || request.model != model
                || &request.skin != skin
                || request.cape.as_ref() != cape
        }) {
            self.wardrobe.settled = None;
        }
        if self.wardrobe.drag.is_none() && self.wardrobe.settled.is_none() {
            let request = Arc::new(PreviewRequest {
                skin: skin.clone(),
                model,
                cape: cape.cloned(),
                orbit,
            });
            let started = request.clone();
            let task = cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let render = started.clone();
                let frame = cx
                    .background_executor()
                    .spawn(async move {
                        preview::inspector(
                            render.skin.png(render.model),
                            render.model == Model::Slim,
                            render.cape.as_deref(),
                            render.orbit,
                            false,
                        )
                    })
                    .await;
                let _ = view.update(cx, |this, cx| {
                    if let Some(preview) = &mut this.wardrobe.settled
                        && Arc::ptr_eq(&preview.request, &started)
                    {
                        preview.frame = frame;
                        cx.notify();
                    }
                });
            });
            self.wardrobe.settled = Some(SettledPreview {
                request,
                frame: None,
                _task: task,
            });
        }
        self.wardrobe
            .settled
            .as_ref()
            .and_then(|preview| preview.frame.clone())
            .or_else(|| {
                preview::inspector(
                    png,
                    model == Model::Slim,
                    cape.map(AsRef::as_ref),
                    orbit,
                    true,
                )
            })
    }

    fn capture_preview_drag(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let _ = view.update(cx, |this, cx| {
                        let Some((start, angle)) = this.wardrobe.drag else {
                            return;
                        };
                        if event.pressed_button == Some(MouseButton::Left) {
                            let distance = event.position - start;
                            this.wardrobe.orbit = angle.turned(
                                f32::from(distance.x) * DRAG_SENSITIVITY,
                                f32::from(distance.y) * DRAG_SENSITIVITY,
                            );
                        } else {
                            this.wardrobe.drag = None;
                        }
                        cx.notify();
                    });
                });
            },
        )
        .absolute()
        .size_full()
    }
}

fn tile_frame(
    id: impl Into<gpui::ElementId>,
    label: gpui::SharedString,
    interactive: bool,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .role(if interactive {
            Role::Button
        } else {
            Role::Image
        })
        .aria_label(label)
        .relative()
        .min_w_0()
        .min_h_0()
        .py(px(10.))
        .px(px(5.))
        .rounded(px(12.))
        .border_1()
        .border_color(color("controls.thumbnailBorder"))
        .bg(color("controls.thumbnail"))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(5.))
        .overflow_hidden()
        .when(interactive, |d| {
            d.cursor_pointer()
                .focusable()
                .tab_stop(true)
                .focus_visible(|d| d.border_color(color("window.accent")))
        })
}

fn tile(
    index: usize,
    label: &str,
    image: Option<Arc<RenderImage>>,
    selected: bool,
    interactive: bool,
) -> gpui::Stateful<Div> {
    tile_frame(
        ("appearance-item", index),
        label.to_owned().into(),
        interactive,
    )
    .aria_selected(selected)
    .when(interactive && !selected, |d| {
        d.hover(|d| d.bg(color("controls.navHover")))
    })
    .when(selected, |d| {
        d.bg(color("controls.selectedItem"))
            .border(px(1.5))
            .border_color(color("window.accent"))
    })
    .child(
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .relative()
            .when_some(image, |d, image| {
                d.child(stage::thumbnail_shadow())
                    .child(img(image).size_full().object_fit(ObjectFit::Contain))
            }),
    )
    .child(
        div()
            .truncate()
            .max_w_full()
            .flex_none()
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(13.))
            .child(label.to_owned()),
    )
}

fn cape_tile(
    index: usize,
    label: &str,
    image: Option<Arc<RenderImage>>,
    selected: bool,
    interactive: bool,
) -> gpui::Stateful<Div> {
    tile(index, label, image, selected, interactive).when(selected, |d| {
        d.child(
            div()
                .absolute()
                .right(px(5.))
                .top(px(5.))
                .rounded_full()
                .size(px(19.))
                .flex()
                .items_center()
                .justify_center()
                .bg(color("window.accent"))
                .child(glyph("check", color("controls.primaryText").into()).size(px(18.))),
        )
    })
}
