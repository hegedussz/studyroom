// Minden oldal WCAG 2.1 AA és 360 képpontos ellenőrzése, világos és sötét módban.
// A tests/browser.rs indítja.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { chromium } from "playwright-core";

const { BASE_URL, COOKIE, RESERVATION, CHROME, SCREENSHOT } = process.env;
const axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const browser = await chromium.launch(CHROME ? { executablePath: CHROME } : { channel: "chrome" });
const [name, ...value] = COOKIE.split("=");
const failures = [];

async function check(page, label) {
  const width = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  if (width > 0) failures.push(`${label}: ${width} képponttal szélesebb a képernyőnél`);
  await page.evaluate(axe);
  const { violations } = await page.evaluate(() => window.axe.run({
    runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"],
  }));
  for (const v of violations) {
    for (const n of v.nodes) failures.push(`${label}: ${v.id} ${n.target} ${n.failureSummary}`);
  }
  if (SCREENSHOT) await page.screenshot({ path: `${SCREENSHOT}-${label}.png`, fullPage: true });
}

for (const colorScheme of ["light", "dark"]) {
  for (const width of [360, 1280]) {
    const context = await browser.newContext({ baseURL: BASE_URL, colorScheme, viewport: { width, height: 800 } });
    const page = await context.newPage();
    const visit = async (label, path) => {
      await page.goto(path);
      await check(page, `${label}-${colorScheme}-${width}`);
    };
    await visit("kezdolap", "/");
    await context.addCookies([{ name, value: value.join("="), url: BASE_URL }]);
    await visit("foglalas", "/book");
    await page.locator("a.seat").first().click();
    await page.getByRole("button", { name: "Lefoglalom" }).waitFor();
    await check(page, `kivalasztva-${colorScheme}-${width}`);
    await visit("automatikus", "/book?auto=1");
    await visit("visszaigazolas", `/reservations/${RESERVATION}`);
    await visit("profil", "/profile");
    await visit("hiba", "/reservations/00000000-0000-0000-0000-000000000000");
    await visit("termek", "/admin/rooms");
    await visit("terem", "/admin/rooms/new");
    await page.goto("/admin/rooms");
    await page.getByRole("link", { name: /alaprajz és helyek$/ }).first().click();
    await page.locator("#seats .item").first().focus();
    await check(page, `szerkeszto-${colorScheme}-${width}`);
    await visit("lezarasok", "/admin/closures");
    await visit("szabalyok", "/admin/policy");
    await visit("statisztika", "/admin/stats");
    await context.close();
  }
}
await browser.close();
assert.deepEqual(failures, []);
