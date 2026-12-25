use super::{
    Tab, Workspace,
    editor::{button, primary},
    input::TextInput,
    preferences::{shell, translate},
    scrollbar, theme,
};
use crate::macos::{self, PaperPreview};
use base64::{Engine, engine::general_purpose::STANDARD};
use gpui::{
    Context, Div, Entity, FontWeight, ImageSource, ObjectFit, Render, RenderImage, Role,
    ScrollHandle, Stateful, WeakEntity, Window, canvas, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, relative,
};
use gpui_component::{
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
    slider::{Slider, SliderEvent, SliderState},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, LazyLock},
};
use uuid::Uuid;

const HTML: &str = include_str!("../../background/editor.html");
const VENDOR: &str = include_str!("../../background/vendor/paper.js");
const EDITOR: &str = include_str!("../../background/editor.js");

#[derive(Default, Deserialize, Serialize)]
struct Library {
    enabled: bool,
    active: Option<Uuid>,
    records: Vec<Record>,
}

#[derive(Deserialize, Serialize)]
struct Record {
    id: Uuid,
    name: String,
    photo: bool,
    effect: String,
    preset: usize,
    params: Value,
    fade: u8,
}

impl Library {
    fn active(&self) -> Option<&Record> {
        self.records
            .iter()
            .find(|item| Some(item.id) == self.active)
    }

    fn load(path: &Path) -> Self {
        fs::read(path.join("library.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
}

#[derive(Default)]
pub(super) struct Background {
    image: Option<Arc<RenderImage>>,
    fade: f32,
}

fn decode(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
}

impl Background {
    pub(super) fn load(path: &Path) -> Self {
        let library = Library::load(path);
        let Some(active) = library.active().filter(|_| library.enabled) else {
            return Self::default();
        };
        let image = fs::read(path.join("active.png"))
            .ok()
            .and_then(|bytes| decode(&bytes));
        Self {
            image,
            fade: f32::from(active.fade) / 100.,
        }
    }

    pub(super) fn layer(&self, radius: gpui::AbsoluteLength) -> Option<Div> {
        let image = self.image.as_ref()?;
        let tint = theme::preset_color("workspace.library", "sidebar.background").alpha(1.);
        let fade = |from: f32, to: f32| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(relative(0.5))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(tint.opacity(self.fade * from), 0.),
                    linear_color_stop(tint.opacity(self.fade * to), 1.),
                ))
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .child(
                    img(ImageSource::Render(image.clone()))
                        .rounded(radius)
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
                .child(fade(0.8, 0.65).top_0().rounded_t(radius))
                .child(fade(0.65, 1.).bottom_0().rounded_b(radius)),
        )
    }
}

#[derive(Deserialize)]
struct Catalog {
    effects: BTreeMap<String, Effect>,
    options: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Effect {
    presets: Vec<Preset>,
    max_colors: usize,
}

#[derive(Deserialize)]
struct Preset {
    name: String,
    params: Value,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../background/catalog.json"))
        .expect("Paper shader catalog")
});

fn label(key: &str) -> String {
    let mut label = String::new();
    for (index, ch) in key.chars().enumerate() {
        if ch.is_uppercase() && index > 0 {
            label.push(' ');
        }
        label.push(if index == 0 {
            ch.to_ascii_uppercase()
        } else {
            ch
        });
    }
    label
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    fs::write(temp.path(), bytes)?;
    temp.persist(path).map_err(io::Error::other)?;
    Ok(())
}

#[derive(Deserialize)]
struct Frame {
    id: u64,
    frame: String,
    error: String,
}

struct NumberField {
    slider: Entity<SliderState>,
    input: Entity<TextInput>,
}

#[derive(Clone, Copy)]
struct NumberRange {
    min: f32,
    max: f32,
    step: f32,
}

impl NumberRange {
    // Paper's recommended ranges are narrower than some of its hard limits.
    // Preserve the full range of every built-in preset and older saved values.
    fn for_parameter(effect: &str, key: &str, value: f64) -> Self {
        let (min, max, step): (f32, f32, f32) = match (effect, key) {
            (_, "frame") => (0., 30_000., 10.),
            (_, "worldWidth" | "worldHeight") => (0., 4096., 1.),
            (_, "scale") => (0.01, 4., 0.01),
            (_, "rotation" | "angle" | "focalAngle") => (0., 360., 1.),
            ("colorPanels", "angle1" | "angle2") => (-1., 1., 0.01),
            ("colorPanels", "length") => (0., 3., 0.01),
            ("colorPanels", "blur") => (0., 0.5, 0.005),
            ("colorPanels", "density") => (0., 7., 0.01),
            ("dithering" | "imageDithering", "size") => (0.1, 120., 0.1),
            ("dotGrid", "size" | "strokeWidth") => (0., 100., 0.5),
            ("dotGrid", "gapX" | "gapY") => (0., 1000., 1.),
            ("flutedGlass", "size") => (0.01, 1., 0.001),
            ("godRays", "midSize") => (0., 10., 0.1),
            ("halftoneCmyk", "contrast") | ("halftoneDots", "radius") => (0., 2., 0.01),
            ("lensDistortion", "count") => (2., 50., 1.),
            ("liquidMetal", "repetition") => (1., 10., 0.1),
            ("metaballs", "count") => (1., 20., 0.1),
            ("metaballs", "size") => (0.01, 1.25, 0.01),
            ("paperTexture", "seed") => (0., 1000., 1.),
            ("perlinNoise", "lacunarity") => (1.5, 10., 0.1),
            ("smokeRing", "noiseScale") => (0., 5., 0.01),
            ("staticMeshGradient", "mixing") => (0., 5., 0.01),
            ("staticRadialGradient", "radius" | "focalDistance") => (0., 3., 0.01),
            ("staticRadialGradient", "distortionFreq") => (0., 40., 0.1),
            ("voronoi", "distortion") => (0., 0.5, 0.005),
            ("voronoi", "gap") => (0., 0.1, 0.001),
            ("water", "size") => (0.01, 7., 0.01),
            ("waves", "shape") => (0., 3., 0.01),
            ("waves", "amplitude" | "spacing") => (0., 10., 0.1),
            ("warp", "distortion" | "swirl" | "shapeScale")
            | ("waves", "frequency")
            | (_, "noiseFrequency" | "innerShape") => (0., 2., 0.01),
            (_, "positions") => (0., 100., 1.),
            (_, "bandCount") => (0., 15., 1.),
            (_, "colorSteps") => (1., 7., 1.),
            (_, "crumpleCount") => (2., 15., 1.),
            (_, "noiseIterations" | "octaveCount") => (1., 8., 1.),
            (_, "swirlIterations") => (1., 20., 1.),
            (_, "spots") | ("dotOrbit", "stepsPerColor") => (1., 4., 1.),
            ("voronoi", "stepsPerColor") => (1., 5., 1.),
            (_, "stepsPerColor") => (1., 10., 1.),
            (
                _,
                "offsetX" | "offsetY" | "shift" | "bias" | "lensBulge" | "swirl"
                | "dispersionShift" | "imageX" | "imageY" | "strokeTaper" | "proportion" | "gainC"
                | "gainM" | "gainY" | "gainK" | "offset" | "shiftRed" | "shiftBlue" | "falloff"
                | "distortionShift" | "spread",
            )
            | ("paperTexture", "distortion") => (-1., 1., 0.01),
            _ => (0., 1., 0.01),
        };
        Self {
            min: min.min(value as f32),
            max: max.max(value as f32),
            step,
        }
    }

    fn to_value(self, number: f32) -> f64 {
        let precision = if self.step < 0.01 {
            1000.
        } else if self.step < 0.1 {
            100.
        } else if self.step < 1. {
            10.
        } else {
            1.
        };
        (f64::from(number) * precision).round() / precision
    }
}

impl NumberField {
    fn new(
        key: &str,
        number: f64,
        range: NumberRange,
        window: &mut Window,
        cx: &mut Context<BackgroundEditor>,
    ) -> Self {
        let slider = cx.new(|_| {
            SliderState::new()
                .min(range.min)
                .max(range.max)
                .step(range.step)
                .default_value(number as f32)
        });
        let input = cx.new(|cx| {
            TextInput::new(number.to_string(), "", cx)
                .inset()
                .accessible_label(label(key))
                .accessible_id(format!("background-param-{key}"))
        });
        let id = key.to_owned();
        let field = input.clone();
        cx.subscribe(&slider, move |editor, _, event: &SliderEvent, cx| {
            let SliderEvent::Change(value) = event else {
                return;
            };
            let next = range.to_value(value.start());
            field.update(cx, |field, cx| field.set_value(next.to_string(), cx));
            editor.update_parameter(&id, json!(next), cx);
        })
        .detach();
        let id = key.to_owned();
        let track = slider.clone();
        cx.observe_in(&input, window, move |editor, field, window, cx| {
            let Ok(number) = field.read(cx).value().trim().parse::<f64>() else {
                return;
            };
            if !(range.min..=range.max).contains(&(number as f32))
                || (range.step >= 1. && number.fract() != 0.)
            {
                return;
            }
            if track.read(cx).value().start() != number as f32 {
                track.update(cx, |track, cx| track.set_value(number as f32, window, cx));
                editor.update_parameter(&id, json!(number), cx);
            }
        })
        .detach();
        Self { slider, input }
    }
}

fn color_picker(
    id: String,
    color: gpui::Rgba,
    window: &mut Window,
    cx: &mut Context<BackgroundEditor>,
) -> Entity<ColorPickerState> {
    let state = cx.new(|cx| ColorPickerState::new(window, cx).default_value(color));
    cx.subscribe(&state, move |editor, _, event: &ColorPickerEvent, cx| {
        if let ColorPickerEvent::Change(Some(color)) = event {
            let rgba = gpui::Rgba::from(*color);
            let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
            let mut hex = format!(
                "#{:02X}{:02X}{:02X}",
                channel(rgba.r),
                channel(rgba.g),
                channel(rgba.b)
            );
            if channel(rgba.a) < 255 {
                hex.push_str(&format!("{:02X}", channel(rgba.a)));
            }
            editor.update_parameter(&id, json!(hex), cx);
        }
    })
    .detach();
    cx.observe(&state, |_, _, cx| cx.notify()).detach();
    state
}

pub(super) struct BackgroundEditor {
    owner: WeakEntity<Workspace>,
    path: PathBuf,
    library: Library,
    scroll: ScrollHandle,
    name: Entity<TextInput>,
    numbers: BTreeMap<String, NumberField>,
    colors: BTreeMap<String, Entity<ColorPickerState>>,
    preview: Option<Rc<PaperPreview>>,
    image: Option<Arc<RenderImage>>,
    revision: u64,
    slider_drag: Option<&'static str>,
    pending: bool,
    closing: bool,
    notice: Option<String>,
    confirming_delete: bool,
}

impl Workspace {
    pub(super) fn open_background_editor(
        &mut self,
        pane: u64,
        cx: &mut Context<Self>,
    ) -> io::Result<()> {
        if let Some((target, _)) = &mut self.background_editor {
            *target = pane;
            cx.notify();
            return Ok(());
        }
        let store = self
            .launcher
            .as_ref()
            .ok_or_else(|| io::Error::other("Launcher settings are unavailable."))?;
        let path = store.data.join("backgrounds");
        fs::create_dir_all(&path)?;
        gpui_component::Theme::update(cx, |kit| {
            kit.colors.background = theme::color("window.background").into();
            kit.colors.foreground = theme::color("window.text").into();
            kit.colors.popover = theme::color("window.surface").into();
            kit.colors.popover_foreground = theme::color("window.text").into();
            kit.colors.muted_foreground = theme::color("window.mutedText").into();
            kit.colors.border = theme::color("controls.divider").into();
            kit.colors.input = theme::color("controls.insetBorder").into();
            kit.colors.primary = theme::color("window.accent").into();
            kit.colors.ring = theme::color("controls.focus").into();
            kit.colors.slider_bar = kit.colors.primary;
            kit.colors.slider_thumb = kit.colors.foreground;
        });
        let owner = cx.weak_entity();
        let editor = cx.new(|cx| BackgroundEditor::new(owner, path, cx));
        let initial = editor.downgrade();
        self.background_editor = Some((pane, editor));
        // Selecting a background publishes it back to the workspace. Wait until
        // the menu action has released its mutable workspace borrow.
        cx.defer(move |cx| {
            let _ = initial.update(cx, |editor, cx| editor.initialize(cx));
        });
        cx.notify();
        Ok(())
    }

    pub(super) fn show_background_from_settings(
        &mut self,
        cx: &mut Context<Self>,
    ) -> io::Result<()> {
        if !matches!(self.tabs.selected(), Tab::Library(_)) {
            self.open_library_tab(cx);
        }
        let Tab::Library(pane) = *self.tabs.selected() else {
            return Ok(());
        };
        self.open_background_editor(pane, cx)?;
        let home = self.home;
        cx.defer(move |cx| {
            let _ = home.update(cx, |_, window, _| window.activate_window());
        });
        Ok(())
    }
}

impl BackgroundEditor {
    fn new(owner: WeakEntity<Workspace>, path: PathBuf, cx: &mut Context<Self>) -> Self {
        let library = Library::load(&path);
        let name = cx.new(|cx| {
            TextInput::new("", "Name", cx)
                .inset()
                .accessible_label("Name")
                .accessible_id("background-name")
        });
        cx.observe(&name, |editor, name, cx| {
            let value = name.read(cx).value().trim();
            if let Some(record) = editor.active_mut()
                && !value.is_empty()
                && value != record.name
            {
                record.name = value.chars().take(80).collect();
                editor.save(cx);
            }
        })
        .detach();
        Self {
            owner,
            path,
            library,
            name,
            numbers: Default::default(),
            colors: Default::default(),
            scroll: Default::default(),
            preview: None,
            image: None,
            revision: 0,
            slider_drag: None,
            pending: false,
            closing: false,
            notice: None,
            confirming_delete: false,
        }
    }

    fn initialize(&mut self, cx: &mut Context<Self>) {
        if self.library.active().is_none() {
            self.library.enabled = false;
            self.add(cx);
        } else {
            self.select(self.library.active, cx);
        }
    }

    fn active_mut(&mut self) -> Option<&mut Record> {
        self.library
            .records
            .iter_mut()
            .find(|record| Some(record.id) == self.library.active)
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let id = Uuid::new_v4();
        self.library.records.push(Record {
            id,
            name: format!("Background {}", self.library.records.len() + 1),
            photo: false,
            effect: "none".into(),
            preset: 0,
            params: json!({}),
            fade: 85,
        });
        self.select(Some(id), cx);
    }

    fn select(&mut self, id: Option<Uuid>, cx: &mut Context<Self>) {
        self.library.active = id;
        self.confirming_delete = false;
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        let title = self
            .library
            .active()
            .map_or(String::new(), |record| record.name.clone());
        self.name.update(cx, |name, cx| name.set_value(title, cx));
        self.clear_fields();
        self.draw(true, cx);
    }

    fn clear_fields(&mut self) {
        self.numbers.clear();
        self.colors.clear();
    }

    fn prepare_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.numbers.is_empty() || !self.colors.is_empty() {
            return;
        }
        let Some(record) = self.library.active() else {
            return;
        };
        let Some(params) = record.params.as_object() else {
            return;
        };
        for (key, value) in params {
            if let Some(number) = value.as_f64() {
                let range = NumberRange::for_parameter(&record.effect, key, number);
                self.numbers.insert(
                    key.clone(),
                    NumberField::new(key, number, range, window, cx),
                );
            } else if let Some(colors) = value.as_array() {
                for (index, color) in colors.iter().enumerate() {
                    if let Some(color) = color.as_str().and_then(theme::parse_color) {
                        let id = format!("{key}/{index}");
                        self.colors
                            .insert(id.clone(), color_picker(id, color, window, cx));
                    }
                }
            } else if let Some(color) = value.as_str().and_then(theme::parse_color) {
                self.colors
                    .insert(key.clone(), color_picker(key.clone(), color, window, cx));
            }
        }
    }

    fn update_parameter(&mut self, id: &str, next: Value, cx: &mut Context<Self>) {
        let Some(record) = self.active_mut() else {
            return;
        };
        let Some(value) = record.params.pointer_mut(&format!("/{id}")) else {
            return;
        };
        if *value != next {
            *value = next;
            self.draw(false, cx);
        }
    }

    fn set_effect(&mut self, effect: String, index: usize, cx: &mut Context<Self>) {
        let Some(record) = self.active_mut() else {
            return;
        };
        record.params = CATALOG
            .effects
            .get(&effect)
            .and_then(|item| item.presets.get(index))
            .map_or_else(|| json!({}), |preset| preset.params.clone());
        record.effect = effect;
        record.preset = index;
        self.clear_fields();
        self.draw(true, cx);
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = serde_json::to_vec(&self.library)
            .map_err(io::Error::other)
            .and_then(|data| write(&self.path.join("library.json"), &data))
        {
            self.notice = Some(error.to_string());
        }
        let background = self.background();
        let enabled = self.library.enabled;
        let _ = self.owner.update(cx, |workspace, cx| {
            let next = if enabled {
                background
            } else {
                Background::default()
            };
            if let Some(previous) = workspace.background.image.take()
                && !next
                    .image
                    .as_ref()
                    .is_some_and(|image| Arc::ptr_eq(image, &previous))
            {
                cx.drop_image(previous, None);
            }
            workspace.background = next;
            cx.notify();
        });
        cx.notify();
    }

    fn background(&self) -> Background {
        Background {
            image: self.image.clone(),
            fade: self
                .library
                .active()
                .map_or(0., |record| f32::from(record.fade) / 100.),
        }
    }

    fn draw(&mut self, source_changed: bool, cx: &mut Context<Self>) {
        self.revision += 1;
        self.notice = None;
        let Some(record) = self.library.active() else {
            return;
        };
        let photo = self.path.join(format!("{}.png", record.id));
        let needs_photo = matches!(
            record.effect.as_str(),
            "flutedGlass"
                | "gemSmoke"
                | "halftoneCmyk"
                | "halftoneDots"
                | "heatmap"
                | "imageDithering"
                | "lensDistortion"
                | "liquidMetal"
                | "paperTexture"
                | "water"
        );
        if record.effect == "none" || (needs_photo && !record.photo) {
            self.preview = None;
            self.pending = false;
            if needs_photo {
                self.notice = Some("Choose an image for this filter.".into());
            }
            let bytes = if record.photo {
                fs::read(photo).unwrap_or_default()
            } else {
                Vec::new()
            };
            self.apply_frame(&bytes, cx);
            return;
        }
        let mut request = json!({
            "id": self.revision,
            "effect": record.effect,
            "params": record.params,
            "imageFilter": needs_photo,
        });
        if source_changed || self.preview.is_none() {
            let source = if record.photo {
                fs::read(photo)
                    .ok()
                    .map(|bytes| format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
            } else {
                None
            };
            request["source"] = json!(source);
        }
        if self.preview.is_none() {
            let html = HTML
                .replace("/*VENDOR*/", VENDOR)
                .replace("/*EDITOR*/", EDITOR);
            let (send, recv) = async_channel::unbounded();
            let preview = match PaperPreview::new(&html, send) {
                Ok(preview) => preview,
                Err(error) => {
                    self.notice = Some(error.to_string());
                    cx.notify();
                    return;
                }
            };
            self.preview = Some(Rc::new(preview));
            cx.spawn(async move |editor, cx| {
                while let Ok(response) = recv.recv().await {
                    if editor
                        .update(cx, |editor, cx| editor.receive(&response, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        self.pending = true;
        if let Some(preview) = &self.preview {
            preview.draw(&request);
        }
        cx.notify();
    }

    fn receive(&mut self, response: &str, cx: &mut Context<Self>) {
        let Ok(frame) = serde_json::from_str::<Frame>(response) else {
            return;
        };
        if frame.id != self.revision {
            return;
        }
        self.pending = false;
        self.notice = (!frame.error.is_empty()).then_some(frame.error);
        if frame.frame.is_empty() {
            self.apply_frame(&[], cx);
        } else if let Some(data) = frame.frame.strip_prefix("data:image/png;base64,")
            && data.len() <= 24 * 1024 * 1024
            && let Ok(bytes) = STANDARD.decode(data)
        {
            self.apply_frame(&bytes, cx);
        } else {
            self.notice = Some("Couldn’t display this background.".into());
            cx.notify();
        }
        if self.closing {
            self.close(cx);
        }
    }

    fn apply_frame(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let file = self.path.join("active.png");
        self.image = if bytes.is_empty() {
            if file.exists() {
                let _ = fs::remove_file(file);
            }
            None
        } else {
            let image = decode(bytes);
            if let Err(error) = write(&file, bytes) {
                self.notice = Some(error.to_string());
            }
            image
        };
        self.save(cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            self.closing = true;
            cx.notify();
            return;
        }
        self.save(cx);
        self.preview = None;
        let _ = self.owner.update(cx, |workspace, cx| {
            workspace.background_editor = None;
            cx.notify();
        });
    }

    fn import(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(id) = self.library.active else {
            return;
        };
        let Some(home) = std::env::home_dir() else {
            return;
        };
        let Ok(files) = macos::pick_files_in(window, &home, false) else {
            return;
        };
        cx.spawn(async move |editor, cx| {
            let Ok(paths) = files.recv().await else {
                return;
            };
            let Some(file) = paths.into_iter().next() else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move {
                    let image = image::open(file)?.resize(
                        2048,
                        2048,
                        image::imageops::FilterType::Lanczos3,
                    );
                    let mut data = std::io::Cursor::new(Vec::new());
                    image.write_to(&mut data, image::ImageFormat::Png)?;
                    Ok::<_, image::ImageError>(data.into_inner())
                })
                .await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.library.active != Some(id) {
                    return;
                }
                match result
                    .map_err(io::Error::other)
                    .and_then(|data| write(&editor.path.join(format!("{id}.png")), &data))
                {
                    Ok(()) => {
                        if let Some(record) = editor.active_mut() {
                            record.photo = true;
                        }
                        editor.library.enabled = true;
                        editor.draw(true, cx);
                    }
                    Err(error) => {
                        editor.notice = Some(error.to_string());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn hide_preview(&self) {
        if let Some(preview) = &self.preview {
            preview.hide();
        }
    }
}

impl BackgroundEditor {
    fn choice(
        &self,
        id: &str,
        title: &str,
        options: Vec<String>,
        selected: usize,
        cx: &Context<Self>,
        apply: impl Fn(&mut Self, usize, &mut Context<Self>) + Clone + 'static,
    ) -> Div {
        let key = format!("background-{id}");
        let current = options.get(selected).cloned().unwrap_or_default();
        let control = button(key.clone(), "", true)
            .w(px(184.))
            .max_w(relative(0.62))
            .justify_between()
            .gap_2()
            .aria_label(format!("{title}, {current}"))
            .child(div().min_w_0().truncate().child(current))
            .child(crate::icons::inherited_glyph("chevron-down").size(px(14.)));
        shell::setting_row()
            .child(title.to_owned())
            .child(shell::dropdown_action(
                control,
                key,
                true,
                false,
                cx,
                move |_, window, cx| {
                    let items = options
                        .iter()
                        .map(|v| (v.as_str(), true))
                        .collect::<Vec<_>>();
                    if let Some(selection) = macos::show_checked_context_menu(
                        window,
                        window.mouse_position(),
                        &items,
                        Some(selected),
                    ) {
                        let apply = apply.clone();
                        cx.spawn(async move |editor, cx| {
                            if let Ok(index) = selection.recv().await {
                                let _ = editor.update(cx, |editor, cx| apply(editor, index, cx));
                            }
                        })
                        .detach();
                    }
                },
            ))
    }

    fn parameter(&self, key: &str, value: &Value, cx: &Context<Self>) -> Div {
        let title = label(key);
        if let Some(on) = value.as_bool() {
            let id = format!("background-{key}");
            let key = key.to_owned();
            return shell::setting_row()
                .child(title.clone())
                .child(shell::action(
                    shell::launcher_toggle(id.clone(), title.into(), on, true),
                    id,
                    true,
                    cx,
                    move |editor, _, cx| {
                        if let Some(record) = editor.active_mut() {
                            record.params[&key] = json!(!on);
                            editor.draw(false, cx);
                        }
                    },
                ));
        }
        if let Some(value) = value.as_str().filter(|text| !text.starts_with('#')) {
            let effect = self
                .library
                .active()
                .map_or("", |record| record.effect.as_str());
            let Some(options) = CATALOG
                .options
                .get(&format!("{effect}.{key}"))
                .or_else(|| CATALOG.options.get(key))
            else {
                return div();
            };
            let selected = options.iter().position(|item| item == value).unwrap_or(0);
            let key = key.to_owned();
            return self.choice(
                &key,
                &title,
                options.iter().map(|v| label(v)).collect(),
                selected,
                cx,
                {
                    let key = key.clone();
                    move |editor, index, cx| {
                        if let Some(record) = editor.active_mut()
                            && let Some(next) = options.get(index)
                        {
                            record.params[&key] = json!(next);
                            editor.draw(false, cx);
                        }
                    }
                },
            );
        }
        if let Some(values) = value.as_array() {
            let mut group = div().flex().flex_col().gap_1();
            for (i, value) in values.iter().enumerate() {
                group = group.child(self.color_row(
                    &format!("{key}/{i}"),
                    format!("Color {}", i + 1),
                    value,
                ));
            }
            let limit = self
                .library
                .active()
                .and_then(|r| CATALOG.effects.get(&r.effect))
                .map_or(8, |effect| effect.max_colors);
            let key = key.to_owned();
            let add = values.len() < limit;
            let remove = values.len() > 1;
            let action = |id: &'static str, title: &'static str, enabled: bool, add: bool| {
                let key = key.clone();
                shell::action(
                    button(id, title, enabled),
                    id,
                    enabled,
                    cx,
                    move |editor, _, cx| {
                        if let Some(record) = editor.active_mut()
                            && let Some(colors) = record.params[&key].as_array_mut()
                        {
                            if add {
                                colors.push(json!("#ffffff"));
                            } else {
                                colors.pop();
                            }
                            editor.clear_fields();
                            editor.draw(false, cx);
                        }
                    },
                )
            };
            return group.child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(action("background-add-color", "Add color", add, true))
                    .child(action(
                        "background-remove-color",
                        "Remove color",
                        remove,
                        false,
                    )),
            );
        }
        if let Some(field) = self.numbers.get(key) {
            return shell::setting_row()
                .child(div().min_w_0().child(title.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w(px(202.))
                        .max_w(relative(0.65))
                        .child(
                            Slider::new(&field.slider)
                                .accessibility_id(format!("background-slider-{key}"))
                                .accessibility_label(title)
                                .flex_1()
                                .min_w_0()
                                .bg(theme::color("window.accent"))
                                .text_color(theme::color("window.text")),
                        )
                        .child(div().w(px(68.)).flex_none().child(field.input.clone())),
                );
        }
        self.color_row(key, title, value)
    }

    fn color_row(&self, key: &str, title: String, value: &Value) -> Div {
        let Some(state) = self.colors.get(key) else {
            return div();
        };
        let text = value.as_str().unwrap_or_default().to_uppercase();
        shell::setting_row().child(title.clone()).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_color(theme::color("window.mutedText"))
                        .child(text),
                )
                .child(
                    ColorPicker::new(state)
                        .anchor(gpui::Anchor::BottomRight)
                        .accessibility_id(format!("background-color-{key}"))
                        .accessibility_label(title),
                ),
        )
    }

    fn settings(&self, cx: &Context<Self>) -> Stateful<Div> {
        let id = "background-enabled";
        let enabled = self.library.enabled;
        let mut rows = div()
            .id("background-settings")
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_2()
            .child(
                shell::setting_row()
                    .child(translate("Enable custom background"))
                    .child(shell::action(
                        shell::toggle(id, translate("Enable custom background"), enabled),
                        id,
                        true,
                        cx,
                        move |editor, _, cx| {
                            editor.library.enabled = !enabled;
                            editor.save(cx);
                        },
                    )),
            )
            .child(
                shell::setting_row()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(translate("Background")),
                    )
                    .child(shell::action(
                        button("background-add", "New background", true),
                        "background-add",
                        true,
                        cx,
                        |editor, _, cx| {
                            editor.library.enabled = true;
                            editor.add(cx);
                        },
                    )),
            );
        let Some(record) = self.library.active() else {
            return rows;
        };
        let selected = self
            .library
            .records
            .iter()
            .position(|item| item.id == record.id)
            .unwrap_or(0);
        let names = self
            .library
            .records
            .iter()
            .map(|item| item.name.clone())
            .collect();
        rows = rows
            .child(self.choice(
                "library",
                "Background",
                names,
                selected,
                cx,
                |editor, index, cx| {
                    if let Some(record) = editor.library.records.get(index) {
                        editor.select(Some(record.id), cx);
                    }
                },
            ))
            .child(
                shell::setting_row()
                    .child(translate("Name"))
                    .child(div().w(px(184.)).child(self.name.clone())),
            )
            .child(
                shell::setting_row()
                    .child(translate("Image"))
                    .child(shell::action(
                        button(
                            "background-image",
                            if record.photo {
                                "Change image…"
                            } else {
                                "Choose image…"
                            },
                            true,
                        ),
                        "background-image",
                        true,
                        cx,
                        |editor, window, cx| editor.import(window, cx),
                    )),
            );
        let effects = std::iter::once("none".to_string())
            .chain(CATALOG.effects.keys().cloned())
            .collect::<Vec<_>>();
        let current = effects
            .iter()
            .position(|effect| effect == &record.effect)
            .unwrap_or(0);
        let titles = effects
            .iter()
            .map(|effect| {
                if effect == "none" {
                    "No filter".into()
                } else {
                    label(effect)
                }
            })
            .collect();
        rows = rows.child(self.choice(
            "effect",
            "Filter",
            titles,
            current,
            cx,
            move |editor, index, cx| {
                if let Some(effect) = effects.get(index) {
                    editor.library.enabled = true;
                    editor.set_effect(effect.clone(), 0, cx);
                }
            },
        ));
        if let Some(effect) = CATALOG.effects.get(&record.effect) {
            rows = rows.child(self.choice(
                "preset",
                "Preset",
                effect.presets.iter().map(|p| p.name.clone()).collect(),
                record.preset,
                cx,
                |editor, index, cx| {
                    if let Some(record) = editor.library.active() {
                        editor.set_effect(record.effect.clone(), index, cx);
                    }
                },
            ));
        }
        let fade = record.fade;
        let slider = super::preferences::appearance::shared_slider(
            theme::glass::Control::percent("background-fade", "Fade", 0, 85),
            i32::from(fade),
            cx,
            |editor| &mut editor.slider_drag,
            |editor, _| {
                editor
                    .library
                    .active()
                    .map_or(0, |record| i32::from(record.fade))
            },
            |editor, value, cx| {
                if let Some(record) = editor.active_mut() {
                    let next = value.clamp(0, 100) as u8;
                    if next != record.fade {
                        record.fade = next;
                        editor.save(cx);
                    }
                }
            },
        );
        rows = rows.child(
            shell::setting_row().child(translate("Fade")).child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(slider)
                    .child(div().w(px(44.)).text_right().child(format!("{fade}%"))),
            ),
        );
        if let Some(params) = record.params.as_object() {
            for (key, value) in params {
                if !matches!(key.as_str(), "image" | "speed") {
                    rows = rows.child(self.parameter(key, value, cx));
                }
            }
        }
        let mut actions = div().flex().justify_between().gap_2();
        if self.confirming_delete {
            actions = actions
                .child(shell::action(
                    button("background-cancel", "Cancel", true),
                    "background-cancel",
                    true,
                    cx,
                    |editor, _, cx| {
                        editor.confirming_delete = false;
                        cx.notify();
                    },
                ))
                .child(shell::action(
                    primary("background-confirm-delete", "Delete", true),
                    "background-confirm-delete",
                    true,
                    cx,
                    |editor, _, cx| {
                        if let Some(id) = editor.library.active {
                            editor.library.records.retain(|record| record.id != id);
                            let _ = fs::remove_file(editor.path.join(format!("{id}.png")));
                            if let Some(record) = editor.library.records.first() {
                                editor.select(Some(record.id), cx);
                            } else {
                                editor.library.enabled = false;
                                editor.add(cx);
                            }
                        }
                    },
                ));
        } else {
            actions = actions.child(shell::action(
                button("background-delete", "Delete background", true),
                "background-delete",
                true,
                cx,
                |editor, _, cx| {
                    editor.confirming_delete = true;
                    cx.notify();
                },
            ));
            if record.effect != "none" {
                actions = actions.child(shell::action(
                    button("background-reset", "Reset", true),
                    "background-reset",
                    true,
                    cx,
                    |editor, _, cx| {
                        if let Some(record) = editor.library.active() {
                            editor.set_effect(record.effect.clone(), record.preset, cx);
                        }
                    },
                ));
            }
        }
        rows.child(actions)
    }
}

impl Render for BackgroundEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare_fields(window, cx);
        let picker_open = self.colors.values().any(|field| field.read(cx).is_open());
        if picker_open {
            self.hide_preview();
        }
        let preview = self.background();
        let close = shell::action(
            button("background-close", "", true)
                .aria_label("Close")
                .w(px(29.))
                .px_0()
                .child(crate::icons::inherited_glyph("pane-close").size(px(15.))),
            "background-close",
            true,
            cx,
            |editor, _, cx| editor.close(cx),
        );
        let panel = div()
            .id("background-editor")
            .accessibility_id("background-editor")
            .role(Role::Group)
            .aria_label("Customize Background")
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(14.))
            .overflow_hidden()
            .occlude()
            .bg(theme::color("window.surface").alpha(1.))
            .text_color(theme::color("window.text"))
            .when(theme::shadows(), |panel| panel.shadow_lg())
            .on_key_down(cx.listener(|editor, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    editor.close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(translate("Customize Background")),
                    )
                    .child(close),
            )
            .child(
                div()
                    .relative()
                    .mx_4()
                    .h(px(110.))
                    .flex_none()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .bg(theme::color("controls.insetInput"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_else(
                        self.preview.is_some() && !picker_open,
                        |slot| {
                            let preview = self.preview.clone().unwrap();
                            slot.child(
                                canvas(
                                    |bounds, _, _| bounds,
                                    move |bounds, _, window, _| preview.position(window, bounds),
                                )
                                .absolute()
                                .inset_0(),
                            )
                        },
                        |slot| {
                            slot.children(preview.layer(px(8.).into())).when(
                                preview.image.is_none(),
                                |slot| {
                                    slot.text_color(theme::color("window.mutedText"))
                                        .text_size(px(12.))
                                        .child(translate(
                                            "Choose an image or a generated background",
                                        ))
                                },
                            )
                        },
                    ),
            )
            .child(
                scrollbar::with_scrollbar(
                    "background-scroll",
                    &self.scroll,
                    self.settings(cx)
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll),
                )
                .flex_1()
                .min_h_0(),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .when_some(self.notice.clone(), |footer, notice| {
                        footer.child(
                            div()
                                .flex_1()
                                .text_color(theme::color("window.danger"))
                                .child(notice),
                        )
                    })
                    .child(shell::action(
                        primary("background-done", "Done", !self.closing),
                        "background-done",
                        !self.closing,
                        cx,
                        |editor, _, cx| editor.close(cx),
                    )),
            );
        panel
    }
}
