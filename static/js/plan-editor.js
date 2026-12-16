// Alaprajz-szerkesztő: elemek és helyek rajzolása, mozgatása, méretezése.
// Az állapot az űrlap két mezőjébe íródik, a szerver mentéskor ellenőrzi.
"use strict";

const $ = (id) => document.getElementById(id);
const root = $("plan-editor");
const canvas = $("canvas");
const codeField = $("plan");
const seatsField = $("seats-data");

const WIDTH = 720;
const HEIGHT = 400;
const GRID = 5;
const MAX_UNDO = 200;
const SEAT = { dx: 20, dy: 16 };
const NUMBERS = {
  rect: ["x", "y", "width", "height", "rx"],
  line: ["x1", "y1", "x2", "y2"],
  circle: ["cx", "cy", "r"],
  text: ["x", "y"],
};
const CLASS_NAMES = { wall: "fal", window: "ablak", table: "asztal", zone: "terület" };

/* ---------- Beolvasás és kiírás ---------- */

/** SVG-kód → elemek; `null`, ha hibás. */
function parsePlan(code) {
  const doc = new DOMParser().parseFromString(
    `<svg xmlns="http://www.w3.org/2000/svg">${code}</svg>`, "image/svg+xml");
  if (doc.querySelector("parsererror")) return null;
  const shapes = [];
  for (const node of doc.documentElement.children) {
    const names = NUMBERS[node.localName];
    if (!names || node.children.length) return null;
    const shape = { tag: node.localName };
    for (const name of names) {
      const value = Number(node.getAttribute(name) ?? 0);
      if (!Number.isFinite(value)) return null;
      if (name !== "rx" || value) shape[name] = value;
    }
    if (node.hasAttribute("class")) shape.class = node.getAttribute("class");
    if (shape.tag === "text") shape.text = node.textContent;
    shapes.push(shape);
  }
  return shapes;
}

const escapeText = (text) =>
  text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

function writePlan(shapes) {
  return shapes.map((s) => {
    let out = `<${s.tag}`;
    for (const name of NUMBERS[s.tag]) if (name in s) out += ` ${name}="${s[name]}"`;
    if (s.class) out += ` class="${s.class}"`;
    return s.tag === "text" ? `${out}>${escapeText(s.text)}</text>` : `${out}/>`;
  }).join("\n");
}

/* ---------- Állapot ---------- */

let state = {
  shapes: parsePlan(codeField.value) ?? [],
  seats: JSON.parse(seatsField.value || "[]"),
};
let selected = null; // { list: "shapes" | "seats", i }
let tool = "select";
let drag = null;
let dirty = "unsaved" in root.dataset;
let saved = JSON.stringify(state);
const past = [];
const future = [];

const item = () => (selected ? state[selected.list][selected.i] : undefined);
const same = (a, b) => a?.list === b?.list && a?.i === b?.i;
const say = (message) => { $("status").textContent = message; };

/** Az eddigi változtatás lezárása egy visszavonható lépésként. */
function commit() {
  const now = JSON.stringify(state);
  if (now !== saved) {
    past.push(saved);
    if (past.length > MAX_UNDO) past.shift();
    future.length = 0;
    saved = now;
    store();
  }
  render();
}

function store() {
  dirty = true;
  codeField.value = writePlan(state.shapes);
  codeField.setCustomValidity("");
  seatsField.value = JSON.stringify(state.seats);
}

/** A legutóbbi lezárt állapot visszaállítása. */
function restore() {
  const before = state;
  state = JSON.parse(saved);
  // Más elemszámnál az index már másik elemre mutathatna.
  if (selected && before[selected.list].length !== state[selected.list].length) selected = null;
}

function travel(from, to) {
  if (drag || !from.length) return;
  to.push(saved);
  saved = from.pop();
  restore();
  store();
  render();
}

/* ---------- Geometria ---------- */

const round = (value) => Math.round(value * 100) / 100;
const snap = (value) => Math.round(value / GRID) * GRID;
const clamp = (value, min, max) => Math.max(min, Math.min(max, value));

function bounds(s) {
  switch (s.tag) {
    case "rect":
      return [s.x, s.y, s.x + s.width, s.y + s.height];
    case "line":
      return [Math.min(s.x1, s.x2), Math.min(s.y1, s.y2), Math.max(s.x1, s.x2), Math.max(s.y1, s.y2)];
    case "circle":
      return [s.cx - s.r, s.cy - s.r, s.cx + s.r, s.cy + s.r];
    case "text":
      return [s.x, s.y, s.x, s.y];
    default:
      return [s.x - SEAT.dx, s.y - SEAT.dy, s.x + SEAT.dx, s.y + SEAT.dy];
  }
}

/** Az `origin` eltolva, a rajzterületen belül; csak a mozgás irányában igazít rácsra. */
function moved(origin, dx, dy, snapTo = snap) {
  const ax = origin.x ?? origin.x1 ?? origin.cx;
  const ay = origin.y ?? origin.y1 ?? origin.cy;
  const [left, top, right, bottom] = bounds(origin);
  const tx = clamp(dx ? snapTo(ax + dx) - ax : 0, -left, WIDTH - right);
  const ty = clamp(dy ? snapTo(ay + dy) - ay : 0, -top, HEIGHT - bottom);
  const out = { ...origin };
  for (const name of ["x", "x1", "x2", "cx"]) if (name in out) out[name] = round(out[name] + tx);
  for (const name of ["y", "y1", "y2", "cy"]) if (name in out) out[name] = round(out[name] + ty);
  return out;
}

/** Méretező pontok: [név, x, y]. */
function handles(s) {
  switch (s.tag) {
    case "rect":
      return [
        ["nw", s.x, s.y], ["ne", s.x + s.width, s.y],
        ["sw", s.x, s.y + s.height], ["se", s.x + s.width, s.y + s.height],
      ];
    case "line":
      return [["start", s.x1, s.y1], ["end", s.x2, s.y2]];
    case "circle":
      return [["r", s.cx + s.r, s.cy]];
    default:
      return [];
  }
}

function resized(origin, handle, px, py) {
  const x = clamp(snap(px), 0, WIDTH);
  const y = clamp(snap(py), 0, HEIGHT);
  const s = { ...origin };
  if (s.tag === "line") {
    if (handle === "start") [s.x1, s.y1] = [x, y];
    else [s.x2, s.y2] = [x, y];
  } else if (s.tag === "circle") {
    const room = Math.min(s.cx, s.cy, WIDTH - s.cx, HEIGHT - s.cy);
    s.r = Math.max(GRID, Math.min(snap(Math.hypot(px - s.cx, py - s.cy)), room));
  } else {
    // A szemközti sarok marad a helyén.
    const fx = handle.includes("w") ? origin.x + origin.width : origin.x;
    const fy = handle.includes("n") ? origin.y + origin.height : origin.y;
    s.x = round(Math.min(fx, x));
    s.y = round(Math.min(fy, y));
    s.width = round(Math.max(Math.abs(fx - x), GRID));
    s.height = round(Math.max(Math.abs(fy - y), GRID));
  }
  return s;
}

/* ---------- Új elemek ---------- */

// make: kiinduló elem húzáshoz; size: alapméret kattintáshoz; handle: a húzott pont.
const rect = (name, width, height, rx) => ({
  make: (x, y) => ({ tag: "rect", x, y, width: 0, height: 0, ...(rx && { rx }), class: name }),
  size: (s) => ({ ...s, x: s.x - width / 2, y: s.y - height / 2, width, height }),
  handle: "se",
});
const line = (name) => ({
  make: (x, y) => ({ tag: "line", x1: x, y1: y, x2: x, y2: y, class: name }),
  size: (s) => ({ ...s, x1: s.x1 - 50, x2: s.x2 + 50 }),
  handle: "end",
});
const TOOLS = {
  wall: line("wall"),
  window: line("window"),
  frame: rect("wall", 200, 120),
  table: rect("table", 80, 40, 6),
  zone: rect("zone", 160, 100),
  round: {
    make: (cx, cy) => ({ tag: "circle", cx, cy, r: 0, class: "table" }),
    size: (s) => ({ ...s, r: 30 }),
    handle: "r",
  },
  text: { make: (x, y) => ({ tag: "text", x, y, text: "Felirat" }), size: (s) => s },
  seat: {
    make: (x, y) => ({
      id: null, label: nextLabel(), x, y, features: [], active: true, reserved: false,
    }),
    size: (s) => s,
  },
};

/** A kijelölt vagy a legutóbbi hely címkéjének folytatása: A1 → A2. */
function nextLabel() {
  const used = new Set(state.seats.map((s) => s.label));
  const last = (selected?.list === "seats" ? item() : state.seats.at(-1))?.label ?? "";
  const [, prefix, number] = last.match(/^(.*?)(\d+)$/) ?? [null, last, 0];
  for (const start of [prefix, ""]) {
    for (let n = Number(number) + 1; `${start}${n}`.length <= 6; n++) {
      if (!used.has(`${start}${n}`)) return `${start}${n}`;
    }
  }
  return "";
}

/** A színezett terület minden más alá kerül, a többi elem a tetejére. */
function add(element) {
  const list = element.tag ? "shapes" : "seats";
  const i = element.class === "zone" ? 0 : state[list].length;
  state[list].splice(i, 0, element);
  selected = { list, i };
}

function place(name, x, y) {
  const { make, size } = TOOLS[name];
  add(moved(size(make(snap(x), snap(y))), 0, 0));
}

function remove() {
  const s = item();
  if (!s) return;
  if (s.reserved) {
    say(`A(z) ${s.label} helyre már volt foglalás, ezért nem törölhető. Állítsd inaktívra!`);
    return;
  }
  state[selected.list].splice(selected.i, 1);
  selected = null;
  commit();
  say(`Törölve: ${describe(s)}.`);
  canvas.focus({ preventScroll: true });
}

/* ---------- Megjelenítés ---------- */

function svg(tag, attributes, ...children) {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  node.append(...children);
  return node;
}

function describe(s) {
  if (!s.tag) return `${s.label} hely${s.active ? "" : ", inaktív"}`;
  if (s.tag === "text") return `felirat: ${s.text}`;
  if (s.tag === "circle" && s.class === "table") return "kerek asztal";
  return CLASS_NAMES[s.class] ?? "elem";
}

function shapeNode(s, className) {
  const attributes = className ? { class: className } : {};
  for (const name of NUMBERS[s.tag]) if (name in s) attributes[name] = s[name];
  return svg(s.tag, attributes, ...(s.tag === "text" ? [s.text] : []));
}

function itemNode(list, s, i) {
  const current = same(selected, { list, i });
  const group = (className, ...children) => svg("g", {
    "data-list": list, "data-i": i, class: `item ${className}`,
    tabindex: 0, role: "button", "aria-label": describe(s), "aria-pressed": current,
  }, ...children);
  if (list === "shapes") {
    const nodes = [shapeNode(s, s.class)];
    // A vékony vonalak egy átlátszó, széles másolattal foghatók meg.
    const thin = s.class === "wall" || s.class === "window";
    if (s.tag !== "text") nodes.push(shapeNode(s, thin ? "hit line" : "hit"));
    return group(current ? "current" : "", ...nodes);
  }
  return group(`seat${s.active ? "" : " taken"}${current ? " selected" : ""}`,
    svg("rect", { x: s.x - SEAT.dx, y: s.y - SEAT.dy, width: 40, height: 32, rx: 6 }),
    svg("text", { x: s.x, y: s.y + 4, "text-anchor": "middle" }, s.label));
}

function render() {
  const focused = canvas !== document.activeElement && canvas.contains(document.activeElement);
  $("shapes").replaceChildren(...state.shapes.map((s, i) => itemNode("shapes", s, i)));
  $("seats").replaceChildren(...state.seats.map((s, i) => itemNode("seats", s, i)));
  const s = item();
  $("handles").replaceChildren(...(s ? handles(s) : []).map(([name, cx, cy]) =>
    svg("circle", { cx, cy, r: 6, "data-handle": name })));
  $("undo").disabled = !past.length;
  $("redo").disabled = !future.length;
  $("remove").disabled = !s;
  renderPanel(s);
  if (focused) focusItem();
}

function focusItem() {
  const node = selected
    && canvas.querySelector(`[data-list="${selected.list}"][data-i="${selected.i}"]`);
  (node || canvas).focus({ preventScroll: true });
}

function renderPanel(s) {
  const panel = $("panel");
  panel.hidden = !s;
  $("panel-empty").hidden = Boolean(s);
  $("panel-title").textContent = s ? describe(s).replace(/^./u, (c) => c.toUpperCase()) : "Elem";
  if (!s) return;
  for (const row of panel.querySelectorAll("[data-for]")) row.hidden = !(row.dataset.for in s);
  for (const input of panel.querySelectorAll("[data-field]")) {
    input.value = s[input.dataset.field] ?? "";
  }
  for (const input of panel.querySelectorAll("[data-feature]")) {
    input.checked = s.features?.includes(input.dataset.feature) ?? false;
  }
  $("f-active").checked = Boolean(s.active);
}

function setTool(name) {
  tool = name;
  root.dataset.tool = name;
  for (const button of root.querySelectorAll("button[data-tool]")) {
    button.setAttribute("aria-pressed", button.dataset.tool === name);
  }
  $("insert").disabled = name === "select";
}

/* ---------- Egér és érintés ---------- */

function point(event) {
  const p = new DOMPoint(event.clientX, event.clientY)
    .matrixTransform(canvas.getScreenCTM().inverse());
  return [p.x, p.y];
}

canvas.addEventListener("pointerdown", (event) => {
  if (event.button !== 0 || drag) return;
  // A panelen épp írt érték mentése, mielőtt a kijelölés változik.
  if (!canvas.contains(document.activeElement)) document.activeElement?.blur();
  const [x, y] = point(event);
  const handle = event.target.dataset.handle;
  const node = event.target.closest(".item");
  if (tool !== "select") {
    drag = { draw: tool };
  } else if (handle && item()) {
    drag = { handle, origin: { ...item() } };
  } else if (node) {
    selected = { list: node.dataset.list, i: Number(node.dataset.i) };
    drag = { origin: { ...item() } };
  } else {
    selected = null;
    render();
    canvas.focus({ preventScroll: true });
    return;
  }
  Object.assign(drag, { x, y, moved: false, pointer: event.pointerId });
  canvas.setPointerCapture(event.pointerId);
  render();
});

// A fókuszt a szerkesztő kezeli, mert a kirajzolás lecseréli az elemeket.
canvas.addEventListener("mousedown", (event) => event.preventDefault());

canvas.addEventListener("pointermove", (event) => {
  if (event.pointerId !== drag?.pointer) return;
  const [x, y] = point(event);
  // A kis remegés még kattintásnak számít.
  if (!drag.moved && Math.hypot(x - drag.x, y - drag.y) < 4) return;
  drag.moved = true;
  if (!drag.origin) {
    const { make, handle } = TOOLS[drag.draw];
    add(moved(make(snap(drag.x), snap(drag.y)), 0, 0));
    drag.handle = handle;
    drag.origin = { ...item() };
  }
  state[selected.list][selected.i] = drag.handle
    ? resized(drag.origin, drag.handle, x, y)
    : moved(drag.origin, x - drag.x, y - drag.y);
  render();
});

canvas.addEventListener("pointerup", (event) => {
  if (event.pointerId !== drag?.pointer) return;
  const { draw, origin, x, y } = drag;
  drag = null;
  if (draw && !origin) place(draw, x, y);
  finish(draw);
});

canvas.addEventListener("pointercancel", (event) => {
  if (event.pointerId !== drag?.pointer) return;
  drag = null;
  restore();
  render();
});

/** Egy húzás vagy beszúrás (`added`: az eszköz neve) lezárása. */
function finish(added) {
  const s = item();
  // Nulla hosszúságú vonal nem maradhat a rajzon.
  if (s?.tag === "line" && s.x1 === s.x2 && s.y1 === s.y2) {
    state.shapes.splice(selected.i, 1);
    selected = null;
  }
  commit();
  if (added && item()) say(`Hozzáadva: ${describe(item())}.`);
  // Helyből általában több kell egymás után, ezért az az eszköz marad.
  if (added && added !== "seat") setTool("select");
  if (added === "text") $("f-text").select();
  else focusItem();
}

/* ---------- Billentyűzet és gombok ---------- */

canvas.addEventListener("focusin", (event) => {
  const node = event.target.closest(".item");
  if (!node || drag) return;
  const ref = { list: node.dataset.list, i: Number(node.dataset.i) };
  if (same(ref, selected)) return;
  selected = ref;
  render();
});

const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

/** A következő rácspont a nyíl irányában, rácson kívülről indulva is. */
const snapAlong = ([dx, dy]) => (value) =>
  (dx + dy > 0 ? Math.floor(value / GRID) : Math.ceil(value / GRID)) * GRID;

root.addEventListener("keydown", (event) => {
  if (event.target.matches("input, textarea") || drag) return;
  const key = event.key.toLowerCase();
  const arrow = ARROWS[event.key];
  if ((event.ctrlKey || event.metaKey) && (key === "z" || key === "y")) {
    event.preventDefault();
    if (key === "y" || event.shiftKey) travel(future, past);
    else travel(past, future);
  } else if (event.key === "Escape") {
    setTool("select");
  } else if (!canvas.contains(event.target) || !item()) {
    // A többi billentyű csak a rajzon kijelölt elemre vonatkozik.
  } else if (arrow) {
    event.preventDefault();
    const step = event.shiftKey ? 1 : GRID;
    state[selected.list][selected.i] = moved(
      item(), arrow[0] * step, arrow[1] * step, event.shiftKey ? round : snapAlong(arrow));
    commit();
  } else if (event.key === "Delete" || event.key === "Backspace") {
    event.preventDefault();
    remove();
  }
});

for (const button of root.querySelectorAll("button[data-tool]")) {
  button.addEventListener("click", () => setTool(button.dataset.tool));
}
$("insert").addEventListener("click", () => {
  const name = tool;
  place(name, WIDTH / 2, HEIGHT / 2);
  finish(name);
});
$("undo").addEventListener("click", () => travel(past, future));
$("redo").addEventListener("click", () => travel(future, past));
$("remove").addEventListener("click", remove);

/* ---------- Elem panel, SVG-kód, mentés ---------- */

$("panel").addEventListener("change", ({ target }) => {
  const s = item();
  if (!s) return;
  const { field, feature } = target.dataset;
  if (feature) {
    s.features = target.checked
      ? [...s.features, feature]
      : s.features.filter((f) => f !== feature);
  } else if (target === $("f-active")) {
    s.active = target.checked;
  } else if (field === "label" || field === "text") {
    s[field] = target.value.trim() || s[field];
  } else if (target.value !== "") {
    const horizontal = /x|width/.test(field);
    let min = ["width", "height", "r"].includes(field) ? 1 : 0;
    let max = horizontal ? WIDTH : HEIGHT;
    if (!s.tag) {
      min = horizontal ? SEAT.dx : SEAT.dy;
      max -= min;
    }
    s[field] = round(clamp(target.valueAsNumber, min, max));
  }
  commit();
});

codeField.addEventListener("change", () => {
  const shapes = parsePlan(codeField.value);
  codeField.setCustomValidity(
    shapes ? "" : "Hibás SVG-kód. Használható: rect, line, circle, text.");
  if (!shapes) {
    dirty = true;
    codeField.reportValidity();
    return;
  }
  state.shapes = shapes;
  selected = null;
  commit();
});
// Hibát a böngésző csak látható mezőhöz tud kiírni.
codeField.addEventListener("invalid", () => { $("code").open = true; });

$("plan-form").addEventListener("submit", () => { dirty = false; });
addEventListener("beforeunload", (event) => { if (dirty) event.preventDefault(); });

canvas.setAttribute("tabindex", "-1");
render();
