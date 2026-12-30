// Uses the page as a person would. Changes skills, so it only runs in full
// against the mock. With BASE_URL set, only the tests that change nothing run.

import assert from "node:assert/strict";
import { choose, LANGUAGES, open } from "./browser.mjs";

const only = process.env.ONLY;
let failed = 0;
let passed = 0;

async function check(name, run, { size, reads = false, env, ...options } = {}) {
  if ((only && !name.includes(only)) || (process.env.BASE_URL && !reads)) return;
  // Each test starts from the same skills.
  const app = await open({ port: 4182, ...(env ? { env } : {}) });
  const page = await app.newPage(size, options);
  page.setDefaultTimeout(5000);
  try {
    await page.goto(app.address);
    await page.waitForSelector(".row, .blocked, .empty");
    await run(page, app.address);
    assert.deepEqual(app.problems, [], "errors in the console");
    passed += 1;
    console.log(`ok    ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL  ${name}\n${String(error.stack ?? error).split("\n").slice(0, 14).join("\n")}`);
    if (process.env.OUT) await page.screenshot({ path: `${process.env.OUT}/fail-${failed}.png` });
  }
  await app.close();
}

const to = (page, hash) => page.evaluate((next) => (location.hash = `#/${next}`), hash);
const button = (page, name, exact = true) => page.getByRole("button", { name, exact });
const toast = (page, text) => page.locator(".toast", { hasText: text }).last().waitFor();
const row = (page, name) => page.locator(".row", { has: page.locator("strong", { hasText: new RegExp(`^${name}$`) }) });
const names = (page) => page.locator(".row strong").allTextContents();
const focused = (page) => page.evaluate(() => document.activeElement?.closest(".row")?.querySelector("strong")?.textContent ?? document.activeElement?.id ?? "");

async function undo(page) {
  await page.locator(".toast").last().getByRole("button", { name: "Undo" }).click();
  await toast(page, "Undone");
}

// ---- Looking ----

await check("the key leaves the address and survives a reload", async (page) => {
  assert.ok(!page.url().includes("key="), page.url());
  await page.reload();
  await page.waitForSelector(".row");
}, { reads: true });

await check("search with / and move to the list with the arrow keys", async (page) => {
  const first = (await names(page))[0];
  await page.keyboard.press("/");
  assert.equal(await focused(page), "skill-search");
  await page.keyboard.type(first);
  assert.ok((await names(page)).includes(first));
  await page.keyboard.press("ArrowDown");
  assert.notEqual(await focused(page), "");
  await page.keyboard.press("/");
  await page.keyboard.press("Escape");
  assert.equal(await page.locator("#skill-search").inputValue(), "");
}, { reads: true });

await check("every screen opens", async (page) => {
  for (const screen of ["cleanup", "cleanup/duplicates", "cleanup/problems", "cleanup/cost", "discover", "discover/design", "install", "agents", "presets", "projects", "usage", "mcp", "trash", "trash/activity", "backup", "settings"]) {
    await to(page, screen);
    await page.locator("main h1").first().waitFor();
    await page.waitForFunction(() => !document.querySelector("main .loading"), null, { timeout: 15000 });
    assert.equal(await page.getByText("This could not be loaded").count(), 0, screen);
  }
}, { reads: true });

await check("no screen scrolls sideways at 360 px, in any language or text size", async (page) => {
  for (const [language, size] of [["en", "extra_large"], ["es", "medium"], ["es", "extra_large"], ["ko", "medium"], ["zh", "medium"], ["zh-TW", "medium"], ["en", "medium"]]) {
    await to(page, "settings");
    await choose(page.getByRole("combobox").first(), LANGUAGES[language]);
    const sizes = page.locator(".choice").nth(1).getByRole("radio");
    await sizes.nth(["small", "medium", "large", "extra_large"].indexOf(size)).click();
    await page.waitForTimeout(150);
    for (const screen of ["skills", "skills/lib%3Afrontend-design", "skills/lib%3Awebapp-testing/updates", "cleanup/unused", "cleanup/duplicates", "cleanup/problems", "cleanup/cost", "discover", "discover/design", "install", "install/ideas/p1", "agents", "agents/claude-code", "presets", "projects", "usage", "mcp", "trash/activity", "backup", "settings"]) {
      await to(page, screen);
      await page.waitForTimeout(120);
      const wide = await page.evaluate(() => [...document.querySelectorAll("body, main, main .scroll")].some((element) => element.scrollWidth > element.clientWidth + 1));
      assert.ok(!wide, `${screen} in ${language}, ${size}`);
    }
  }
}, { size: [360, 740] });

await check("filters, statuses, sorting and groups", async (page) => {
  await page.getByRole("button", { name: /^Problems/ }).click();
  assert.deepEqual((await names(page)).sort(), ["no-header", "scratch-notes", "yaml-broken"]);
  await page.getByRole("button", { name: /^All/ }).click();
  await choose(page.getByRole("combobox", { name: "Source" }), /^obra\/superpowers/);
  assert.equal((await names(page)).length, 7);
  await choose(page.getByRole("combobox", { name: "Sort" }), "Runs");
  assert.equal((await names(page))[0], "systematic-debugging");
  await page.getByLabel("Group by source").check();
  assert.equal(await page.locator(".group-row").count(), 1);
  await page.locator("#skill-search").fill("nothing like this");
  await button(page, "Clear filters").click();
  assert.ok((await names(page)).length > 10);
});

await check("search with / from another screen", async (page) => {
  await to(page, "usage");
  await page.locator("h1", { hasText: "Usage" }).waitFor();
  await page.keyboard.press("/");
  await page.waitForFunction(() => document.activeElement?.id === "skill-search");
}, { reads: true });

// ---- Changing ----

await check("select with shift-click and the keyboard, delete, undo", async (page) => {
  const all = await names(page);
  await row(page, "api-review").locator(".cell-check").click();
  await row(page, "changelog-bot-legacy").locator(".cell-check").click({ modifiers: ["Shift"] });
  await page.getByText("3 selected").waitFor();
  await row(page, "brainstorming").focus();
  await page.keyboard.press("Space");
  await page.getByText("2 selected").waitFor();
  await page.keyboard.press("Shift+ArrowUp");
  await page.getByText("3 selected").waitFor();
  await button(page, "Delete 3 skills").click();
  await toast(page, "Moved 3 skills to the trash");
  await row(page, "api-review").waitFor({ state: "detached" });
  assert.equal(await page.locator(".selection-bar").count(), 0);
  await undo(page);
  await row(page, "api-review").waitFor();
  assert.deepEqual(await names(page), all);
});

await check("the Delete key keeps the place in the list", async (page) => {
  await row(page, "api-review").focus();
  await page.keyboard.press("Delete");
  await toast(page, "Moved api-review to the trash");
  await row(page, "api-review").waitFor({ state: "detached" });
  assert.equal(await focused(page), "brainstorming");
  await undo(page);
});

await check("asks before a change that affects other agents", async (page) => {
  await to(page, "skills/lib%3Afrontend-design");
  const codex = page.getByRole("switch", { name: "Use in Codex" });
  await codex.click();
  const dialog = page.getByRole("alertdialog");
  await dialog.getByText("OpenCode").waitFor();
  await dialog.getByText("GitHub Copilot").waitFor();
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" });
  await page.locator("[aria-busy]").waitFor({ state: "detached" });
  assert.equal(await codex.getAttribute("aria-checked"), "true");
  assert.ok(await codex.evaluate((element) => element === document.activeElement), "focus goes back");
  await codex.click();
  await dialog.locator("footer button").last().click();
  await toast(page, "Removed frontend-design from Codex");
  const is = (value) => page.waitForFunction((wanted) => document.querySelector("[role=switch][aria-label='Use in Codex']")?.getAttribute("aria-checked") === wanted, value);
  await is("false");
  await undo(page);
  await is("true");
});

await check("asks before moving edited copies", async (page) => {
  await page.locator("#skill-search").fill("house-style");
  await row(page, "house-style").focus();
  await page.keyboard.press("Delete");
  const dialog = page.getByRole("alertdialog", { name: "Some files were edited" });
  await dialog.locator(".details li").first().waitFor();
  await dialog.locator("footer button").last().click();
  await toast(page, "Moved house-style to the trash");
  await undo(page);
});

await check("add several skills to agents, and tag them", async (page) => {
  await row(page, "brainstorming").locator(".cell-check").click();
  await row(page, "supabase").scrollIntoViewIfNeeded().catch(() => {});
  await button(page, "Add to agents").click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Gemini CLI").check();
  await dialog.getByRole("button", { name: "Add to 1 agent" }).click();
  await toast(page, "Added brainstorming to 1 agent");
  await button(page, "Tag").click();
  await dialog.getByLabel("New tags").fill("e2e, second");
  await page.keyboard.press("Enter");
  await dialog.waitFor({ state: "detached" });
  await choose(page.getByRole("combobox", { name: "Tag" }), /^e2e/);
  assert.deepEqual(await names(page), ["brainstorming"]);
});

await check("a dialog keeps the focus inside", async (page) => {
  await row(page, "brainstorming").locator(".cell-check").click();
  await button(page, "Add to agents").click();
  await page.getByRole("dialog").waitFor();
  for (let i = 0; i < 40; i += 1) {
    await page.keyboard.press("Tab");
    assert.ok(await page.evaluate(() => document.activeElement === document.body || document.activeElement.closest("[role=dialog]") !== null), `Tab ${i}`);
  }
});

await check("edit a file, and notice a change from outside", async (page) => {
  await to(page, "skills/lib%3Abrainstorming/files/SKILL.md");
  await button(page, "Edit").click();
  const editor = page.locator("textarea.editor");
  const before = await editor.inputValue();
  await editor.fill(`${before}\nOne more line.\n`);
  // Leaving asks first.
  await page.getByRole("link", { name: "Overview" }).click();
  await page.getByRole("alertdialog", { name: "Discard your changes?" }).getByRole("button", { name: "Cancel" }).click();
  assert.ok((await editor.inputValue()).includes("One more line."));
  // Another program changes the skill.
  await page.evaluate(async () => {
    const key = sessionStorage.getItem(Object.keys(sessionStorage).find((name) => /key/i.test(name)));
    const send = (method, params) => fetch(`/api/${method}`, { method: "POST", headers: { "content-type": "application/json", "x-skill-difference-key": key }, body: JSON.stringify(params) }).then((answer) => answer.json());
    const id = "lib:brainstorming";
    const detail = await send("skills.get", { id });
    await send("skills.edit", { id, path: "SKILL.md", text: `${detail.document}\nFrom outside.\n`, expected_hash: detail.content_hash });
  });
  await button(page, "Save").click();
  await page.getByText("This skill changed on disk.").waitFor();
  await button(page, "Save mine anyway").click();
  await toast(page, "Saved SKILL.md");
  await to(page, "skills/lib%3Abrainstorming/versions");
  await page.getByText("Before an edit").first().waitFor();
  await button(page, "Restore").last().click();
  await toast(page, "Restored the version");
});

await check("keep one of two copies, and undo", async (page) => {
  await to(page, "cleanup/duplicates");
  await page.locator(".group-head", { hasText: "docx" }).click();
  await button(page, "Keep this one").first().click();
  await toast(page, "Kept one docx");
  await page.waitForFunction(() => ![...document.querySelectorAll(".group-head")].some((element) => element.textContent.includes("docx")));
  await undo(page);
  await page.locator(".group-head", { hasText: "docx" }).waitFor();
});

await check("clean up unused skills", async (page) => {
  await to(page, "cleanup/unused");
  await page.getByLabel("Select mcp-builder").check();
  await page.locator(".tidy-bar").getByRole("button", { name: /Switch off/ }).click();
  await toast(page, "Switched off mcp-builder");
  await undo(page);
});

await check("install shows risks first", async (page) => {
  await to(page, "install");
  await page.getByRole("textbox").first().fill("someone/skills");
  await page.keyboard.press("Enter");
  await page.locator(".preview-item").first().waitFor();
  assert.equal(await page.getByLabel(/^frontend-design/).isDisabled(), false);
  for (const box of await page.locator(".preview-item > .check [role=checkbox]").all()) if (await box.isChecked()) await box.uncheck();
  await page.locator(".preview-item", { hasText: "env-sync" }).locator(".check [role=checkbox]").first().check();
  await page.getByRole("button", { name: "Install 1 skill" }).click();
  const dialog = page.getByRole("alertdialog");
  const yes = dialog.locator("footer button").last();
  assert.ok(await yes.isDisabled());
  await dialog.getByRole("checkbox").check();
  await yes.click();
  await toast(page, "Installed env-sync");
});

await check("an address that cannot be read says why", async (page) => {
  await to(page, "install");
  await page.getByRole("textbox").first().fill("someone/private");
  await page.keyboard.press("Enter");
  await page.getByText("It may be private").waitFor();
});

await check("find by need: your own first, then facts about the others", async (page) => {
  await to(page, "install");
  await page.getByRole("textbox").first().fill("postgres best practices");
  await page.keyboard.press("Enter");
  await page.getByRole("heading", { name: "You already have these" }).waitFor();
  await page.locator(".market li").first().waitFor();
  assert.ok(await page.locator(".market").getByText("Well-known publisher").count() > 0);
  assert.equal(await page.locator(".market").getByText("No longer maintained").count(), 1);
  await page.getByRole("textbox").first().fill("offline");
  await page.keyboard.press("Enter");
  await page.getByText("skills.sh could not be reached").waitFor();
  await page.getByRole("textbox").first().fill("zebra");
  await page.keyboard.press("Enter");
  await page.getByText("Nothing on skills.sh fits").waitFor();
  await button(page, "New skill").click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("zebra-facts");
  await dialog.getByLabel("When should an agent use it?").fill("Use for questions about zebras.");
  await dialog.getByRole("button", { name: "Create skill" }).click();
  await toast(page, "Created zebra-facts");
  await page.locator(".detail h2", { hasText: "zebra-facts" }).waitFor();
});

await check("discover: trending, one use, and a look inside", async (page) => {
  await to(page, "discover");
  await page.getByRole("heading", { name: "Trending now" }).waitFor();
  await page.getByRole("button", { name: "See all: Design" }).click();
  await page.locator(".use-cases [aria-current]", { hasText: "Design" }).waitFor();
  await page.locator(".market li").first().waitFor();
  await page.getByRole("button", { name: /^Look inside / }).first().click();
  await page.locator(".preview-item").first().waitFor();
  await button(page, "Back").first().click();
  await page.locator("h1", { hasText: "Discover" }).waitFor();
});

await check("logs are read only after a yes", async (page) => {
  const asked = [];
  page.on("request", (request) => asked.push(request.url().split("/api/")[1]));
  await page.reload();
  await page.getByText("Count how often you use each skill?").waitFor();
  await page.waitForLoadState("networkidle");
  assert.ok(!asked.includes("usage.refresh"), "read without asking");
  await button(page, "No, do not read them").click();
  await page.getByText("Count how often you use each skill?").waitFor({ state: "detached" });
  await to(page, "usage");
  await page.getByText("Uses are not counted").waitFor();
  await button(page, "Yes, count uses").click();
  await page.getByText("Runs each week").waitFor();
  assert.ok(asked.includes("usage.refresh"));
}, { env: { MOCK_READ_LOGS: "ask" } });

await check("folders to look in", async (page) => {
  await to(page, "settings");
  await page.getByLabel("Look in").fill("~/my-skills");
  await button(page, "Add folder").click();
  await toast(page, "Now also looking in ~/my-skills");
  await page.locator(".lines", { hasText: "~/my-skills" }).getByRole("button", { name: /^Remove my-skills/ }).click();
  await toast(page, "No longer looking in");
  await undo(page);
  await page.locator(".lines", { hasText: "~/my-skills" }).waitFor();
  await button(page, "Delete all counts").click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Delete all counts" }).click();
  await toast(page, "Deleted all counts");
});

await check("ideas for a project", async (page) => {
  await to(page, "projects");
  await button(page, "Ideas").first().click();
  await page.getByRole("heading", { name: "Ideas for storefront" }).waitFor();
  await page.locator(".uses", { hasText: "PostgreSQL" }).waitFor();
  await page.locator(".market li").first().waitFor();
  await button(page, "Search with your own words").click();
  await page.getByText("For example").waitFor();
});

await check("broken links stay out of the way, and go in one step", async (page) => {
  assert.equal((await names(page)).includes("team-prompts"), false);
  await button(page, "Show them").click();
  assert.deepEqual((await names(page)).sort(), ["old-design-system", "team-prompts"]);
  await to(page, "cleanup/problems");
  await button(page, "Remove all 2 links").click();
  await toast(page, "Moved 2 broken links to the trash");
  await undo(page);
  await button(page, "Remove all 2 links").waitFor();
});

await check("a skill with a password waits for a yes before it is backed up", async (page) => {
  await to(page, "backup");
  await button(page, "Back up anyway").click();
  await toast(page, "The next backup includes release-notes");
  await page.waitForFunction(() => !document.body.innerText.includes("Waiting because of a password"));
});

await check("activity as a file", async (page) => {
  await to(page, "trash/activity");
  const [file] = await Promise.all([page.waitForEvent("download"), button(page, "Save to a file").click()]);
  assert.match(file.suggestedFilename(), /^skill-difference-activity-.*\.csv$/);
  const { readFileSync } = await import("node:fs");
  assert.match(readFileSync(await file.path(), "utf8"), /^\ufeffat,action,detail\r\n/);
});

await check("go anywhere with Ctrl+K", async (page) => {
  await page.keyboard.press("Control+k");
  const field = page.locator(".palette input");
  await field.fill("pdf-to");
  await page.keyboard.press("Enter");
  await page.locator(".detail h2", { hasText: "pdf-tools" }).waitFor();
  await page.keyboard.press("Control+k");
  await field.fill("backup");
  await page.keyboard.press("Enter");
  await page.locator("h1", { hasText: "Backup" }).waitFor();
});

await check("MCP servers: switch, edit without losing secrets, remove, undo", async (page) => {
  await to(page, "mcp");
  await page.getByRole("switch", { name: "Use playwright" }).click();
  await toast(page, "Switched on playwright in Claude Code");
  await button(page, "Edit github").click();
  assert.match(await page.getByRole("dialog").getByLabel("Headers").inputValue(), /Authorization: ••••/);
  await page.keyboard.press("Escape");
  await button(page, "Remove github").click();
  await toast(page, "Removed github from Claude Code");
  await undo(page);
  await page.getByText("github", { exact: true }).waitFor();
});

await check("an agent can learn to manage skills", async (page) => {
  await to(page, "settings");
  await button(page, "Add to agents").click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Codex", { exact: false }).first().check();
  await dialog.getByRole("button", { name: /^Add to \d/ }).click();
  await toast(page, "Added to");
  await page.getByRole("link", { name: "Look at the skill" }).click();
  await page.getByRole("switch", { name: "Use in Codex" }).waitFor();
  assert.match(page.url(), /manage-skills/);
});

await check("a public backup needs a yes", async (page) => {
  await to(page, "backup");
  await button(page, "Disconnect").click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Disconnect" }).click();
  await page.getByLabel("Repository").fill("https://github.com/sam/public-skills");
  await button(page, "Connect").click();
  const dialog = page.getByRole("alertdialog", { name: "Everybody can read this repository" });
  await dialog.waitFor();
  await dialog.getByRole("button", { name: "Connect" }).click();
  await toast(page, "Connected");
});

await check("trash: put back, and delete for good after a question", async (page) => {
  for (const name of ["api-review", "brainstorming"]) {
    await row(page, name).focus();
    await page.keyboard.press("Delete");
    await toast(page, `Moved ${name} to the trash`);
    await row(page, name).waitFor({ state: "detached" });
  }
  await to(page, "trash");
  const item = (name) => page.locator(".lines > li", { hasText: name });
  await item("api-review").getByRole("button", { name: "Put back" }).click();
  await toast(page, "api-review is back");
  await item("brainstorming").getByRole("button", { name: "Delete for good" }).click();
  await page.getByRole("alertdialog").getByText("This cannot be undone.").waitFor();
  await page.getByRole("alertdialog").locator("footer button").last().click();
  await toast(page, "for good");
  await item("brainstorming").waitFor({ state: "detached" });
});

await check("theme, text size and language", async (page) => {
  await to(page, "settings");
  const ground = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  const light = await ground();
  await page.getByRole("radio", { name: "Dark" }).click();
  await page.waitForFunction((old) => getComputedStyle(document.body).backgroundColor !== old, light);
  await page.getByRole("radio", { name: "Largest" }).click();
  await page.waitForFunction(() => Number.parseFloat(getComputedStyle(document.documentElement).fontSize) > 17);
  await choose(page.getByRole("combobox", { name: "Language" }), LANGUAGES.ko);
  await page.waitForFunction(() => document.documentElement.lang === "ko");
  await choose(page.getByRole("combobox").first(), LANGUAGES.en);
  await page.getByRole("radio", { name: "Normal" }).click();
  await page.getByRole("radio", { name: "Same as system" }).click();
});

// ---- When things go wrong ----

await check("a wrong key asks to open the page again", async (page, start) => {
  const address = new URL(start);
  await page.evaluate(() => sessionStorage.clear());
  await page.goto("about:blank");
  await page.goto(`${address.origin}/#key=wrong`);
  await page.getByRole("heading", { name: "Open Skill Difference again" }).waitFor();
}, { reads: true });

await check("says when the program has stopped, and comes back", async (page) => {
  // An answer from the start that comes in late would say that the program still runs.
  await page.waitForLoadState("networkidle");
  await page.route("**/api/**", (route) => route.abort());
  await to(page, "usage");
  await page.getByRole("heading", { name: "Skill Difference has stopped" }).waitFor();
  await page.unroute("**/api/**");
  await button(page, "Try again").click();
  await page.getByRole("heading", { name: "Skill Difference has stopped" }).waitFor({ state: "detached" });
}, { reads: true });

if (!process.env.BASE_URL && (!only || "2,000 skills".includes(only))) {
  const many = await open({ port: 4183, env: { MOCK_SKILLS: "2000" } });
  const page = await many.newPage();
  try {
    const start = Date.now();
    await page.goto(many.address);
    await page.waitForSelector(".row");
    const shown = Date.now() - start;
    const drawn = await page.locator(".row").count();
    assert.ok(drawn < 60, `${drawn} rows drawn`);
    const typing = await page.evaluate(async () => {
      const field = document.querySelector("#skill-search");
      const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
      const times = [];
      for (const text of ["p", "pd", "pdf", "pdf ", "pdf t", ""]) {
        const from = performance.now();
        setValue.call(field, text);
        field.dispatchEvent(new InputEvent("input", { bubbles: true }));
        await new Promise((done) => requestAnimationFrame(() => setTimeout(done)));
        times.push(performance.now() - from);
      }
      return Math.max(...times);
    });
    assert.ok(typing < 150, `typing took ${Math.round(typing)} ms`);
    await page.locator(".row").first().focus();
    await page.keyboard.press("End");
    await page.waitForFunction(() => document.activeElement?.getAttribute("aria-rowindex") === document.querySelector("[aria-rowcount]").getAttribute("aria-rowcount"));
    assert.deepEqual(many.problems, []);
    passed += 1;
    console.log(`ok    2,000 skills: shown in ${shown} ms, slowest key ${Math.round(typing)} ms, ${drawn} rows drawn`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL  2,000 skills\n${error.stack}`);
  }
  await many.close();
}

console.log(`${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
