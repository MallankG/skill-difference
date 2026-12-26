// Bundles the page into dist/. The same input always gives the same bytes, so
// the result can be committed and checked.
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { gzipSync } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import tailwind from "@tailwindcss/postcss";
import * as esbuild from "esbuild";
import postcss from "postcss";

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, "dist");
const watch = process.argv.includes("--watch");

// Tailwind writes only the classes that the source uses.
const css = {
  name: "css",
  setup(build) {
    build.onLoad({ filter: /\.css$/ }, async ({ path }) => {
      const result = await postcss([tailwind({ optimize: false })]).process(readFileSync(path, "utf8"), { from: path, map: false });
      const watchDirs = result.messages.filter((note) => note.type === "dir-dependency").map((note) => note.dir);
      return { contents: result.css, loader: "css", watchDirs };
    });
  },
};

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
  define: { "process.env.NODE_ENV": watch ? '"development"' : '"production"' },
  external: ["*.woff2"],
  plugins: [css],
  charset: "utf8",
  // The licences are in LICENSES.txt.
  legalComments: "none",
  metafile: true,
  logLevel: "info",
};

/** The licence texts of every package whose code is in the page. */
function licences(metafile) {
  const folders = new Set(["node_modules/tailwindcss", "node_modules/tw-animate-css"]);
  for (const { inputs } of Object.values(metafile.outputs)) {
    for (const [path, { bytesInOutput }] of Object.entries(inputs)) {
      const folder = /^.*node_modules\/(?:@[^/]+\/)?[^/]+/.exec(path)?.[0];
      if (folder && bytesInOutput > 0) folders.add(folder);
    }
  }
  const parts = [...folders].sort().map((folder) => {
    const { name, version, license } = JSON.parse(readFileSync(join(root, folder, "package.json"), "utf8"));
    const file = readdirSync(join(root, folder)).find((entry) => /^licen[cs]e/i.test(entry));
    if (!file) throw new Error(`${name} comes without a licence text.`);
    return [`${name} ${version}`, license, readFileSync(join(root, folder, file), "utf8")];
  });
  parts.push(["Geist and Geist Mono", "OFL-1.1", readFileSync(join(root, "src/css/fonts/OFL.txt"), "utf8")]);
  const line = "=".repeat(80);
  return `The page of Skill Difference contains these packages.\n${parts
    .map(([name, licence, text]) => `\n${line}\n${name}\nLicence: ${licence}\n\n${text.replaceAll("\r", "").trim()}\n`)
    .join("")}`;
}

mkdirSync(dist, { recursive: true });
for (const name of readdirSync(dist)) rmSync(join(dist, name), { recursive: true });
copyFileSync(join(root, "src/index.html"), join(dist, "index.html"));
for (const font of ["geist.woff2", "geist-mono.woff2"]) copyFileSync(join(root, "src/css/fonts", font), join(dist, font));

if (watch) {
  const context = await esbuild.context(options);
  await context.watch();
  await import("./mock/server.mjs");
} else {
  const { metafile } = await esbuild.build(options);
  writeFileSync(join(dist, "LICENSES.txt"), licences(metafile));
  for (const name of readdirSync(dist).sort()) {
    const file = join(dist, name);
    console.log(name, statSync(file).size, "bytes,", gzipSync(readFileSync(file)).length, "gzipped");
  }
}
