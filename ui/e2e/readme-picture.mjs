// Takes the picture for the README from the page with made-up skills.
//
//   node e2e/readme-picture.mjs

import { fileURLToPath } from "node:url";
import { open } from "./browser.mjs";

const app = await open({ port: 4182 });
const page = await app.newPage([1280, 760], { colorScheme: "light", deviceScaleFactor: 2 });
await page.goto(app.address);
await page.waitForSelector(".row");
await page.waitForTimeout(500);
await page.screenshot({ path: fileURLToPath(new URL("../../docs/screenshot.png", import.meta.url)) });
await app.close();
