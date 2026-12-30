import * as shaders from "@paper-design/shaders-react";
import { toProcessedHeatmap, toProcessedGemSmoke, toProcessedLiquidMetal } from "@paper-design/shaders";
import { createElement, Suspense } from "react";
import { createRoot } from "react-dom/client";

const processors = {
  heatmap: toProcessedHeatmap,
  gemSmoke: toProcessedGemSmoke,
  liquidMetal: toProcessedLiquidMetal,
};
window.paper = { shaders, processors, createElement, createRoot, Suspense };
