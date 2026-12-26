// Bundles the page into dist/. The same input always gives the same bytes, so
// the result can be committed and checked.
import { copyFileSync, mkdirSync, readdirSync, rmSync, statSync } from "node:fs";
import { gzipSync } from "node:zlib";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import * as esbuild from "esbuild";

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, "dist");
const watch = process.argv.includes("--watch");

const options = {
  absWorkingDir: root,
  entryPoints: { app: "src/main.tsx" },
  outdir: "dist",
  bundle: true,
  format: "iife",
  target: ["es2022", "safari16.4"],
  minify: !watch,
  sourcemap: watch ? "inline" : false,
  jsx: "automatic",
  jsxImportSource: "preact",
  charset: "utf8",
  legalComments: "none",
  logLevel: "info",
};

mkdirSync(dist, { recursive: true });
for (const name of readdirSync(dist)) rmSync(join(dist, name), { recursive: true });
copyFileSync(join(root, "src/index.html"), join(dist, "index.html"));

if (watch) {
  const context = await esbuild.context(options);
  await context.watch();
  await import("./mock/server.mjs");
} else {
  await esbuild.build(options);
  for (const name of readdirSync(dist).sort()) {
    const file = join(dist, name);
    console.log(name, statSync(file).size, "bytes,", gzipSync(readFileSync(file)).length, "gzipped");
  }
}
