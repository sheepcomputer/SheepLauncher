import { build } from "esbuild";
import { writeFileSync } from "node:fs";

const { outputFiles } = await build({
  entryPoints: ["vendor-entry.js"],
  bundle: true,
  minify: true,
  legalComments: "none",
  write: false,
});

const bundle = outputFiles[0].text
  .replace(/(^|[ \t;])\/\/[^\n]*$/gm, "$1")
  .replaceAll("://", ":\\/\\/")
  .replace(/[ \t]+$/gm, "");
writeFileSync("vendor/paper.js", bundle);
