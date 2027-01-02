use base64::{Engine, engine::general_purpose::STANDARD};
use gpui::{Bounds, Pixels, Window};
use image::{ImageEncoder, codecs::png::PngEncoder};
use serde_json::{Value, json};
use std::io;

use std::sync::{Arc, Mutex};
#[derive(Default)]
struct Pending {
    settings: Option<Value>,
    tick: Option<Value>,
}
impl Pending {
    fn push(&mut self, mut request: Value) {
        if request.get("params").is_some() {
            if request.get("source").is_none()
                && let Some(source) = self.settings.as_mut().and_then(|old| old.get_mut("source"))
            {
                request["source"] = source.take();
            }
            self.settings = Some(request);
            self.tick = None;
        } else if self
            .settings
            .as_ref()
            .is_none_or(|settings| settings["id"] == request["id"])
        {
            self.tick = Some(request);
        }
    }
    fn pop(&mut self) -> Option<Value> {
        self.settings.take().or_else(|| self.tick.take())
    }
}

pub struct PaperPreview {
    worker: std::thread::Thread,
    signal: async_channel::Sender<()>,
    queue: Arc<Mutex<Pending>>,
}
impl Drop for PaperPreview {
    fn drop(&mut self) {
        self.signal.close();
        self.worker.unpark();
    }
}
impl PaperPreview {
    pub fn new(html: &str, output: async_channel::Sender<String>) -> io::Result<Self> {
        let (signal, rx) = async_channel::bounded(1);
        let queue = Arc::new(Mutex::new(Pending::default()));
        let pending = queue.clone();
        let html = html.to_owned();
        let worker = std::thread::Builder::new()
            .name("Sheep background".into())
            .spawn(move || run(html, pending, rx, output))?;
        Ok(Self {
            signal,
            queue,
            worker: worker.thread().clone(),
        })
    }
    pub fn draw(&self, request: &Value) {
        self.queue.lock().unwrap().push(request.clone());
        let _ = self.signal.try_send(());
        self.worker.unpark();
    }
    pub fn position(&self, _: &Window, _: Bounds<Pixels>, _: bool, _: Pixels) {}
    pub fn hide(&self) {}
}
fn run(
    html: String,
    pending: Arc<Mutex<Pending>>,
    rx: async_channel::Receiver<()>,
    output: async_channel::Sender<String>,
) {
    let mut params = Value::Null;
    let mut native = false;
    let mut source = Value::Null;
    let mut photo = None;
    let mut renderer: Option<super::shaders::Renderer> = None;
    while !rx.is_closed() {
        let next = pending.lock().unwrap().pop();
        let Some(mut request) = next else {
            if let Some(web) = &renderer {
                web.idle();
                std::thread::park_timeout(std::time::Duration::from_millis(200));
            } else if rx.recv_blocking().is_err() {
                break;
            }
            continue;
        };
        if let Some(settings) = request.get("params") {
            params = settings.clone();
            native = request["effect"] == "driftingColors";
        }
        if let Some(image) = request.get("source") {
            source = image.clone();
        }
        let result = if native {
            renderer = None;
            if let Some(image) = request.get("gifFrame").or_else(|| request.get("source")) {
                photo = decode_photo(image);
            }
            render_photo(&params, &request, photo.as_ref()).to_string()
        } else {
            if renderer.is_none() {
                renderer = super::shaders::Renderer::start(&html, &rx);
                request["source"] = source.clone();
            }
            match renderer.as_ref().and_then(|web| web.draw(&request, &rx)) {
                Some(frame) => frame,
                None => {
                    renderer = None;
                    json!({"id":request["id"],"frame":"","error":"Couldn’t render the background with WebView2. Try Drifting Colors."}).to_string()
                }
            }
        };
        if output.send_blocking(result).is_err() {
            break;
        }
    }
}
fn decode_photo(value: &Value) -> Option<image::RgbaImage> {
    let data = value.as_str()?.strip_prefix("data:image/png;base64,")?;
    let bytes = STANDARD.decode(data).ok()?;
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
    Some(
        image
            .resize_to_fill(640, 360, image::imageops::FilterType::Triangle)
            .into_rgba8(),
    )
}

#[test]
fn windows_background_coalesces_slider_changes() {
    let mut queue = Pending::default();
    queue.push(json!({"id":1,"params":{},"source":"first"}));
    queue.push(json!({"id":2,"params":{}}));
    queue.push(json!({"id":1,"elapsed":1}));
    assert_eq!(queue.pop().unwrap()["source"], "first");
    assert!(queue.pop().is_none());
    queue.push(json!({"id":3,"params":{},"source":null}));
    queue.push(json!({"id":4,"params":{}}));
    queue.push(json!({"id":4,"elapsed":1}));
    queue.push(json!({"id":4,"elapsed":2}));
    assert_eq!(queue.pop().unwrap().get("source"), Some(&Value::Null));
    assert_eq!(queue.pop().unwrap()["elapsed"], 2);
}
#[cfg(test)]
fn render(params: &Value, request: &Value) -> Value {
    render_photo(params, request, None)
}

fn render_photo(params: &Value, request: &Value, photo: Option<&image::RgbaImage>) -> Value {
    let id = &request["id"];
    let Some(colors) = params["colors"].as_array() else {
        return json!({"id":id,"error":"Unsupported background","frame":""});
    };
    let palette: Vec<_> = colors
        .iter()
        .filter_map(|v| {
            let rgb = v.as_str()?.strip_prefix('#')?.get(..6)?;
            let [_, r, g, b] = u32::from_str_radix(rgb, 16).ok()?.to_be_bytes();
            Some([r, g, b])
        })
        .collect();
    if palette.len() < 2 {
        return json!({"id":id,"error":"Choose at least two colors","frame":""});
    }
    let elapsed = request["elapsed"].as_f64();
    let phase = (elapsed.unwrap_or(0.) * params["speed"].as_f64().unwrap_or(1.) * 0.00045) as f32;
    let (w, h) = if elapsed.is_some() {
        (256, 144)
    } else {
        (640, 360)
    };
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let v = y as f32 / h as f32;
        let wave = (v * 4. + phase).sin() * 0.22;
        for x in 0..w {
            let u = x as f32 / w as f32;
            let t = ((u + wave) * 3. + v * 1.7 - phase * 0.7).cos() * 0.5 + 0.5;
            let pos = t * (palette.len() - 1) as f32;
            let a = (pos as usize).min(palette.len() - 2);
            for c in 0..3 {
                let first = palette[a][c] as f32;
                rgba.push((first + (palette[a + 1][c] as f32 - first) * (pos - a as f32)) as u8);
            }
            rgba.push(255);
        }
    }
    if let Some(photo) = photo {
        for (index, pixel) in rgba.chunks_exact_mut(4).enumerate() {
            let source = photo.get_pixel(
                ((index % w) * 640 / w) as u32,
                ((index / w) * 360 / h) as u32,
            );
            let blend = source[3] as f32 / 255. * 0.65;
            for c in 0..3 {
                pixel[c] = (source[c] as f32 * blend + pixel[c] as f32 * (1. - blend)) as u8;
            }
        }
    }
    if elapsed.is_some() {
        json!({"id":id,"error":"","width":w,"height":h,"frame":STANDARD.encode(rgba)})
    } else {
        let mut png = Vec::new();
        if PngEncoder::new(&mut png)
            .write_image(&rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8)
            .is_err()
        {
            return json!({"id":id,"error":"Background encoding failed","frame":""});
        }
        json!({"id":id,"error":"","frame":format!("data:image/png;base64,{}",STANDARD.encode(png))})
    }
}

#[test]
fn windows_background_motion_and_snapshot() {
    let mut p = json!({"colors":["#003366","#fedcba"],"speed":1});
    let frame = |p: &Value, t: u32| render(p, &json!({"id":4,"elapsed":t}));
    assert!(frame(&p, 0)["frame"] != frame(&p, 1000)["frame"]);
    p["speed"] = json!(0);
    assert!(frame(&p, 0) == frame(&p, 1000));
    let snapshot = render(&p, &json!({"id":5}));
    let encoded = snapshot["frame"]
        .as_str()
        .unwrap()
        .strip_prefix("data:image/png;base64,")
        .unwrap();
    assert!(image::load_from_memory(&STANDARD.decode(encoded).unwrap()).is_ok());
}

#[cfg(test)]
#[test]
#[ignore = "Requires an interactive Windows desktop with WebView2"]
fn windows_webview_render() {
    let html = include_str!("../../background/editor.html")
        .replace(
            "/*VENDOR*/",
            include_str!("../../background/vendor/paper.js"),
        )
        .replace("/*EDITOR*/", include_str!("../../background/editor.js"));
    let (send, receive) = async_channel::unbounded();
    let preview = PaperPreview::new(&html, send).unwrap();
    let catalog: Value =
        serde_json::from_str(include_str!("../../background/catalog.json")).unwrap();
    let params = &catalog["effects"]["meshGradient"]["presets"][0]["params"];
    assert!(params.is_object());
    preview.draw(&json!({"id":1,"effect":"meshGradient","params":params,"source":null}));
    let result: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert_eq!(result["error"], "");
    assert!(
        result["frame"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    let snapshot = result["frame"].clone();
    preview.draw(&json!({"id":1,"elapsed":500}));
    let result: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert_eq!(result["error"], "");
    assert!(result["width"].as_u64().unwrap() > 0);
    preview.draw(&json!({"id":7,"effect":"missingEffect","params":{},"source":null}));
    let failed: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert_eq!(failed["id"], 7);
    assert!(!failed["error"].as_str().unwrap().is_empty());
    let mut params = catalog["effects"]["imageDithering"]["presets"][0]["params"].clone();
    params["size"] = json!(1.5);
    preview.draw(&json!({"id":2,"effect":"imageDithering","params":params,"source":snapshot,"imageFilter":true}));
    let result: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert_eq!(result["error"], "");
    assert!(
        result["frame"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    assert!(result["frame"] != snapshot);
    params["size"] = json!(2.5);
    preview.draw(&json!({"id":3,"effect":"imageDithering","params":params,"imageFilter":true}));
    let updated: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert_eq!(updated["error"], "");
    assert!(updated["frame"] != result["frame"]);
    preview.draw(&json!({"id":4,"effect":"driftingColors","source":null,"params":{"colors":["#000000","#112233"]}}));
    let native: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert_eq!(native["error"], "");
    assert_eq!(native["id"], 4);
    preview.draw(&json!({"id":5,"effect":"missingEffect","params":{},"source":null}));
    let failed: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert!(!failed["error"].as_str().unwrap().is_empty());
    preview.draw(&json!({"id":6,"effect":"driftingColors","source":null,"params":{"colors":["#000000","#112233"],"speed":1}}));
    let restored: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
    assert_eq!(restored["error"], "");
    let mut frames = Vec::new();
    for elapsed in [250, 1250] {
        preview.draw(&json!({"id":6,"elapsed":elapsed}));
        let frame: Value = serde_json::from_str(&receive.recv_blocking().unwrap()).unwrap();
        assert_eq!(frame["id"], 6);
        assert!(frame["width"].as_u64().unwrap() > 0);
        frames.push(frame["frame"].clone());
    }
    assert!(frames[0] != frames[1]);
}
