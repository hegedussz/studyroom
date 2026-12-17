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
  const footer = page.locator("footer");
  assert.equal(await footer.count(), 1, `${label}: pontosan egy lábléc szükséges`);
  assert.ok(await footer.isVisible(), `${label}: a lábléc nem látható`);
  assert.equal(
    (await footer.innerText()).trim(),
    "Ez a projekt „A rendszerfejlesztés technológiája és módszertana” tantárgy céljából készült.",
    `${label}: hibás láblécszöveg`,
  );

  const layout = await page.evaluate(() => {
    const main = document.querySelector("main").getBoundingClientRect();
    const footer = document.querySelector("footer").getBoundingClientRect();
    return {
      mainBottom: main.bottom,
      footerTop: footer.top,
      footerBottom: footer.bottom,
      viewportHeight: innerHeight,
    };
  });
  assert.ok(
    layout.footerTop >= layout.mainBottom - 1,
    `${label}: a lábléc átfedi a tartalmat`,
  );
  assert.ok(
    layout.footerBottom >= layout.viewportHeight - 1,
    `${label}: a lábléc nem ér le az ablak aljáig`,
  );

  const width = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  if (width > 0) failures.push(`${label}: ${width} képponttal szélesebb a képernyőnél`);
  // Görgetni csak az alaprajzot lehet; a mezők nem lóghatnak ki, és egyforma magasak.
  failures.push(...await page.evaluate((label) => {
    const found = [];
    for (const box of document.querySelectorAll(".scroll")) {
      if (!box.querySelector(".plan") && box.scrollWidth > box.clientWidth) found.push(`${label}: levágott táblázat`);
    }
    for (const form of document.querySelectorAll(".form, .filters")) {
      const right = form.getBoundingClientRect().right;
      for (const field of form.querySelectorAll("select, input:not([type=checkbox], [type=hidden])")) {
        if (!field.checkVisibility()) continue;
        const box = field.getBoundingClientRect();
        if (box.right > right) found.push(`${label}: ${field.name} kilóg az űrlapból`);
        if (Math.abs(box.height - 42) > 1) found.push(`${label}: ${field.name} magassága ${box.height}`);
      }
    }
    return found;
  }, label));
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
    await visit("sajat-foglalasok", "/reservations");
    await visit("profil", "/profile");
    await visit("fiok-torlese", "/profile/delete");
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
