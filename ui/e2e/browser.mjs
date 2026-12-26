// Opens the page in a real browser, and collects anything that goes wrong.
//
//   BASE_URL="http://127.0.0.1:PORT/#key=..." runs against a real server.
//   Without it, a mock server is started.
//   CHROME=/path/to/chrome picks the browser.

import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

export async function open(options = {}) {
  let address = process.env.BASE_URL;
  let server = null;
  if (!address) {
    const port = String(options.port ?? 4180);
    server = spawn(process.execPath, [fileURLToPath(new URL("../mock/server.mjs", import.meta.url))], {
      env: { ...process.env, PORT: port, MOCK_KEY: "test", ...options.env },
      stdio: ["ignore", "pipe", "inherit"],
    });
    address = await new Promise((done, fail) => {
      server.stdout.once("data", (line) => done(String(line).trim()));
      server.once("exit", () => fail(new Error("The mock server did not start.")));
    });
  }
  const browser = await chromium.launch({ executablePath: process.env.CHROME ?? "/usr/bin/google-chrome", args: ["--no-sandbox"] });
  const problems = [];
  const newPage = async (size = [1280, 800], more = {}) => {
    const context = await browser.newContext({ viewport: { width: size[0], height: size[1] }, reducedMotion: "reduce", locale: "en-US", ...more });
    const page = await context.newPage();
    page.on("console", (message) => {
      // Refused requests are part of the tests, and the page explains them.
      if (message.type() === "error" && !/Failed to load resource/.test(message.text())) problems.push(message.text());
    });
    page.on("pageerror", (error) => problems.push(String(error.stack ?? error)));
    page.on("request", (request) => {
      if (new URL(request.url()).origin !== new URL(address).origin && !request.url().startsWith("data:")) problems.push(`Outside request: ${request.url()}`);
    });
    return page;
  };
  return {
    address,
    mock: server !== null,
    problems,
    newPage,
    close: async () => {
      await browser.close();
      server?.kill();
    },
  };
}

/** Opens a list and picks the option with these words. */
export async function choose(box, words) {
  await box.click();
  await box.page().getByRole("option", { name: words }).click();
}

export const LANGUAGES = { en: "English", es: "Español", ko: "한국어", zh: "简体中文", "zh-TW": "繁體中文" };
