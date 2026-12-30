import * as shaders from "@paper-design/shaders-react";
import { choices } from "./choices.mjs";
import { writeFileSync } from "node:fs";

const effects = {};
for (const name of Object.keys(shaders).filter(key => key.endsWith("Presets")).sort()) {
  const effect = name.slice(0, -7);
  effects[effect] = {
    presets: shaders[name],
    maxColors: shaders[effect + "Meta"]?.maxColorCount ?? 8,
  };
}
effects.imageDithering.presets[0].params.originalColors = true;
const options = Object.fromEntries(Object.entries(choices).map(([key, values]) => [key, Object.keys(values)]));
writeFileSync("catalog.json", JSON.stringify({ effects, options }, null, 2) + "\n");
