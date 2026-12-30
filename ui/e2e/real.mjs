// The real program with a made-up home folder, used through the real page.
// Looks at the files on disk after each step.
//
//   cargo build && node e2e/real.mjs
//   PROGRAM=/path/to/skill-difference picks the program.
//   OUT=/some/folder takes pictures.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, lstatSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { choose, LANGUAGES, open } from "./browser.mjs";
import { makeHome } from "./real-home.mjs";

const program = process.env.PROGRAM ?? fileURLToPath(new URL("../../target/debug/skill-difference", import.meta.url));
const out = process.env.OUT;
if (out) mkdirSync(out, { recursive: true });
const home = makeHome();
const at = (path) => join(home, path);
const text = (path) => readFileSync(at(path), "utf8");
const isLink = (path) => lstatSync(at(path)).isSymbolicLink();

// A proxy that is not there, so that nothing reaches the network.
const dead = "http://127.0.0.1:9";
const server = spawn(program, ["--home", home, "--no-open", "--json"], {
  env: { ...process.env, HOME: home, HTTPS_PROXY: dead, https_proxy: dead, ALL_PROXY: dead, NO_PROXY: "", no_proxy: "" },
  stdio: ["ignore", "pipe", "inherit"],
});
const stopped = new Promise((done) => server.once("exit", done));
process.env.BASE_URL = await new Promise((done, fail) => {
  server.stdout.once("data", (line) => done(JSON.parse(String(line)).address));
  server.once("error", fail);
  server.once("exit", () => fail(new Error("The program did not start.")));
});

const app = await open();
const page = await app.newPage();
page.setDefaultTimeout(8000);
let passed = 0;
let failed = 0;

async function step(name, run) {
  try {
    await run();
    assert.deepEqual(app.problems.splice(0), [], "errors in the console");
    passed += 1;
    console.log(`ok    ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL  ${name}\n${String(error.stack ?? error).split("\n").slice(0, 14).join("\n")}`);
    if (out) await page.screenshot({ path: join(out, `fail-${failed}.png`) });
    await page.reload();
    await page.waitForTimeout(500);
  }
}

const picture = async (name) => {
  if (out) await page.screenshot({ path: join(out, `${name}.png`) });
};
const go = async (hash) => {
  await page.evaluate((next) => (location.hash = `#/${next}`), hash);
  await page.waitForFunction(() => !document.querySelector("main .loading"));
};
const button = (name) => page.getByRole("button", { name, exact: true });
const toast = (words) => page.locator(".toast", { hasText: words }).last().waitFor();
const row = (name) => page.locator(".row", { has: page.locator("strong", { hasText: new RegExp(`^${name}$`) }) });
const undo = async () => {
  await page.locator(".toast").last().getByRole("button", { name: "Undo" }).click();
  await toast("Undone");
};
const search = async (words) => {
  await go("skills");
  await page.locator("#skill-search").fill(words);
};
const dialog = page.getByRole("dialog");
const question = page.getByRole("alertdialog");

await page.goto(app.address);

await step("logs are read only after a yes", async () => {
  await page.getByText("Count how often you use each skill?").waitFor();
  const before = JSON.parse(await cli("list"));
  assert.ok(before.skills.every((skill) => skill.usage.quality === "none" && skill.usage.runs === 0));
  await button("Yes, count uses").click();
  await page.getByText("Count how often you use each skill?").waitFor({ state: "detached" });
});

await step("the list shows every skill", async () => {
  await page.waitForSelector(".row");
  const list = JSON.parse(await cli("list"));
  assert.ok(list.skills.length >= 45, `${list.skills.length} skills`);
  const working = list.skills.filter((skill) => !skill.problems.some((problem) => problem.kind === "broken_link"));
  await page.getByText(`${working.length} skills`).first().waitFor();
  await picture("list");
});

await step("search", async () => {
  // The counts from the logs arrive after the list.
  await search("pdf");
  await row("pdf").first().filter({ hasText: "15" }).waitFor();
  await search("code review");
  await row("code-review").waitFor();
  assert.equal(await row("slides").count(), 0);
  await page.locator("#skill-search").fill("");
});

await step("a skill moves to the library and to a second agent", async () => {
  await search("api-review");
  await row("api-review").click();
  await page.getByRole("switch", { name: "Use in Codex" }).click();
  await toast("Added api-review to 1 agent");
  assert.ok(existsSync(at(".skill-difference/library/api-review/scripts/check.py")));
  assert.ok(isLink(".codex/skills/api-review") && isLink(".claude/skills/api-review"));
  await picture("detail");
});

await step("edit a file, and restore the version before", async () => {
  const before = text(".codex/skills/api-review/SKILL.md");
  await go("skills/lib%3Aapi-review/files/SKILL.md");
  await button("Edit").click();
  await page.locator("textarea.editor").fill(`${before}\nOne more line.\n`);
  await button("Save").click();
  await toast("Saved SKILL.md");
  assert.ok(text(".codex/skills/api-review/SKILL.md").includes("One more line."));
  await go("skills/lib%3Aapi-review/versions");
  await picture("versions");
  await button("Restore").last().click();
  await toast("Restored the version");
  assert.equal(text(".codex/skills/api-review/SKILL.md"), before);
});

await step("switch off, and undo", async () => {
  await go("skills/lib%3Aapi-review");
  await button("Skill actions").click();
  await page.getByRole("menuitem", { name: "Switch off" }).click();
  await toast("Switched off api-review");
  assert.ok(!existsSync(at(".codex/skills/api-review")));
  await undo();
  assert.ok(existsSync(at(".codex/skills/api-review/SKILL.md")));
});

await step("a skill outside the library: delete, and undo", async () => {
  const before = text(".gemini/skills/charts/SKILL.md");
  await search("house-style");
  const [place] = JSON.parse(await cli("list")).skills.filter((skill) => skill.name === "house-style").map((skill) => skill.path);
  await row("house-style").focus();
  await page.keyboard.press("Delete");
  await toast("Moved house-style to the trash");
  assert.ok(!existsSync(place));
  await undo();
  assert.ok(existsSync(join(place, "SKILL.md")));
  assert.equal(text(".gemini/skills/charts/SKILL.md"), before);
});

await step("an edited copy is marked, and asked about before it goes", async () => {
  await cli("add", "api-review", "--agent", "gemini-cli", "--copy");
  await cli("tags", "add", "mine", "api-review");
  const { writeFileSync } = await import("node:fs");
  writeFileSync(at(".gemini/skills/api-review/SKILL.md"), "my own words");
  await page.reload();
  await search("api-review");
  await row("api-review").locator(".mark.edited").waitFor();
  await picture("edited");
  await row("api-review").click();
  await page.getByRole("switch", { name: "Use in Gemini CLI" }).click();
  await question.filter({ hasText: "Some files were edited" }).waitFor();
  await picture("question");
  assert.equal(text(".gemini/skills/api-review/SKILL.md"), "my own words");
  await question.locator("footer button").last().click();
  await toast("Removed api-review from Gemini CLI");
  assert.ok(!existsSync(at(".gemini/skills/api-review")));
  await undo();
  assert.equal(text(".gemini/skills/api-review/SKILL.md"), "my own words");
});

await step("install from a folder, with risks shown first", async () => {
  await go("install");
  await page.getByRole("textbox").first().fill("~/downloads/new-skills");
  await page.keyboard.press("Enter");
  await page.locator(".preview-item").first().waitFor();
  await picture("install");
  for (const name of ["first-new", "second-new"]) {
    const box = page.locator(".preview-item", { hasText: name }).locator(".check [role=checkbox]").first();
    if (!(await box.isChecked())) await box.check();
  }
  await page.locator(".picker").getByLabel("Claude Code").check();
  await page.getByRole("button", { name: "Install 2 skills" }).click();
  await question.getByRole("checkbox").check();
  await question.locator("footer button").last().click();
  await toast("Installed 2 skills");
  assert.ok(existsSync(at(".claude/skills/first-new/SKILL.md")) && existsSync(at(".claude/skills/second-new/setup.sh")));
});

await step("install from a zip file", async () => {
  await go("install");
  await page.getByRole("textbox").first().fill("~/downloads/packed.zip");
  await page.keyboard.press("Enter");
  await page.locator(".preview-item", { hasText: "packed" }).waitFor();
  await page.getByRole("button", { name: "Install 1 skill" }).click();
  await toast("Installed packed");
  assert.ok(text(".skill-difference/library/packed/SKILL.md").includes("From an archive."));
});

await step("duplicates: keep one, and undo", async () => {
  await go("cleanup/duplicates");
  await page.locator(".group-head", { hasText: "charts" }).waitFor();
  await picture("duplicates");
  await page.locator(".group-head", { hasText: "pdf" }).click();
  await button("Keep this one").first().click();
  await toast("Kept one pdf");
  await undo();
  assert.ok(existsSync(at(".claude/skills/pdf/SKILL.md")) && existsSync(at(".codex/skills/pdf/SKILL.md")));
});

await step("unused skills come from the logs", async () => {
  await go("cleanup/unused");
  // Claude Code deletes logs after 30 days, so nobody can know about 90.
  await page.getByText("Your logs cover only 30 days, not 90.").waitFor();
  assert.equal(await page.getByLabel("Select brainstorming").count(), 0);
  await choose(page.locator("main").getByRole("combobox"), /^30/);
  await page.getByLabel("Select brainstorming").waitFor();
  assert.equal(await page.getByLabel("Select pdf").count(), 0);
  await picture("unused");
  await go("cleanup/problems");
  await page.getByText("Broken links").first().waitFor();
  await picture("problems");
});

await step("usage", async () => {
  await go("usage");
  await page.getByText("code-review").first().waitFor();
  await picture("usage");
});

await step("a preset goes to an agent and back", async () => {
  await go("presets");
  await button("New preset").first().click();
  await dialog.getByLabel("Name").fill("Writing");
  await dialog.getByLabel("packed").check();
  await dialog.getByLabel("first-new").check();
  await dialog.getByRole("button", { name: "Save with 2 skills" }).click();
  await dialog.waitFor({ state: "detached" });
  await button("Add to agents").click();
  for (const box of await dialog.locator(".picker-agents [role=checkbox]").all()) if (await box.isChecked()) await box.uncheck();
  await dialog.getByLabel("OpenCode").check();
  await dialog.getByRole("button", { name: "Add to 1 agent" }).click();
  await toast("Added");
  assert.ok(existsSync(at(".config/opencode/skills/packed/SKILL.md")));
  await picture("presets");
});

await step("projects: find, add and copy to the library", async () => {
  await go("projects");
  await button("Find projects").first().click();
  await dialog.getByLabel("Look in").fill("~/code");
  await dialog.getByRole("button", { name: "Look for projects" }).click();
  await dialog.getByRole("button", { name: "Add 2 projects" }).click();
  await toast("Added 2 projects");
  await button("Copy to library").first().click();
  await toast("to your library");
  await page.getByText("Same as in your library").first().waitFor();
  await picture("projects");
});

await step("MCP: save, switch, remove and undo", async () => {
  await go("mcp");
  await button("Add a server to Claude Code").click();
  await dialog.getByLabel("Name").fill("files");
  await dialog.getByLabel("Command", { exact: true }).last().fill("npx");
  await dialog.getByRole("button", { name: "Save" }).click();
  await toast("Saved files");
  assert.equal(JSON.parse(text(".claude.json")).mcpServers.files.command, "npx");
  assert.ok(!(await page.locator("main").textContent()).includes("very-secret"));
  await picture("mcp");
  await page.getByRole("switch", { name: "Use files" }).click();
  await toast("Switched off files");
  await button("Remove github").click();
  await toast("Removed github");
  await undo();
  assert.equal(JSON.parse(text(".claude.json")).mcpServers.github.headers.Authorization, "Bearer very-secret");
});

await step("trash: put back, and delete for good", async () => {
  await cli("delete", "slides");
  await cli("delete", "translations");
  await go("trash");
  await page.reload();
  await page.getByText("translations").first().waitFor();
  await picture("trash");
  await button("Put back").first().click();
  await toast("translations");
  assert.ok(JSON.parse(await cli("list")).skills.some((skill) => skill.name === "translations"));
});

await step("settings are kept, and an agent learns the command", async () => {
  await go("settings");
  await choose(page.getByRole("combobox").first(), LANGUAGES.es);
  await page.getByRole("heading", { name: "Ajustes" }).waitFor();
  await choose(page.getByRole("combobox").first(), LANGUAGES.en);
  await page.getByRole("heading", { name: "Settings" }).waitFor();
  await button("Add to agents").click();
  for (const box of await dialog.locator(".picker-agents [role=checkbox]").all()) if (await box.isChecked()) await box.uncheck();
  await dialog.getByLabel("Codex").check();
  await dialog.getByRole("button", { name: "Add to 1 agent" }).click();
  await toast("Added to 1 agent");
  assert.ok(text(".codex/skills/manage-skills/SKILL.md").includes("skill-difference"));
  await page.locator(".panel", { hasText: "Let an agent do it" }).scrollIntoViewIfNeeded();
  await picture("settings");
});

await step("a new skill, made on the page", async () => {
  await go("skills");
  await button("New skill").click();
  await dialog.getByLabel("Name").fill("Tidy Notes");
  await dialog.getByLabel("When should an agent use it?").fill("Use to tidy: meeting notes.");
  await dialog.getByRole("button", { name: "Create skill" }).click();
  await toast("Created tidy-notes");
  assert.match(text(".skill-difference/library/tidy-notes/SKILL.md"), /tidy: meeting notes/);
  assert.ok(!JSON.parse(await cli("list")).skills.find((skill) => skill.slug === "tidy-notes").problems.length);
});

await step("find: your own skills are there without a network", async () => {
  await go("install");
  await page.getByRole("textbox").first().fill("help me review my code");
  await page.keyboard.press("Enter");
  await page.getByRole("heading", { name: "You already have these" }).waitFor();
  await page.locator(".lines", { hasText: "code-review" }).waitFor();
  await page.locator("main .note").waitFor();
  await picture("find");
});

await step("broken links go in one step, and come back", async () => {
  await go("skills");
  await button("Remove the link").click();
  await toast("broken link");
  assert.throws(() => isLink(".claude/skills/broken"));
  await undo();
  assert.ok(isLink(".claude/skills/broken"));
});

await step("every other screen opens", async () => {
  for (const screen of ["cleanup/cost", "agents", "agents/claude-code", "trash/activity", "backup", "skills/lib%3Aapi-review/document"]) {
    await go(screen);
    assert.equal(await page.getByText("This could not be loaded").count(), 0, screen);
    await picture(screen.replace(/\W+/g, "-"));
  }
});

await app.close();
server.kill("SIGINT");
const code = await stopped;
if (code !== 0) {
  failed += 1;
  console.log(`FAIL  Ctrl+C ended with ${code}`);
}
rmSync(home, { recursive: true, force: true });
console.log(`${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);

/** The command line works while the page is open. */
function cli(...args) {
  return new Promise((done, fail) => {
    const child = spawn(program, ["--home", home, "--json", ...args], { stdio: ["ignore", "pipe", "inherit"] });
    let answer = "";
    child.stdout.on("data", (part) => (answer += part));
    child.once("error", fail);
    child.once("exit", (code) => (code === 0 ? done(answer) : fail(new Error(`${args.join(" ")} ended with ${code}`))));
  });
}
