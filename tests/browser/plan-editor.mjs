// A tests/browser.rs indítja, egy mintatermekkel feltöltött kiszolgálóval.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";

const { BASE_URL, COOKIE, CHROME, SCREENSHOT } = process.env;
const browser = await chromium.launch(CHROME ? { executablePath: CHROME } : { channel: "chrome" });
const context = await browser.newContext({ baseURL: BASE_URL, viewport: { width: 1280, height: 900 } });
const [name, ...value] = COOKIE.split("=");
await context.addCookies([{ name, value: value.join("="), url: BASE_URL }]);
// Az éles oldal tartalombiztonsági szabálya (deploy/caddy/Caddyfile).
await context.route("**/admin/**", async (route) => {
  const response = await route.fetch({ maxRedirects: 0 });
  await route.fulfill({
    response,
    headers: { ...response.headers(), "content-security-policy": "default-src 'self'; object-src 'none'" },
  });
});
const page = await context.newPage();
page.setDefaultTimeout(10_000);
const problems = [];
page.on("pageerror", (error) => problems.push(String(error)));
page.on("console", (message) => {
  if (message.type() === "error" && !message.text().includes("favicon")) problems.push(message.text());
});

const button = (text) => page.getByRole("button", { name: text, exact: true });
const field = (text) => page.locator("#panel").getByLabel(text, { exact: true });
const code = () => page.locator("#plan").inputValue();
const lastLine = async () => (await code()).split("\n").at(-1);
/** A jellemzőket a szerver egységes sorrendben tárolja, a sorrendjük nem számít. */
const seats = async () => JSON.parse(await page.locator("#seats-data").inputValue())
  .map((s) => ({ ...s, features: s.features.sort() }));

/** Rajzkoordináták → képernyő; húzás az első ponttól az utolsóig. */
async function drag(...points) {
  await page.locator("#canvas").scrollIntoViewIfNeeded();
  const screen = await page.evaluate((list) => {
    const matrix = document.getElementById("canvas").getScreenCTM();
    return list.map(([x, y]) => new DOMPoint(x, y).matrixTransform(matrix)).map((p) => [p.x, p.y]);
  }, points);
  await page.mouse.move(...screen[0]);
  await page.mouse.down();
  for (const p of screen.slice(1)) await page.mouse.move(...p, { steps: 5 });
  await page.mouse.up();
}

async function save() {
  await button("Mentés").click();
  await page.waitForURL("**/plan?saved=1");
}

// Új terem: a mentés után rögtön a rajz nyílik meg.
await page.goto("/admin/rooms/new");
await page.getByLabel("Név").fill("R-1 Rajzolt terem");
await page.getByLabel("Épület").fill("A épület");
await button("Mentés és tovább az alaprajzhoz").click();
await page.waitForURL("**/plan");

// Minden eszköz, húzással és kattintással.
await button("Asztal").click();
await drag([101, 99], [202, 148]);
assert.equal(await lastLine(), '<rect x="100" y="100" width="100" height="50" rx="6" class="table"/>');
assert.equal(await button("Kijelölés").getAttribute("aria-pressed"), "true");
await button("Fal").click();
await drag([300, 50], [300, 200]);
assert.equal(await lastLine(), '<line x1="300" y1="50" x2="300" y2="200" class="wall"/>');
await button("Ablak").click();
await drag([10, 100], [10, 300]);
await button("Kerek asztal").click();
await drag([500, 100]);
assert.equal(await lastLine(), '<circle cx="500" cy="100" r="30" class="table"/>');
await button("Terület").click();
await drag([80, 80], [250, 250]);
assert.match(await code(), /^<rect x="80" y="80" width="170" height="170" class="zone"\/>/, "a terület alulra kerül");
await button("Felirat").click();
await drag([600, 350]);
await page.keyboard.type("Wi-Fi & <kávé>");
await page.keyboard.press("Tab");
assert.equal(await lastLine(), '<text x="600" y="350">Wi-Fi &amp; &lt;kávé&gt;</text>');

// Mozgatás, méretezés, visszavonás.
await drag([150, 125], [172, 125]);
assert.match(await code(), /x="120" y="100" width="100" height="50"/);
await drag([220, 150], [240, 170]);
assert.match(await code(), /x="120" y="100" width="120" height="70"/);
await page.keyboard.press("Control+z");
assert.match(await code(), /x="120" y="100" width="100" height="50"/);
await button("Mégis").click();
assert.match(await code(), /width="120" height="70"/);

// Helyek: folytatódó címkék, húzás, jellemzők.
await button("Hely").click();
await drag([400, 300]);
await field("Címke").fill("A1");
await field("konnektor").check();
await drag([460, 300]);
await drag([520, 300]);
await button("Kijelölés").click();
assert.deepEqual((await seats()).map((s) => s.label), ["A1", "A2", "A3"]);
await drag([460, 300], [460, 240]);
assert.deepEqual((await seats()).map((s) => [s.x, s.y]), [[400, 300], [460, 240], [520, 300]]);

// Asztal helyei: a megadott számú hely kerül köré, és vele mozog.
const count = field("Foglalható helyek száma");
const setCount = async (n) => { await count.fill(String(n)); await count.press("Tab"); };
const beforeTable = [await code(), await seats()];
const tableSeats = async () => (await seats()).slice(3);
await button("Asztal").click();
await drag([600, 250]);
assert.equal(await count.inputValue(), "0");
assert.equal(await field("USB-töltő").isDisabled(), true);
await button("Törlés").click();
await button("Asztal").click();
await drag([400, 345]);
assert.equal(await count.inputValue(), "1", "az A1 hely ehhez az asztalhoz tartozik");
await setCount(6);
assert.match(await page.locator("#count-error").textContent(), /nem fér el 6 hely/, "a rajz széle útban van");
assert.deepEqual(await seats(), beforeTable[1]);
await button("Visszavonás").click();
assert.deepEqual([await code(), await seats()], beforeTable);

await button("Asztal").click();
await drag([620, 200]);
await setCount(4);
assert.deepEqual((await tableSeats()).map((s) => s.label), ["A4", "A5", "A6", "A7"]);
assert.deepEqual((await tableSeats()).map((s) => [s.x, s.y]), [[598, 160], [643, 160], [598, 240], [643, 240]]);
assert.equal(await page.locator("#seats .linked").count(), 4);
await field("USB-töltő").check();
await field("RJ45-port").check();
assert.ok((await tableSeats()).every((s) => s.features.join() === "ethernet,usb"));
await setCount(6);
assert.deepEqual((await tableSeats()).map((s) => s.features.join()), Array(6).fill("ethernet,usb"));
await setCount(7);
assert.match(await page.locator("#count-error").textContent(), /nem fér el 7 hely, most legfeljebb 6/);
// Az elutasított szám után a Mentés megáll, és az üzenet látható marad.
await count.fill("8");
await button("Mentés").click();
assert.equal(await count.evaluate((input) => input === document.activeElement), true);
assert.match(await page.locator("#count-error").textContent(), /nem fér el 8 hely/);
assert.doesNotMatch(page.url(), /saved/);
assert.equal((await tableSeats()).length, 6);
assert.equal(await count.inputValue(), "6");
await setCount(4);
const placed = (await tableSeats()).map((s) => [s.x, s.y]);
assert.equal(placed.length, 4);
await drag([620, 200], [620, 230]);
assert.deepEqual((await tableSeats()).map((s) => [s.x, s.y]), placed.map(([x, y]) => [x, y + 30]));
await button("Visszavonás").click();
assert.deepEqual((await tableSeats()).map((s) => [s.x, s.y]), placed);
// Egy hely eltérő jellemzője az asztalnál félig bejelölt.
await page.locator('#seats [aria-label="A4 hely"]').click();
await field("USB-töltő").uncheck();
await page.locator('#shapes [aria-label="asztal"]').last().click();
assert.equal(await field("USB-töltő").evaluate((input) => input.indeterminate), true);
assert.equal(await field("RJ45-port").isChecked(), true);
if (SCREENSHOT) await page.screenshot({ path: `${SCREENSHOT}-asztal.png`, fullPage: true });
// Kerek asztal.
await page.locator('#shapes [aria-label="kerek asztal"]').click();
await setCount(5);
assert.equal((await seats()).length, 12);
await setCount(0);
assert.equal((await seats()).length, 7);

// Billentyűzet: beszúrás, mozgatás, törlés; a vászon szélén megáll.
await button("Falkeret").focus();
await page.keyboard.press("Enter");
await button("Beszúrás középre").focus();
await page.keyboard.press("Enter");
assert.equal(await lastLine(), '<rect x="260" y="140" width="200" height="120" class="wall"/>');
await page.keyboard.press("ArrowLeft");
await page.keyboard.press("Shift+ArrowDown");
assert.equal(await lastLine(), '<rect x="255" y="141" width="200" height="120" class="wall"/>');
await page.keyboard.press("ArrowDown");
assert.equal(await lastLine(), '<rect x="255" y="145" width="200" height="120" class="wall"/>');
await page.keyboard.press("Delete");
assert.match(await lastLine(), /class="table"/);
await page.locator('#seats [aria-label="A3 hely"]').focus();
for (let i = 0; i < 60; i++) await page.keyboard.press("ArrowRight");
assert.equal((await seats())[2].x, 700);

// Mentés, majd újbóli megnyitás: ugyanaz a rajz.
const drawn = await code();
if (SCREENSHOT) await page.screenshot({ path: `${SCREENSHOT}-szerkeszto.png`, fullPage: true });
await save();
assert.equal(await code(), drawn);
assert.equal(await page.locator("#shapes .item").count(), drawn.split("\n").length);
await page.locator('#shapes [aria-label="asztal"]').last().click();
assert.equal(await count.inputValue(), "4", "a helyszám mentés után is megvan");
const a1 = (await seats()).find((s) => s.label === "A1");
assert.deepEqual([a1.x, a1.y, a1.features], [400, 300, ["power"]]);

// A foglalás oldalán pontosan ugyanez látszik.
const shapes = (selector) => page.locator(selector).evaluateAll((nodes) => nodes.map((n) => [
  n.localName, n.textContent, ...[...n.attributes].map((a) => `${a.name}=${a.value}`).sort()].join(" ")));
const places = (selector) => page.locator(selector).evaluateAll((nodes) => nodes.map((n) => {
  const r = n.querySelector("rect");
  return `${n.textContent.trim()} ${r.getAttribute("x")} ${r.getAttribute("y")}`;
}).sort());
const edited = [await shapes("#shapes .item > :first-child"), await places("#seats .item")];
await page.goto("/book");
await page.getByRole("link", { name: /R-1 Rajzolt terem/ }).click();
await page.getByRole("heading", { name: "R-1 Rajzolt terem" }).waitFor();
assert.deepEqual([await shapes("svg.plan > g:first-child > *"), await places("svg.plan .seat")], edited);
if (SCREENSHOT) await page.screenshot({ path: `${SCREENSHOT}-foglalas.png`, fullPage: true });

// Egy hely, amelyre már volt foglalás, a szám csökkentésekor sem törlődik.
await page.goto("/admin/rooms");
await page.locator("tr", { hasText: "K-205" }).locator('a[href$="/plan"]').click();
await page.locator('#shapes [aria-label="asztal"]').first().click();
assert.equal(await count.inputValue(), "4");
await setCount(0);
assert.equal((await seats()).filter((s) => s.label.startsWith("S1-")).map((s) => `${s.label} ${s.active}`).join(), "S1-1 false");
await setCount(1);
assert.equal((await seats()).find((s) => s.label === "S1-1").active, true);
page.once("dialog", (dialog) => dialog.accept());

// A meglévő (minta)termek betűre azonosan íródnak vissza, és tovább szerkeszthetők.
await page.goto("/admin/rooms");
const links = await page.getByRole("link", { name: /^K-|^Q-/ }).evaluateAll((nodes) =>
  nodes.map((n) => n.getAttribute("href")).filter((href) => href.endsWith("/plan")));
assert.equal(links.length, 3);
for (const link of links) {
  await page.goto(link);
  const before = [await code(), await seats()];
  await page.locator("#seats .item").first().focus();
  await page.keyboard.press("ArrowDown");
  assert.notDeepEqual(await seats(), before[1]);
  await button("Visszavonás").click();
  assert.deepEqual([await code(), await seats()], before);
  if (SCREENSHOT) await page.screenshot({ path: `${SCREENSHOT}-minta.png`, fullPage: true });
  await save();
  assert.deepEqual([await code(), await seats()], before);
}

assert.deepEqual(problems, []);
await browser.close();
