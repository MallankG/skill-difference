// Takes a picture of every screen. OUT is the folder for them.

import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { open } from "./browser.mjs";

const out = process.env.OUT ?? join(tmpdir(), "skill-difference-shots");
const only = process.env.ONLY?.split(",");
mkdirSync(out, { recursive: true });

const SIZES = { small: [390, 844], middle: [1280, 800], wide: [1600, 1000] };
const SCREENS = {
  skills: "skills",
  detail: "skills/lib%3Afrontend-design",
  document: "skills/lib%3Apdf-tools/document",
  updates: "skills/lib%3Awebapp-testing/updates",
  unused: "cleanup/unused",
  duplicates: "cleanup/duplicates",
  problems: "cleanup/problems",
  cost: "cleanup/cost",
  discover: "discover",
  design: "discover/design",
  install: "install",
  find: "install",
  ideas: "install/ideas/p1",
  agents: "agents",
  agent: "agents/claude-code",
  presets: "presets",
  projects: "projects",
  usage: "usage",
  mcp: "mcp",
  trash: "trash/activity",
  backup: "backup",
  settings: "settings",
};

const app = await open({ port: 4181 });
for (const [sizeName, size] of Object.entries(SIZES)) {
  for (const colorScheme of ["light", "dark"]) {
    if (process.env.SIZES && !process.env.SIZES.split(",").includes(`${sizeName}-${colorScheme}`)) continue;
    const page = await app.newPage(size, { colorScheme });
    await page.goto(app.address);
    await page.waitForSelector(".row");
    for (const [name, hash] of Object.entries(SCREENS)) {
      if (only && !only.includes(name)) continue;
      await page.evaluate((to) => (location.hash = `#/${to}`), hash);
      await page.waitForTimeout(500);
      if (name === "find") {
        await page.getByRole("textbox").first().fill("postgres best practices");
        await page.keyboard.press("Enter");
        await page.waitForTimeout(800);
      }
      if (name === "duplicates") await page.locator(".group-head").first().click().then(() => page.waitForTimeout(400));
      await page.screenshot({ path: join(out, `${name}-${sizeName}-${colorScheme}.png`) });
      const wide = await page.evaluate(() => [...document.querySelectorAll("main, main .scroll, body")].filter((element) => element.scrollWidth > element.clientWidth + 1).length);
      if (wide) console.log(`${name} ${sizeName} ${colorScheme}: scrolls sideways`);
    }
    await page.context().close();
  }
}
console.log(app.problems.length ? app.problems : "No console errors.", out);
await app.close();
