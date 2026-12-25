"use strict";
const { shaders, createRoot, createElement, Suspense } = window.paper;
const picture = document.getElementById("picture");
const root = createRoot(picture);
const photo = document.getElementById("photo");
const overlayOpacity = 0.35;
let photoReady;
const probe = document.createElement("canvas").getContext("webgl2", { preserveDrawingBuffer: true });
const webgl = Boolean(probe);
probe?.getExtension("WEBGL_lose_context")?.loseContext();
let timer;
let image;
let current;

function publish(id, frame, error = "") {
  window.webkit.messageHandlers.background.postMessage(JSON.stringify({ id, frame, error }));
}

// Render the entire source at its own aspect ratio. Only the preview and
// the final GPUI pane crop the result, each to its own visible bounds.
function sizeSurface() {
  const width = image ? photo.naturalWidth : window.innerWidth;
  const height = image ? photo.naturalHeight : window.innerHeight;
  const scale = Math.max(window.innerWidth / width, window.innerHeight / height);
  picture.style.width = width + "px";
  picture.style.height = height + "px";
  picture.style.transform = "translate(-50%, -50%) scale(" + scale + ")";
  return width / height;
}

function composite(canvas) {
  const output = document.createElement("canvas");
  output.width = canvas.width;
  output.height = canvas.height;
  const ctx = output.getContext("2d");
  ctx.drawImage(photo, 0, 0, output.width, output.height);
  ctx.globalAlpha = overlayOpacity;
  ctx.drawImage(canvas, 0, 0);
  return output;
}

let latestId;
window.drawBackground = async ({ id, effect, params, source, imageFilter }) => {
  clearTimeout(timer);
  latestId = id;
  if (source !== undefined) {
    image = source;
    if (image) {
      photo.src = image;
      photoReady = photo.decode();
    } else {
      photo.removeAttribute("src");
      photoReady = null;
    }
  }
  const overlay = Boolean(image && !imageFilter);
  photo.hidden = !overlay;
  picture.style.opacity = overlay ? String(overlayOpacity) : "1";
  if (image) {
    try {
      await photoReady;
    } catch {
      if (id === latestId) publish(id, image, "Couldn’t load the background image.");
      return;
    }
    if (id !== latestId) return;
  }
  const aspect = sizeSurface();
  if (!webgl) {
    publish(id, image || "", "WebGL is unavailable.");
    return;
  }
  const Shader = shaders[effect[0].toUpperCase() + effect.slice(1)];
  if (!Shader) {
    publish(id, image || "", "This filter is unavailable.");
    return;
  }
  if (source !== undefined || current?.effect !== effect) current = { effect, key: id };
  const processed = ["heatmap", "gemSmoke", "liquidMetal"].includes(effect);
  const shader = createElement(Shader, {
    ...params, key: current.key, image: image || undefined,
    ...(processed ? { suspendWhenProcessingImage: true } : {}),
    speed: 0, width: "100%", height: "100%", minPixelRatio: 1, maxPixelCount: 1920 * 1200,
    webGlContextAttributes: { preserveDrawingBuffer: true, antialias: false, depth: false },
  });
  root.render(createElement(Suspense, { key: current.key, fallback: null }, shader));
  const started = performance.now();
  const capture = () => {
    const canvas = picture.querySelector("canvas");
    // A new HTML canvas starts at 300 × 150. Paper sizes it asynchronously
    // and uploads the source texture after the image has decoded.
    if (!canvas || !canvas.height || !canvas.width ||
        Math.abs(canvas.width - aspect * canvas.height) > Math.max(1, aspect)) {
      if (performance.now() - started < 4000) {
        timer = setTimeout(capture, 70);
        return;
      }
      publish(id, image || "", "Couldn’t render this filter.");
      return;
    }
    try {
      const gl = canvas.getContext("webgl2");
      const sample = new Uint8Array(4);
      gl.readPixels(Math.floor(canvas.width / 2), Math.floor(canvas.height / 2),
                    1, 1, gl.RGBA, gl.UNSIGNED_BYTE, sample);
      if (!sample[3] && performance.now() - started < 4000) {
        timer = setTimeout(capture, 70);
        return;
      }
      const output = overlay ? composite(canvas) : canvas;
      publish(id, output.toDataURL("image/png"));
    } catch (error) {
      publish(id, image || "", error.message);
    }
  };
  timer = setTimeout(capture, 100);
};
