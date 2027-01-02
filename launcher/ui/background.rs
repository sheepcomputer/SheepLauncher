mod gif;
mod picker;

use gif::Gif;

use super::{
    Tab, Workspace,
    account_window::{hint_above, hint_below},
    editor::{button, modal, primary, section_title},
    input::TextInput,
    preferences::{shell, translate},
    scrollbar, theme,
    view::add::{dropdown_menu, dropdown_trigger, menu_choice},
};
use crate::platform::{self, PaperPreview};
use base64::{Engine, engine::general_purpose::STANDARD};
use gpui::{
    Context, Corners, Div, Entity, FocusHandle, FontWeight, ObjectFit, Render, RenderImage, Role,
    ScrollHandle, Stateful, WeakEntity, Window, canvas, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use gpui_component::{
    color_picker::{ColorPickerEvent, ColorPickerState},
    slider::{Slider, SliderEvent, SliderState},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs, io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) const PAUSE_KEY: &str = "PauseAnimatedBackgrounds";
const CONTROL_WIDTH: f32 = 204.;
const TEXT_SIZE: f32 = 12.;
const IMAGE_DITHERING_SIZE: RangeInclusive<f64> = 0.1..=5.;
const HTML: &str = include_str!("../background/editor.html");
const VENDOR: &str = include_str!("../background/vendor/paper.js");
const EDITOR: &str = include_str!("../background/editor.js");

#[derive(Clone, Default, Deserialize, Serialize)]
struct Library {
    enabled: bool,
    active: Option<Uuid>,
    records: Vec<Record>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Record {
    id: Uuid,
    name: String,
    photo: bool,
    #[serde(default)]
    gif: bool,
    effect: String,
    preset: usize,
    params: Value,
    fade: u8,
}

impl Library {
    #[cfg(windows)]
    fn restore_saved(&mut self, saved: &Self) {
        self.clone_from(saved);
    }

    #[cfg(windows)]
    fn prune_sources(&self, path: &Path, candidates: &mut Vec<Uuid>) {
        for id in candidates.drain(..) {
            if !self.records.iter().any(|record| record.id == id) {
                for ext in ["png", "gif"] {
                    let _ = fs::remove_file(path.join(format!("{id}.{ext}")));
                }
            }
        }
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let data = serde_json::to_vec(self).map_err(io::Error::other)?;
        write(&path.join("library.json"), &data)
    }

    #[cfg(any(windows, test))]
    fn save_frame(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let file = path.join("active.png");
        let mut backup = tempfile::NamedTempFile::new_in(path)?.into_temp_path();
        let had_frame = match fs::rename(&file, &backup) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        let mut published = false;
        let result = (|| {
            if !bytes.is_empty() {
                write(&file, bytes)?;
                published = true;
            }
            self.save(path)
        })();
        if let Err(error) = result {
            let restore = if had_frame {
                fs::rename(&backup, &file)
            } else if published {
                fs::remove_file(&file)
            } else {
                Ok(())
            };
            if let Err(restore_error) = restore {
                if had_frame {
                    backup.disable_cleanup(true);
                    return Err(io::Error::other(format!(
                        "{error}. Couldn’t restore the previous frame: {restore_error}. Backup: {}",
                        backup.display()
                    )));
                }
                return Err(io::Error::other(format!(
                    "{error}. Couldn’t remove the new frame: {restore_error}"
                )));
            }
            return Err(error);
        }
        Ok(())
    }

    fn active(&self) -> Option<&Record> {
        self.records
            .iter()
            .find(|item| Some(item.id) == self.active)
    }

    fn load(path: &Path) -> Self {
        let mut library: Self = fs::read(path.join("library.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        for record in &mut library.records {
            if record.effect == "imageDithering"
                && let Some(size) = record.params["size"].as_f64()
                && !IMAGE_DITHERING_SIZE.contains(&size)
            {
                record.params["size"] =
                    json!(size.clamp(*IMAGE_DITHERING_SIZE.start(), *IMAGE_DITHERING_SIZE.end()));
            }
        }
        library
    }
}

#[derive(Default)]
pub(super) struct Background {
    playback: Option<Rc<Playback>>,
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
    pub(super) fn load(path: &Path, cx: &mut Context<Workspace>) -> Self {
        let library = Library::load(path);
        let Some(active) = library.active().filter(|_| library.enabled) else {
            return Self::default();
        };
        let image = fs::read(path.join("active.png"))
            .ok()
            .and_then(|bytes| decode(&bytes));
        let playback = if active.animated() || active.gif {
            Playback::new(cx.weak_entity(), active.effect != "none", cx)
                .ok()
                .inspect(|player| {
                    player.draw(active, path, true, None, cx);
                })
        } else {
            None
        };
        Self {
            playback,
            image,
            fade: f32::from(active.fade) / 100.,
        }
    }

    fn image_layer(image: Arc<RenderImage>, radius: gpui::AbsoluteLength) -> Div {
        div().absolute().inset_0().overflow_hidden().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let crop = ObjectFit::Cover.get_bounds(bounds, image.size(0));
                    let corners = Corners::all(radius.to_pixels(window.rem_size()));
                    let _ = window.paint_image(bounds, crop, corners, image, 0, false);
                },
            )
            .size_full(),
        )
    }

    pub(super) fn layer(&self, radius: gpui::AbsoluteLength) -> Option<Div> {
        let image = self
            .playback
            .as_ref()
            .and_then(|player| player.image.borrow().clone())
            .or_else(|| self.image.clone())?;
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
            Self::image_layer(image, radius)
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

impl Effect {
    fn supports_motion(&self) -> bool {
        self.presets.iter().any(|preset| {
            preset.params["speed"]
                .as_f64()
                .is_some_and(|speed| speed != 0.)
        })
    }
}

#[derive(Deserialize)]
struct Preset {
    name: String,
    params: Value,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let catalog: Catalog = serde_json::from_str(include_str!("../background/catalog.json"))
        .expect("Paper shader catalog");
    #[cfg(windows)]
    let catalog = {
        let mut catalog = catalog;
        catalog.effects.insert(
            "driftingColors".into(),
            Effect {
                max_colors: 5,
                presets: [
                    ("Twilight", ["#10214f", "#4063bc", "#d385c4"]),
                    ("Lagoon", ["#052b32", "#238682", "#b9f1cb"]),
                    ("Embers", ["#45162d", "#da5844", "#ffc580"]),
                ]
                .into_iter()
                .map(|(name, colors)| Preset {
                    name: name.into(),
                    params: json!({"speed":1.0,"colors": colors}),
                })
                .collect(),
            },
        );
        catalog
    };
    catalog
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
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
}

impl Frame {
    fn pixels(&self) -> Option<Arc<RenderImage>> {
        if !(1..=800).contains(&self.width)
            || !(1..=800).contains(&self.height)
            || self.frame.len() > 4 * 1024 * 1024
        {
            return None;
        }
        let mut image = image::RgbaImage::from_raw(
            self.width,
            self.height,
            STANDARD.decode(&self.frame).ok()?,
        )?;
        for pixel in image.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
    }
}

impl Record {
    fn supports_motion(&self) -> bool {
        CATALOG
            .effects
            .get(&self.effect)
            .is_some_and(Effect::supports_motion)
    }

    fn animated(&self) -> bool {
        self.supports_motion()
            && self.params["speed"]
                .as_f64()
                .is_some_and(|speed| speed != 0.)
            && (!self.needs_photo() || self.photo)
    }

    fn needs_photo(&self) -> bool {
        matches!(
            self.effect.as_str(),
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
        )
    }
}

struct Playback {
    owner: WeakEntity<Workspace>,
    preview: Option<PaperPreview>,
    gif: RefCell<Option<Arc<Gif>>>,
    gif_load: RefCell<Option<gpui::Task<()>>>,
    gif_index: Cell<usize>,
    revision: Cell<u64>,
    pending: Cell<bool>,
    timer: RefCell<Option<gpui::Task<()>>>,
    animated: Cell<bool>,
    shader_motion: Cell<bool>,
    elapsed: Cell<Duration>,
    image: RefCell<Option<Arc<RenderImage>>>,
}

impl Playback {
    fn new(owner: WeakEntity<Workspace>, shader: bool, cx: &mut gpui::App) -> io::Result<Rc<Self>> {
        let (send, recv) = async_channel::unbounded();
        let preview = if shader {
            let html = HTML
                .replace("/*VENDOR*/", VENDOR)
                .replace("/*EDITOR*/", EDITOR);
            Some(PaperPreview::new(&html, send)?)
        } else {
            None
        };
        let player = Rc::new(Self {
            owner: owner.clone(),
            preview,
            gif: RefCell::new(None),
            gif_load: RefCell::new(None),
            gif_index: Cell::new(0),
            revision: Cell::new(0),
            pending: Cell::new(false),
            timer: RefCell::new(None),
            animated: Cell::new(false),
            shader_motion: Cell::new(false),
            elapsed: Cell::new(Duration::ZERO),
            image: RefCell::new(None),
        });
        if !shader {
            return Ok(player);
        }
        let weak = Rc::downgrade(&player);
        cx.spawn(async move |cx| {
            while let Ok(response) = recv.recv().await {
                let decoded = cx
                    .background_executor()
                    .spawn(async move {
                        let frame = serde_json::from_str::<Frame>(&response).ok();
                        let image = frame
                            .as_ref()
                            .filter(|frame| frame.width != 0)
                            .and_then(Frame::pixels);
                        (frame, image)
                    })
                    .await;
                let Some(player) = weak.upgrade() else { break };
                let (frame, image) = decoded;
                if frame
                    .as_ref()
                    .is_some_and(|frame| frame.id != player.revision.get())
                {
                    continue;
                }
                player.pending.set(false);
                if frame.as_ref().is_some_and(|frame| frame.width != 0) {
                    if let Some(image) = image {
                        player.show_frame(image, cx);
                    } else {
                        player.animated.set(false);
                        player.timer.take();
                    }
                    continue;
                }
                if frame.as_ref().is_none_or(|frame| !frame.error.is_empty()) {
                    player.animated.set(false);
                    player.timer.take();
                }
                let editor = owner
                    .update(cx, |workspace, cx| {
                        cx.notify();
                        workspace
                            .background_editor
                            .as_ref()
                            .map(|(_, editor)| editor.clone())
                    })
                    .ok()
                    .flatten();
                if let Some(editor) = editor {
                    editor.update(cx, |editor, cx| {
                        if editor
                            .preview
                            .as_ref()
                            .is_some_and(|active| Rc::ptr_eq(active, &player))
                        {
                            editor.receive(frame, cx);
                        }
                    });
                }
            }
        })
        .detach();
        Ok(player)
    }

    fn show_frame(&self, image: Arc<RenderImage>, cx: &mut gpui::AsyncApp) {
        let _ = self.owner.update(cx, |workspace, cx| {
            if let Some(previous) = self.image.replace(Some(image)) {
                cx.drop_image(previous, None);
            }
            if let Some((_, editor)) = &workspace.background_editor {
                gpui::App::notify(cx, editor.entity_id());
            }
            if workspace.background.playback.is_some() {
                cx.notify();
            }
        });
    }

    fn draw(
        self: &Rc<Self>,
        record: &Record,
        path: &Path,
        source_changed: bool,
        imported: Option<Arc<Gif>>,
        cx: &mut gpui::App,
    ) {
        let revision = self.revision.get() + 1;
        self.revision.set(revision);
        self.pending.set(self.preview.is_some());
        let shader_motion = record.animated();
        self.shader_motion.set(shader_motion);
        self.animated.set(shader_motion || record.gif);
        self.elapsed.set(Duration::ZERO);
        self.gif_index.set(0);
        if source_changed || !record.gif {
            self.gif_load.take();
            self.gif.replace(imported);
        }
        if let Some(gif) = self.gif.borrow().as_ref() {
            self.animated.set(shader_motion || gif.animated());
        } else if record.gif && self.gif_load.borrow().is_none() {
            let file = path.join(format!("{}.gif", record.id));
            let weak = Rc::downgrade(self);
            let load = cx.spawn(async move |cx| {
                let gif = cx
                    .background_executor()
                    .spawn(async move { Gif::read(&file).and_then(|bytes| Gif::decode(&bytes)) })
                    .await;
                let Some(player) = weak.upgrade() else { return };
                match gif {
                    Ok(gif) => {
                        player.elapsed.set(Duration::ZERO);
                        if player.preview.is_none() {
                            player.show_frame(gif.frame(0), cx);
                        }
                        player.animated.set(
                            player.animated.get() && (player.shader_motion.get() || gif.animated()),
                        );
                        if !player.animated.get() {
                            player.timer.take();
                        }
                        player.gif.replace(Some(Arc::new(gif)));
                    }
                    Err(_) => {
                        player.animated.set(false);
                        player.timer.take();
                    }
                }
            });
            self.gif_load.replace(Some(load));
        }
        let Some(preview) = &self.preview else { return };
        let mut request = json!({
            "id": revision,
            "effect": record.effect,
            "params": record.params,
            "imageFilter": record.needs_photo(),
        });
        if source_changed || revision == 1 {
            let source = record
                .photo
                .then(|| fs::read(path.join(format!("{}.png", record.id))).ok())
                .flatten()
                .map(|bytes| format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
            request["source"] = json!(source);
        }
        preview.draw(&request);
    }

    fn play(self: &Rc<Self>, visible: bool, cx: &mut Context<Workspace>) {
        if !visible || !self.animated.get() {
            self.timer.take();
            return;
        }
        if self.timer.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let timer = cx.spawn(async move |_, cx| {
            let mut previous = Instant::now();
            loop {
                let wait = weak
                    .upgrade()
                    .and_then(|player| {
                        if player.preview.is_some() {
                            return None;
                        }
                        let gif = player.gif.borrow();
                        gif.as_ref().map(|gif| gif.remaining(player.elapsed.get()))
                    })
                    .unwrap_or(Duration::from_millis(66));
                cx.background_executor().timer(wait).await;
                let Some(player) = weak.upgrade() else { break };
                let now = Instant::now();
                player
                    .elapsed
                    .set(player.elapsed.get() + now.duration_since(previous));
                previous = now;
                if player.pending.get() {
                    continue;
                }
                let gif = player.gif.borrow().clone();
                let mut request = json!({
                    "id": player.revision.get(),
                    "elapsed": player.elapsed.get().as_secs_f64() * 1000.,
                });
                if let Some(gif) = gif {
                    let index = gif.index(player.elapsed.get());
                    if player.gif_index.replace(index) != index {
                        if player.preview.is_none() {
                            player.show_frame(gif.frame(index), cx);
                            continue;
                        }
                        let revision = player.revision.get();
                        let png = cx
                            .background_executor()
                            .spawn(
                                async move { gif.png(index).map(|bytes| STANDARD.encode(bytes)) },
                            )
                            .await;
                        if player.revision.get() != revision {
                            continue;
                        }
                        if let Ok(png) = png {
                            request["gifFrame"] = json!(format!("data:image/png;base64,{png}"));
                        }
                    }
                }
                if let Some(preview) = &player.preview {
                    player.pending.set(true);
                    preview.draw(&request);
                }
            }
        });
        self.timer.replace(Some(timer));
    }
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
    fn for_parameter(effect: &str, key: &str, value: f64) -> Self {
        let (min, max, step): (f32, f32, f32) = match (effect, key) {
            ("warp", "speed") => (0., 20., 0.01),
            (_, "speed") => (0., 5., 0.01),
            (_, "frame") => (0., 30_000., 10.),
            (_, "worldWidth" | "worldHeight") => (0., 4096., 1.),
            (_, "scale") => (0.01, 4., 0.01),
            (_, "rotation" | "angle" | "focalAngle") => (0., 360., 1.),
            ("colorPanels", "angle1" | "angle2") => (-1., 1., 0.01),
            ("colorPanels", "length") => (0., 3., 0.01),
            ("colorPanels", "blur") => (0., 0.5, 0.005),
            ("colorPanels", "density") => (0., 7., 0.01),
            ("imageDithering", "size") => {
                return Self {
                    min: *IMAGE_DITHERING_SIZE.start() as f32,
                    max: *IMAGE_DITHERING_SIZE.end() as f32,
                    step: 0.1,
                };
            }
            ("dithering", "size") => (0.1, 120., 0.1),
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
    preview: Option<Rc<Playback>>,
    image: Option<Arc<RenderImage>>,
    slider_drag: Option<&'static str>,
    pending: bool,
    #[cfg(windows)]
    unpublished: bool,
    #[cfg(windows)]
    saved: Library,
    #[cfg(windows)]
    changed_sources: Vec<Uuid>,
    closing: bool,
    notice: Option<String>,
    menu: Option<String>,
    menu_scroll: ScrollHandle,
    popup_focus: FocusHandle,
    return_focus: Option<FocusHandle>,
    confirming_delete: bool,
    minimized: bool,
    expansion: f32,
    transition: Option<(Instant, f32)>,
}

impl Workspace {
    pub(super) fn play_background(
        &self,
        visible: bool,
        studio_visible: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(player) = &self.background.playback {
            player.play(visible, cx);
        }
        if let Some((_, editor)) = &self.background_editor
            && let Some(player) = editor.read(cx).preview.clone()
            && !self
                .background
                .playback
                .as_ref()
                .is_some_and(|active| Rc::ptr_eq(active, &player))
        {
            player.play(visible && studio_visible && !editor.read(cx).minimized, cx);
        }
    }

    pub(super) fn open_background_editor(
        &mut self,
        pane: u64,
        cx: &mut Context<Self>,
    ) -> io::Result<()> {
        if let Some((target, editor)) = &mut self.background_editor {
            *target = pane;
            editor.update(cx, |editor, cx| {
                if editor.minimized {
                    editor.toggle_minimized(cx);
                }
            });
            cx.notify();
            return Ok(());
        }
        let store = self
            .launcher
            .as_ref()
            .ok_or_else(|| io::Error::other("Launcher settings are unavailable."))?;
        let path = store.data.join("backgrounds");
        fs::create_dir_all(&path)?;
        let owner = cx.weak_entity();
        let player = self.background.playback.clone();
        let editor = cx.new(|cx| {
            let mut editor = BackgroundEditor::new(owner, path, cx);
            editor.preview = player;
            editor
        });
        let initial = editor.downgrade();
        self.background_editor = Some((pane, editor));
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
            #[cfg(windows)]
            saved: library.clone(),
            #[cfg(windows)]
            changed_sources: Vec::new(),
            library,
            name,
            numbers: Default::default(),
            colors: Default::default(),
            scroll: Default::default(),
            preview: None,
            image: None,
            slider_drag: None,
            pending: false,
            #[cfg(windows)]
            unpublished: false,
            closing: false,
            notice: None,
            menu: None,
            menu_scroll: Default::default(),
            popup_focus: cx.focus_handle(),
            return_focus: None,
            confirming_delete: false,
            minimized: false,
            expansion: 1.,
            transition: None,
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
            gif: false,
            effect: "none".into(),
            preset: 0,
            params: json!({}),
            fade: 100,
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
            if key == "speed" && !record.supports_motion() {
                continue;
            }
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
        if let Some(speed) = record.params.get_mut("speed") {
            *speed = json!(0);
        }
        record.effect = effect;
        record.preset = index;
        self.clear_fields();
        self.draw(true, cx);
    }

    #[cfg(windows)]
    fn discard_failed_draw(&mut self, cx: &mut Context<Self>) {
        self.pending = false;
        self.hide_preview();
        self.preview = self
            .owner
            .upgrade()
            .and_then(|owner| owner.read(cx).background.playback.clone());
        self.library.restore_saved(&self.saved);
        if let (Some(player), Some(record)) = (&self.preview, self.library.active()) {
            player.draw(record, &self.path, true, None, cx);
        }
        self.library
            .prune_sources(&self.path, &mut self.changed_sources);
        self.unpublished = false;
        self.image = fs::read(self.path.join("active.png"))
            .ok()
            .and_then(|bytes| decode(&bytes));
        self.clear_fields();
        self.slider_drag = None;
        let title = self
            .library
            .active()
            .map_or(String::new(), |record| record.name.clone());
        self.name.update(cx, |name, cx| name.set_value(title, cx));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if self.unpublished {
            cx.notify();
            return;
        }
        self.finish_save(self.library.save(&self.path), cx);
    }

    fn finish_save(&mut self, result: io::Result<()>, cx: &mut Context<Self>) {
        if let Err(error) = result {
            self.notice = Some(error.to_string());
            #[cfg(windows)]
            {
                self.discard_failed_draw(cx);
                return;
            }
        } else {
            #[cfg(windows)]
            {
                self.saved.clone_from(&self.library);
                self.library
                    .prune_sources(&self.path, &mut self.changed_sources);
            }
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
            if let Some(previous) = &workspace.background.playback
                && !next
                    .playback
                    .as_ref()
                    .is_some_and(|player| Rc::ptr_eq(player, previous))
                && let Some(image) = previous.image.take()
            {
                cx.drop_image(image, None);
            }
            workspace.background = next;
            cx.notify();
        });
        cx.notify();
    }

    fn background(&self) -> Background {
        Background {
            playback: self.preview.clone().filter(|player| player.animated.get()),
            image: self.image.clone(),
            fade: self
                .library
                .active()
                .map_or(0., |record| f32::from(record.fade) / 100.),
        }
    }

    fn draw(&mut self, source_changed: bool, cx: &mut Context<Self>) {
        self.draw_source(source_changed, None, cx);
    }

    fn draw_source(
        &mut self,
        source_changed: bool,
        imported: Option<Arc<Gif>>,
        cx: &mut Context<Self>,
    ) {
        self.notice = None;
        let Some(record) = self.library.active() else {
            return;
        };
        #[cfg(windows)]
        {
            self.unpublished = true;
        }
        let photo = self.path.join(format!("{}.png", record.id));
        let needs_photo = record.needs_photo();
        if let Some(player) = &self.preview {
            player.timer.take();
            if let Some(previous) = player.image.take() {
                cx.drop_image(previous, None);
            }
        }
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
            if record.gif
                && let Ok(player) = Playback::new(self.owner.clone(), false, cx)
            {
                player.draw(record, &self.path, true, imported, cx);
                self.preview = Some(player);
            }
            self.apply_frame(&bytes, cx);
            return;
        }
        if self
            .preview
            .as_ref()
            .is_none_or(|player| player.preview.is_none())
        {
            match Playback::new(self.owner.clone(), true, cx) {
                Ok(player) => self.preview = Some(player),
                Err(error) => {
                    self.notice = Some(error.to_string());
                    #[cfg(windows)]
                    self.discard_failed_draw(cx);
                    #[cfg(not(windows))]
                    cx.notify();
                    return;
                }
            }
        }
        self.pending = true;
        if let Some(player) = &self.preview {
            player.draw(record, &self.path, source_changed, imported, cx);
        }
        cx.notify();
    }

    fn receive(&mut self, frame: Option<Frame>, cx: &mut Context<Self>) {
        if !self.pending {
            if let Some(frame) = frame.filter(|frame| !frame.error.is_empty()) {
                self.notice = Some(frame.error);
                cx.notify();
            }
            return;
        }
        self.pending = false;
        #[cfg(windows)]
        if frame
            .as_ref()
            .is_none_or(|f| !f.error.is_empty() || f.frame.is_empty())
        {
            let reason = frame
                .map(|f| f.error)
                .filter(|err| !err.is_empty())
                .unwrap_or_else(|| "Couldn’t render this background.".into());
            self.notice = Some(format!("{reason} Changes weren’t saved."));
            self.discard_failed_draw(cx);
            if self.closing {
                self.close(cx);
            }
            return;
        }
        if let Some(frame) = frame {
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
                #[cfg(windows)]
                self.discard_failed_draw(cx);
                #[cfg(not(windows))]
                cx.notify();
            }
        } else {
            self.preview = None;
            self.notice = Some("Couldn’t display this background.".into());
            let bytes = self
                .library
                .active()
                .filter(|record| record.photo)
                .and_then(|record| fs::read(self.path.join(format!("{}.png", record.id))).ok())
                .unwrap_or_default();
            self.apply_frame(&bytes, cx);
        }
        if self.closing {
            self.close(cx);
        }
    }

    #[cfg(windows)]
    fn apply_frame(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let image = decode(bytes);
        if !bytes.is_empty() && image.is_none() {
            self.notice = Some("Couldn’t display this background. Changes weren’t saved.".into());
            self.discard_failed_draw(cx);
            return;
        }
        let result = self.library.save_frame(&self.path, bytes);
        if result.is_ok() {
            self.image = image;
            self.unpublished = false;
        }
        self.finish_save(result, cx);
    }

    #[cfg(not(windows))]
    fn apply_frame(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let file = self.path.join("active.png");
        self.image = if bytes.is_empty() {
            let _ = fs::remove_file(file);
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

    fn toggle_minimized(&mut self, cx: &mut Context<Self>) {
        self.minimized = !self.minimized;
        self.transition = Some((Instant::now(), self.expansion));
        cx.notify();
    }

    fn advance_expansion(&mut self, window: &mut Window, cx: &Context<Self>) {
        let Some((start, from)) = self.transition else {
            return;
        };
        let target = if self.minimized { 0. } else { 1. };
        let progress = self.owner.upgrade().and_then(|owner| {
            let motion = &owner.read(cx).pane_motion;
            if !motion.enabled(platform::reduce_motion()) {
                return None;
            }
            motion.progress_since(start, Instant::now())
        });
        if let Some(progress) = progress {
            self.expansion = from + (target - from) * progress;
            window.request_animation_frame();
        } else {
            self.expansion = target;
            self.transition = None;
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            #[cfg(windows)]
            if !self.closing {
                cx.spawn(async move |editor, cx| {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    let _ = editor.update(cx, |editor, cx| {
                        if editor.pending && editor.closing {
                            editor.discard_failed_draw(cx);
                            editor.close(cx);
                        }
                    });
                })
                .detach();
            }
            self.closing = true;
            cx.notify();
            return;
        }
        self.save(cx);
        self.hide_preview();
        if !self.library.enabled
            && let Some(player) = &self.preview
            && let Some(image) = player.image.take()
        {
            cx.drop_image(image, None);
        }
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
        let Ok(files) = platform::pick_download_file(cx, window) else {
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
                    let (bytes, gif) = gif::import(&file)?;
                    let poster = gif.as_ref().map(|gif| gif.png(0)).transpose()?;
                    Ok::<_, io::Error>((bytes, poster, gif))
                })
                .await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.library.active != Some(id) {
                    return;
                }
                #[cfg(windows)]
                let previous_id = id;
                #[cfg(windows)]
                let id = Uuid::new_v4();
                let gif_path = editor.path.join(format!("{id}.gif"));
                let png_path = editor.path.join(format!("{id}.png"));
                match result.and_then(|(data, poster, gif)| {
                    if let Some(poster) = poster {
                        gif::save(&gif_path, &data, &poster)?;
                        Ok(gif)
                    } else {
                        write(&png_path, &data)?;
                        let _ = fs::remove_file(&gif_path);
                        Ok(None)
                    }
                }) {
                    Ok(gif) => {
                        if let Some(record) = editor.active_mut() {
                            #[cfg(windows)]
                            {
                                record.id = id;
                            }
                            record.photo = true;
                            record.gif = gif.is_some();
                        }
                        #[cfg(windows)]
                        {
                            editor.library.active = Some(id);
                            editor.changed_sources.extend([previous_id, id]);
                        }
                        editor.library.enabled = true;
                        editor.draw_source(true, gif, cx);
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
        if let Some(preview) = self
            .preview
            .as_ref()
            .and_then(|player| player.preview.as_ref())
        {
            preview.hide();
        }
    }
}

impl BackgroundEditor {
    fn open_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.return_focus = window.focused(cx);
        window.focus(&self.popup_focus, cx);
        cx.notify();
    }

    fn dismiss_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.confirming_delete = false;
        if let Some(focus) = self.return_focus.take() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn popup_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss_popup(window, cx),
            "tab" => {
                if event.keystroke.modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                if !self.popup_focus.contains_focused(window, cx) {
                    window.focus(&self.popup_focus, cx);
                }
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn control_column(control: impl IntoElement) -> Div {
        div()
            .w(px(CONTROL_WIDTH))
            .max_w(relative(0.62))
            .child(control)
    }

    fn control_row(title: &str, control: impl IntoElement) -> Div {
        shell::setting_row()
            .child(div().flex_1().min_w_0().child(translate(title)))
            .child(Self::control_column(control))
    }

    fn background_button(
        id: &'static str,
        title: &'static str,
        icon: &'static str,
        enabled: bool,
    ) -> Stateful<Div> {
        let label = translate(title);
        button(id, "", enabled)
            .aria_label(label.clone())
            .px_1()
            .gap_1()
            .child(
                crate::icons::inherited_glyph(icon)
                    .size(px(13.))
                    .flex_none(),
            )
            .child(label)
    }

    fn choice(
        &self,
        id: &str,
        title: &str,
        options: Vec<String>,
        selected: Option<usize>,
        cx: &Context<Self>,
        apply: impl Fn(&mut Self, usize, &mut Context<Self>) + Clone + 'static,
    ) -> Div {
        let key = format!("background-{id}");
        let current = selected
            .and_then(|index| options.get(index).cloned())
            .unwrap_or_else(|| translate("Saved filter").to_string());
        let open = self.menu.as_deref() == Some(&key);
        let trigger = shell::dropdown_action(
            dropdown_trigger(key.clone(), title.to_owned().into(), current.into(), open),
            key.clone(),
            true,
            open,
            cx,
            {
                let key = key.clone();
                move |editor, window, cx| {
                    if open {
                        editor.dismiss_popup(window, cx);
                    } else {
                        editor.menu = Some(key.clone());
                        editor.menu_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        if let Some(index) = selected {
                            editor.menu_scroll.scroll_to_item(index);
                        }
                        editor.open_popup(window, cx);
                    }
                }
            },
        );
        let menu = open.then(|| {
            let choices = div()
                .id("background-choices")
                .track_focus(&self.popup_focus)
                .tab_group()
                .on_key_down(cx.listener(Self::popup_key))
                .overflow_y_scroll()
                .track_scroll(&self.menu_scroll)
                .max_h(px(280.))
                .flex()
                .flex_col()
                .gap_1()
                .children(options.into_iter().enumerate().map(|(index, option)| {
                    let id = format!("{key}-option-{index}");
                    let apply = apply.clone();
                    shell::dropdown_action(
                        menu_choice(id.clone(), option.into(), Some(index) == selected),
                        id,
                        true,
                        false,
                        cx,
                        move |editor, window, cx| {
                            editor.dismiss_popup(window, cx);
                            apply(editor, index, cx);
                        },
                    )
                }));
            scrollbar::with_scrollbar("background-options-scroll", &self.menu_scroll, choices)
        });
        let control = dropdown_menu(trigger, menu, CONTROL_WIDTH, cx, |editor, cx| {
            editor.menu = None;
            editor.return_focus = None;
            cx.notify();
        });
        Self::control_row(title, control)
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
            let selected = options.iter().position(|item| item == value).or(Some(0));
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
            let mut group = div().flex().flex_col();
            let can_remove = values.len() > 1;
            for (index, value) in values.iter().enumerate() {
                let color_key = format!("{key}/{index}");
                let id = format!("background-remove-color-{color_key}");
                let label = format!("{} {}", translate("Remove color"), index + 1);
                let parameter = key.to_owned();
                let remove = shell::action(
                    Self::color_action(&id, label, "delete", can_remove),
                    id,
                    can_remove,
                    cx,
                    move |editor, _, cx| {
                        if let Some(record) = editor.active_mut()
                            && let Some(colors) = record.params[&parameter].as_array_mut()
                            && colors.len() > 1
                            && index < colors.len()
                        {
                            colors.remove(index);
                            editor.clear_fields();
                            editor.draw(false, cx);
                        }
                    },
                );
                group = group.child(self.color_row(
                    &color_key,
                    format!("Color {}", index + 1),
                    value,
                    remove,
                    cx,
                ));
            }
            let limit = self
                .library
                .active()
                .and_then(|r| CATALOG.effects.get(&r.effect))
                .map_or(8, |effect| effect.max_colors);
            let key = key.to_owned();
            let can_add = values.len() < limit;
            let id = "background-add-color";
            return group.child(shell::action(
                Self::background_button(id, "Add color", "new-tab", can_add)
                    .w_full()
                    .mt_1(),
                id,
                can_add,
                cx,
                move |editor, _, cx| {
                    if let Some(record) = editor.active_mut()
                        && let Some(colors) = record.params[&key].as_array_mut()
                        && colors.len() < limit
                    {
                        colors.push(json!("#ffffff"));
                        editor.clear_fields();
                        editor.draw(false, cx);
                    }
                },
            ));
        }
        if let Some(field) = self.numbers.get(key) {
            return Self::control_row(
                &title,
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        Slider::new(&field.slider)
                            .accessibility_id(format!("background-slider-{key}"))
                            .accessibility_label(title.clone())
                            .flex_1()
                            .min_w_0()
                            .px_2()
                            .bg(theme::color("window.accent"))
                            .text_color(theme::color("window.text")),
                    )
                    .child(div().w(px(68.)).flex_none().child(field.input.clone())),
            );
        }
        let id = format!("background-locked-color-{key}");
        let lock = super::view::disabled_control(
            Self::color_action(&id, title.clone(), "lock", false).accessibility_id(id),
        );
        self.color_row(key, title, value, lock, cx)
    }

    fn color_action(id: &str, label: String, icon: &'static str, enabled: bool) -> Stateful<Div> {
        let hint = translate(if enabled {
            "Remove"
        } else {
            "Cannot be removed"
        });
        hint_below(
            button(id.to_owned(), "", enabled)
                .aria_label(label)
                .aria_description(hint.clone())
                .size(px(29.))
                .p_0()
                .child(crate::icons::inherited_glyph(icon).size(px(15.))),
            hint,
        )
    }

    fn color_row(
        &self,
        key: &str,
        title: String,
        value: &Value,
        action: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Div {
        let Some(state) = self.colors.get(key) else {
            return div();
        };
        let text = value.as_str().unwrap_or_default().to_uppercase();
        Self::control_row(
            &title,
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .child(
                    div()
                        .text_color(theme::color("window.mutedText"))
                        .child(text),
                )
                .child(picker::color_control(
                    state,
                    format!("background-color-{key}"),
                    title.clone(),
                    cx,
                ))
                .child(action),
        )
    }

    fn settings_section(title: &'static str, rows: Vec<Div>) -> Div {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .child(section_title(title))
            .children(rows)
    }

    fn presets(&self, effect: &Effect, selected: usize, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("background-presets")
            .accessibility_id("background-presets")
            .role(Role::RadioGroup)
            .aria_label(translate("Presets"))
            .flex()
            .flex_col()
            .gap_1()
            .children(effect.presets.chunks(2).enumerate().map(|(row, pair)| {
                div()
                    .flex()
                    .gap_1()
                    .children(pair.iter().enumerate().map(|(column, preset)| {
                        let index = row * 2 + column;
                        let id = format!("background-preset-option-{index}");
                        let active = index == selected;
                        let control = button(id.clone(), "", true)
                            .flex_1()
                            .min_w_0()
                            .px_1()
                            .role(Role::RadioButton)
                            .aria_label(preset.name.clone())
                            .aria_toggled(if active {
                                gpui::Toggled::True
                            } else {
                                gpui::Toggled::False
                            })
                            .when(active, |button| {
                                button
                                    .bg(theme::color("sidebar.selection"))
                                    .border_color(theme::color("window.accent"))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(div().truncate().child(preset.name.clone()));
                        shell::dropdown_action(
                            control,
                            id,
                            true,
                            false,
                            cx,
                            move |editor, _, cx| {
                                if let Some(record) = editor.library.active() {
                                    editor.set_effect(record.effect.clone(), index, cx);
                                }
                            },
                        )
                    }))
            }))
    }

    fn settings(&self, cx: &Context<Self>) -> Stateful<Div> {
        let id = "background-enabled";
        let enabled = self.library.enabled;
        let rows = div()
            .id("background-settings")
            .flex()
            .flex_col()
            .px_4()
            .py_3();
        let mut background = vec![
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
        ];
        let Some(record) = self.library.active() else {
            return rows.child(Self::settings_section("Background", background));
        };
        let selected = self
            .library
            .records
            .iter()
            .position(|item| item.id == record.id);
        let names = self
            .library
            .records
            .iter()
            .map(|item| item.name.clone())
            .collect();
        background.push(self.choice(
            "library",
            "Selected",
            names,
            selected,
            cx,
            |editor, index, cx| {
                if let Some(record) = editor.library.records.get(index) {
                    editor.select(Some(record.id), cx);
                }
            },
        ));
        background.push(Self::control_row("Name", self.name.clone()));
        background.push(
            div().child(shell::action(
                Self::background_button(
                    "background-image",
                    if record.photo {
                        "Change image…"
                    } else {
                        "Choose image…"
                    },
                    "icon-themes",
                    true,
                )
                .w_full(),
                "background-image",
                true,
                cx,
                |editor, window, cx| editor.import(window, cx),
            )),
        );
        background.push(
            div()
                .flex()
                .gap_2()
                .child(shell::dropdown_action(
                    Self::background_button(
                        "background-delete",
                        "Delete background",
                        "delete",
                        true,
                    )
                    .flex_1()
                    .min_w_0(),
                    "background-delete",
                    true,
                    false,
                    cx,
                    |editor, window, cx| {
                        editor.confirming_delete = true;
                        editor.open_popup(window, cx);
                    },
                ))
                .child(shell::action(
                    Self::background_button("background-add", "New background", "new-tab", true)
                        .flex_1()
                        .min_w_0(),
                    "background-add",
                    true,
                    cx,
                    |editor, _, cx| {
                        editor.library.enabled = true;
                        editor.add(cx);
                    },
                )),
        );
        let effects = std::iter::once("none".to_string())
            .chain(
                CATALOG
                    .effects
                    .keys()
                    .filter(|key| {
                        !matches!(
                            key.as_str(),
                            "waves"
                                | "smokeRing"
                                | "colorPanels"
                                | "spiral"
                                | "gemSmoke"
                                | "liquidMetal"
                                | "pulsingBorder"
                        )
                    })
                    .cloned(),
            )
            .collect::<Vec<_>>();
        let current = effects.iter().position(|effect| effect == &record.effect);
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
        let filter = self.choice(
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
        );
        let presets = CATALOG
            .effects
            .get(&record.effect)
            .map(|effect| vec![div().child(self.presets(effect, record.preset, cx))])
            .unwrap_or_default();
        let fade = record.fade;
        let slider = super::preferences::appearance::shared_slider(
            theme::glass::Control::percent("background-fade", "Fade", 0, 100),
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
        let fade_row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(slider.flex_1())
            .child(div().w(px(68.)).text_right().child(format!("{fade}%")));
        let mut layout = Vec::new();
        let mut colors = Vec::new();
        let mut filters = Vec::new();
        if let Some(params) = record.params.as_object() {
            for (key, value) in params {
                if key == "colorBack" && self.colors.contains_key(key) {
                    colors.insert(0, self.parameter(key, value, cx));
                    continue;
                }
                let section = match key.as_str() {
                    "image" => continue,
                    "speed" if !record.supports_motion() => continue,
                    "fit" | "scale" | "rotation" | "offsetX" | "offsetY" | "originX"
                    | "originY" | "worldWidth" | "worldHeight" | "aspectRatio" => &mut layout,
                    _ if value.is_array() || self.colors.contains_key(key) => &mut colors,
                    _ => &mut filters,
                };
                section.push(self.parameter(key, value, cx));
            }
        }
        rows.children(
            [
                ("Background", background),
                (
                    "Appearance",
                    vec![filter, Self::control_row("Fade", fade_row)],
                ),
                ("Presets", presets),
                ("Layout", layout),
                ("Colors", colors),
                ("Parameters", filters),
            ]
            .into_iter()
            .filter(|(_, rows)| !rows.is_empty())
            .enumerate()
            .map(|(index, (title, rows))| {
                Self::settings_section(title, rows).when(index > 0, |section| {
                    section
                        .mt_3()
                        .pt_3()
                        .border_t_1()
                        .border_color(theme::color("controls.divider"))
                })
            }),
        )
    }

    fn delete_dialog(&self, cx: &Context<Self>) -> Option<Div> {
        let record = self.library.active().filter(|_| self.confirming_delete)?;
        let title = translate("Delete background?");
        let dialog = div()
            .id("background-delete-dialog")
            .accessibility_id("background-delete-dialog")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
            .track_focus(&self.popup_focus)
            .tab_group()
            .on_key_down(cx.listener(Self::popup_key))
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(px(12.))
            .border_1()
            .border_color(theme::color("window.border"))
            .bg(theme::color("window.surface"))
            .when(theme::shadows(), |dialog| dialog.shadow_lg())
            .child(section_title(title))
            .child(div().truncate().child(record.name.clone()))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(shell::dropdown_action(
                        button("background-cancel", "Cancel", true),
                        "background-cancel",
                        true,
                        false,
                        cx,
                        Self::dismiss_popup,
                    ))
                    .child(shell::dropdown_action(
                        primary("background-confirm-delete", "Delete", true),
                        "background-confirm-delete",
                        true,
                        false,
                        cx,
                        |editor, window, cx| {
                            editor.dismiss_popup(window, cx);
                            if let Some(id) = editor.library.active {
                                editor.library.records.retain(|record| record.id != id);
                                #[cfg(windows)]
                                editor.changed_sources.push(id);
                                #[cfg(not(windows))]
                                let _ = fs::remove_file(editor.path.join(format!("{id}.png")));
                                #[cfg(not(windows))]
                                let _ = fs::remove_file(editor.path.join(format!("{id}.gif")));
                                if let Some(record) = editor.library.records.first() {
                                    editor.select(Some(record.id), cx);
                                } else {
                                    editor.library.enabled = false;
                                    editor.add(cx);
                                }
                            }
                        },
                    )),
            );
        Some(modal(dialog))
    }
}

fn sync_picker_theme(cx: &mut gpui::App) {
    let background = theme::color("window.background").into();
    let text = theme::color("window.text").into();
    let colors = &gpui_component::Theme::global(cx).colors;
    if colors.background == background
        && colors.foreground == text
        && colors.primary == theme::color("window.accent").into()
        && colors.popover == theme::color("window.surface").into()
    {
        return;
    }
    gpui_component::Theme::update(cx, |kit| {
        kit.colors.background = background;
        kit.colors.foreground = text;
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
}

impl Render for BackgroundEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance_expansion(window, cx);
        sync_picker_theme(cx);
        self.prepare_fields(window, cx);
        let compact = self.owner.upgrade().is_some_and(|owner| {
            owner.read(cx).pane_appearance.style == super::pane_appearance::Style::Compact
        });
        let panel_radius = px(if compact { 0. } else { 14. });
        let preview_radius = px(if compact { 0. } else { 8. });
        let picker_open = self.menu.is_some()
            || self.confirming_delete
            || self.colors.values().any(|field| field.read(cx).is_open());
        let image = self
            .preview
            .as_ref()
            .and_then(|player| player.image.borrow().clone())
            .or_else(|| self.image.clone());
        let show_live_preview = self
            .preview
            .as_ref()
            .is_some_and(|player| player.preview.is_some())
            && image.is_none()
            && !picker_open
            && !self.minimized;
        let (label, icon) = if self.minimized {
            ("Restore background editor", "chevron-right")
        } else {
            ("Minimize background editor", "chevron-down")
        };
        let collapse = shell::dropdown_action(
            div()
                .id("background-minimize")
                .role(Role::Button)
                .aria_label(translate(label))
                .aria_expanded(!self.minimized)
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_between()
                .pl_4()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(translate("Customize background")),
                )
                .child(
                    div()
                        .size(px(29.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme::color("window.mutedText"))
                        .child(crate::icons::inherited_glyph(icon).size(px(16.))),
                ),
            "background-minimize",
            true,
            false,
            cx,
            |editor, _, cx| editor.toggle_minimized(cx),
        );
        let close = shell::dropdown_action(
            div()
                .id("background-close")
                .role(Role::Button)
                .aria_label(translate("Close background editor"))
                .size(px(29.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .text_color(theme::color("window.mutedText"))
                .hover(|button| button.text_color(theme::color("window.text")))
                .child(crate::icons::inherited_glyph("close-tab").size(px(16.))),
            "background-close",
            !self.closing,
            false,
            cx,
            |editor, _, cx| editor.close(cx),
        );
        let header = div()
            .id("background-editor-header")
            .rounded_t(panel_radius)
            .when_else(
                self.minimized,
                |header| header.rounded_b(panel_radius),
                |header| {
                    header
                        .border_b_1()
                        .border_color(theme::color("controls.divider"))
                },
            )
            .hover(|header| header.bg(theme::color("window.text").opacity(0.08)))
            .w_full()
            .h(px(45.))
            .flex_none()
            .flex()
            .items_center()
            .pr_4()
            .child(collapse)
            .child(close);
        let panel = div()
            .id("background-editor")
            .accessibility_id("background-editor")
            .role(Role::Dialog)
            .aria_label("Customize background")
            .absolute()
            .bottom_0()
            .w_full()
            .h(relative(self.expansion))
            .min_h(px(45.))
            .flex()
            .flex_col()
            .rounded(panel_radius)
            .overflow_hidden()
            .occlude()
            .bg(theme::color("window.surface").alpha(1.))
            .text_color(theme::color("window.text"))
            .text_size(px(TEXT_SIZE))
            .when(theme::shadows(), |panel| panel.shadow_lg())
            .on_key_down(
                cx.listener(move |editor, event: &gpui::KeyDownEvent, window, cx| {
                    if editor.menu.is_some() || editor.confirming_delete {
                        editor.popup_key(event, window, cx);
                    } else if event.keystroke.key == "escape" {
                        if picker_open {
                            for state in editor.colors.values() {
                                state.update(cx, |picker, cx| picker.set_open(false, cx));
                            }
                        } else {
                            editor.close(cx);
                        }
                        cx.stop_propagation();
                    }
                }),
            )
            .child(header);
        if self.minimized && self.transition.is_none() {
            self.hide_preview();
            return panel;
        }
        let content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .mx_4()
                    .mt_3()
                    .aspect_ratio(2.)
                    .max_h(relative(0.35))
                    .flex_none()
                    .rounded(preview_radius)
                    .overflow_hidden()
                    .bg(theme::color("controls.insetInput"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(self.preview.clone(), |slot, preview| {
                        slot.child(
                            canvas(
                                |bounds, _, _| bounds,
                                move |bounds, _, window, _| {
                                    if let Some(preview) = &preview.preview {
                                        preview.position(
                                            window,
                                            bounds,
                                            show_live_preview,
                                            preview_radius,
                                        );
                                    }
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                    })
                    .when_some(image.clone(), |slot, image| {
                        slot.child(Background::image_layer(image, preview_radius.into()))
                    })
                    .when(image.is_none() && !show_live_preview, |slot| {
                        slot.text_color(theme::color("window.mutedText"))
                            .child(translate("Choose an image or a generated background"))
                    }),
            )
            .child(
                scrollbar::with_scrollbar(
                    "background-scroll",
                    &self.scroll,
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .child(
                            self.settings(cx)
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll),
                        )
                        .child(shell::header_fade(theme::color("window.surface").alpha(1.))),
                )
                .flex_1()
                .min_h_0(),
            );
        let can_reset = !self.closing
            && self
                .library
                .active()
                .is_some_and(|record| record.effect != "none");
        panel
            .child(content)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .flex_none()
                    .when_some(self.notice.clone(), |footer, notice| {
                        footer.child(hint_above(
                            div()
                                .id("background-notice")
                                .accessibility_id("background-notice")
                                .role(Role::Label)
                                .aria_label(notice.clone())
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme::color("window.danger"))
                                .child(notice.clone()),
                            notice.into(),
                        ))
                    })
                    .child(shell::action(
                        button("background-reset", "Reset to Default", can_reset),
                        "background-reset",
                        can_reset,
                        cx,
                        |editor, _, cx| {
                            if let Some(record) = editor.library.active() {
                                editor.set_effect(record.effect.clone(), record.preset, cx);
                            }
                        },
                    ))
                    .child(shell::action(
                        primary("background-done", "Done", !self.closing),
                        "background-done",
                        !self.closing,
                        cx,
                        |editor, _, cx| editor.close(cx),
                    )),
            )
            .children(self.delete_dialog(cx))
    }
}

#[cfg(all(test, windows))]
#[test]
fn windows_background_failed_draw_then_switch_and_disable() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("library.json");
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let record = |id| json!({"id":id,"name":"test","photo":false,"effect":"none","preset":0,"params":{},"fade":100});
    fs::write(
        &file,
        json!({"enabled":true,"active":first,"records":[record(first),record(second)]}).to_string(),
    )
    .unwrap();
    let mut library = Library::load(dir.path());
    let published = library.clone();
    let replacement = Uuid::new_v4();
    let source = dir.path().join(format!("{first}.png"));
    let staged = dir.path().join(format!("{replacement}.png"));
    fs::write(&source, b"original").unwrap();
    fs::write(&staged, b"replacement").unwrap();
    library.records[0].effect = "invalid".into();
    library.records[0].id = replacement;
    library.restore_saved(&published);
    library.prune_sources(dir.path(), &mut vec![first, replacement]);
    assert_eq!(fs::read(&source).unwrap(), b"original");
    assert!(!staged.exists());
    library.active = Some(second);
    library.enabled = false;
    fs::write(file, serde_json::to_vec(&library).unwrap()).unwrap();
    let saved = Library::load(dir.path());
    assert_eq!(saved.records[0].effect, "none");
    assert_eq!(saved.active, Some(second));
    assert!(!saved.enabled);
}

#[cfg(test)]
#[test]
fn windows_background_library_failure_restores_frame() {
    for (original, next) in [
        (Some(&b"old"[..]), &b"new"[..]),
        (Some(&b"old"[..]), &b""[..]),
        (None, &b"new"[..]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let frame = path.join("active.png");
        if let Some(bytes) = original {
            fs::write(&frame, bytes).unwrap();
        }
        fs::create_dir(path.join("library.json")).unwrap();
        let library = Library {
            enabled: true,
            ..Library::default()
        };
        assert!(library.save_frame(path, next).is_err());
        assert_eq!(fs::read(&frame).ok().as_deref(), original);
        assert_eq!(
            fs::read_dir(path).unwrap().count(),
            1 + usize::from(original.is_some())
        );

        fs::remove_dir(path.join("library.json")).unwrap();
        library.save_frame(path, next).unwrap();
        assert!(Library::load(path).enabled);
        assert_eq!(
            fs::read(frame).ok().as_deref(),
            (!next.is_empty()).then_some(next)
        );
        assert_eq!(
            fs::read_dir(path).unwrap().count(),
            1 + usize::from(!next.is_empty())
        );
    }
}
