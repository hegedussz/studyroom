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

/** Az `origin` eltolva úgy, hogy a vele mozgó helyekkel (`along`) együtt a rajzterületen
    belül maradjon; csak a mozgás irányában igazít rácsra. */
function moved(origin, dx, dy, snapTo = snap, along = []) {
  const ax = origin.x ?? origin.x1 ?? origin.cx;
  const ay = origin.y ?? origin.y1 ?? origin.cy;
  const boxes = [origin, ...along].map(bounds);
  const [left, top] = [0, 1].map((side) => Math.min(...boxes.map((b) => b[side])));
  const [right, bottom] = [2, 3].map((side) => Math.max(...boxes.map((b) => b[side])));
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

/* ---------- Asztalok helyei ---------- */

// Az asztal helyeit a távolságuk jelöli ki, külön kapcsolatot nem tárolunk.
const REACH = 30;
const MAX_SEATS = 60;
const GAP = { x: SEAT.dx + 4, y: SEAT.dy + 4 };
const PITCH = { x: 2 * SEAT.dx + 5, y: 2 * SEAT.dy + 5 };

const isTable = (s) => s?.class === "table" && (s.tag === "rect" || s.tag === "circle");
const overlap = (a, b) =>
  Math.abs(a.x - b.x) < 2 * SEAT.dx && Math.abs(a.y - b.y) < 2 * SEAT.dy;

function distance(table, { x, y }) {
  if (table.tag === "circle") return Math.max(0, Math.hypot(x - table.cx, y - table.cy) - table.r);
  const [left, top, right, bottom] = bounds(table);
  return Math.hypot(Math.max(left - x, 0, x - right), Math.max(top - y, 0, y - bottom));
}

/** A helyhez legközelebbi asztal indexe, vagy -1. */
function tableAt(seat) {
  let best = -1;
  let least = REACH;
  state.shapes.forEach((s, i) => {
    const d = isTable(s) ? distance(s, seat) : Infinity;
    if (d < least) [best, least] = [i, d];
  });
  return best;
}

const seatsAt = (i) => state.seats.filter((s) => tableAt(s) === i);
const byPosition = (a, b) => a.y - b.y || a.x - b.x;

/** `n` hely egyenletesen az asztal körül, vagy `null`, ha nem férnek el. */
function layout(table, n) {
  const spots = [];
  const spot = (x, y) => spots.push({ x: Math.round(x), y: Math.round(y) });
  if (table.tag === "circle") {
    for (let i = 0; i < n; i++) {
      const angle = (2 * Math.PI * i) / n - Math.PI / 2;
      spot(table.cx + (table.r + GAP.x) * Math.cos(angle),
        table.cy + (table.r + GAP.y) * Math.sin(angle));
    }
  } else {
    const [left, top, right, bottom] = bounds(table);
    const side = (from, to, pitch, put) => ({
      fits: Math.max(1, Math.floor((to - from + 10) / pitch)),
      fill(k) {
        const step = Math.max((to - from) / k, pitch);
        for (let i = 0; i < k; i++) put((from + to) / 2 + (i - (k - 1) / 2) * step);
      },
    });
    const pairs = [
      [side(left, right, PITCH.x, (x) => spot(x, top - GAP.y)),
        side(left, right, PITCH.x, (x) => spot(x, bottom + GAP.y))],
      [side(top, bottom, PITCH.y, (y) => spot(left - GAP.x, y)),
        side(top, bottom, PITCH.y, (y) => spot(right + GAP.x, y))],
    ];
    // Először a hosszabb oldalak telnek meg.
    if (bottom - top > right - left) pairs.reverse();
    let rest = n;
    for (const [a, b] of pairs) {
      const here = Math.min(rest, 2 * a.fits);
      a.fill(Math.ceil(here / 2));
      b.fill(Math.floor(here / 2));
      rest -= here;
    }
    if (rest) return null;
  }
  const crowded = spots.some((a, i) => spots.slice(0, i).some((b) => overlap(a, b)));
  return crowded ? null : spots.sort(byPosition);
}

/** Kitehető-e a hely a `table` indexű asztalhoz a többi hely mellé? */
function vacant(spot, table, others) {
  const [left, top, right, bottom] = bounds(spot);
  return left >= 0 && top >= 0 && right <= WIDTH && bottom <= HEIGHT
    && tableAt(spot) === table && !others.some((s) => overlap(s, spot));
}

/** Az egyenletes elrendezés, ha a rajz többi részétől is elfér. */
function freeLayout(i, n, own) {
  const others = state.seats.filter((s) => !own.includes(s));
  const spots = layout(state.shapes[i], n);
  return spots?.every((spot) => vacant(spot, i, others)) ? spots : null;
}

/** A szerkesztő rendezte-e el a helyeket, vagyis egyiket sem húzták odébb? */
function isEven(table, own) {
  const spots = own.every((s) => s.active) && layout(table, own.length);
  return Boolean(spots) && [...own].sort(byPosition).every((s, i) =>
    Math.abs(s.x - spots[i].x) <= 1 && Math.abs(s.y - spots[i].y) <= 1);
}

function spread(own, spots) {
  [...own].sort(byPosition).forEach((s, i) => Object.assign(s, spots[i]));
}

/** Hova kerüljön `more` új hely? Kézzel elrendezett helyek mellett csak a réseket tölti ki. */
function roomFor(i, own, more) {
  const even = isEven(state.shapes[i], own) && freeLayout(i, own.length + more, own);
  if (even) return { all: even };
  for (let n = MAX_SEATS; n; n--) {
    const spots = layout(state.shapes[i], n);
    if (!spots) continue;
    const free = spots.filter((spot) => vacant(spot, i, state.seats));
    return free.length >= more ? { extra: free.slice(0, more) } : null;
  }
  return null;
}

/** Az `i` indexű asztal foglalható helyeinek száma legyen `count`; hiba esetén üzenetet ad. */
function setSeatCount(i, count) {
  const table = state.shapes[i];
  const own = seatsAt(i);
  const active = own.filter((s) => s.active);
  if (count < active.length) {
    const even = isEven(table, own);
    // Amelyikre már volt foglalás, az csak inaktív lehet, ezért az marad a végére.
    const last = active.reverse().sort((a, b) => a.reserved - b.reserved);
    for (const seat of last.slice(0, active.length - count)) {
      if (seat.reserved) seat.active = false;
      else state.seats.splice(state.seats.indexOf(seat), 1);
    }
    const left = seatsAt(i);
    const spots = even && left.every((s) => s.active) && freeLayout(i, left.length, left);
    if (spots) spread(left, spots);
    return "";
  }
  const before = JSON.stringify(state.seats);
  let more = count - active.length;
  for (const seat of own.filter((s) => !s.active)) {
    if (more && !state.seats.some((s) => s.active && overlap(s, seat))) {
      seat.active = true;
      more--;
    }
  }
  if (!more) return "";
  const room = roomFor(i, own, more);
  if (!room) {
    let fits = more - 1;
    while (fits && !roomFor(i, own, fits)) fits--;
    state.seats = JSON.parse(before);
    return `Ehhez az asztalhoz nem fér el ${count} hely, most legfeljebb ${count - more + fits}. Nagyítsd meg az asztalt, vagy húzd távolabb a többi elemtől!`;
  }
  const features = own.length
    ? own[0].features.filter((f) => own.every((s) => s.features.includes(f))) : [];
  let label = own.at(-1)?.label;
  for (let k = 0; k < more; k++) {
    label = nextLabel(label);
    const seat = { id: null, label, x: 0, y: 0, features: [...features], active: true, reserved: false };
    if (room.extra) Object.assign(seat, room.extra[k]);
    state.seats.push(seat);
    own.push(seat);
  }
  // Az új helyek a meglévők után jönnek, így a címkék sorrendje megmarad.
  if (room.all) {
    const old = own.slice(0, -more).sort(byPosition);
    [...old, ...own.slice(-more)].forEach((s, k) => Object.assign(s, room.all[k]));
  }
  return "";
}

/** A kijelölt elem a helyeivel együtt, a módosítás előtti állapotban. */
function grab() {
  const origin = { ...item() };
  if (selected.list !== "shapes" || !isTable(origin)) return { origin, along: [], even: false };
  const own = seatsAt(selected.i);
  return {
    origin,
    along: own.map((s) => ({ i: state.seats.indexOf(s), x: s.x, y: s.y })),
    even: own.length > 0 && isEven(origin, own),
  };
}

function moveTo({ origin, along }, dx, dy, snapTo) {
  const next = moved(origin, dx, dy, snapTo, along);
  const [fromX, fromY] = bounds(origin);
  const [toX, toY] = bounds(next);
  state[selected.list][selected.i] = next;
  for (const { i, x, y } of along) {
    Object.assign(state.seats[i], { x: round(x + toX - fromX), y: round(y + toY - fromY) });
  }
}

/** Átméretezéskor az egyenletesen elrendezett helyek követik az asztal szélét. */
function resizeTo({ along, even }, next) {
  state[selected.list][selected.i] = next;
  if (!even) return;
  const own = along.map(({ i }) => state.seats[i]);
  const spots = freeLayout(selected.i, own.length, own);
  if (spots) spread(own, spots);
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

/** A megadott, a kijelölt vagy a legutóbbi hely címkéjének folytatása: A1 → A2. */
function nextLabel(after) {
  const used = new Set(state.seats.map((s) => s.label));
  const last = after
    ?? (selected?.list === "seats" ? item() : state.seats.at(-1))?.label ?? "";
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
  const kept = isTable(s) && seatsAt(selected.i).length;
  state[selected.list].splice(selected.i, 1);
  selected = null;
  commit();
  say(`Törölve: ${describe(s)}.${kept ? " A helyei megmaradtak." : ""}`);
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
  const linked = selected?.list === "shapes" && isTable(item()) && tableAt(s) === selected.i;
  return group(
    `seat${s.active ? "" : " taken"}${current ? " selected" : ""}${linked ? " linked" : ""}`,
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
  // Az asztal jellemzői a helyeié: ami csak egy részükre igaz, az félig bejelölt.
  const table = isTable(s);
  const seats = table ? seatsAt(selected.i) : [s].filter((seat) => seat.features);
  $("table-seats").hidden = !table;
  $("table-hint").hidden = !table;
  $("table-hint").textContent = seats.length
    ? "Az asztal minden helyére érvényes." : "Előbb add meg a helyek számát.";
  $("f-count").value = seats.filter((seat) => seat.active).length;
  $("count-error").textContent = "";
  $("features").hidden = !table && !seats.length;
  $("features").disabled = !seats.length;
  for (const input of panel.querySelectorAll("[data-feature]")) {
    const having = seats.filter((seat) => seat.features.includes(input.dataset.feature)).length;
    input.checked = having > 0 && having === seats.length;
    input.indeterminate = having > 0 && having < seats.length;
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
    drag = { handle, ...grab() };
  } else if (node) {
    selected = { list: node.dataset.list, i: Number(node.dataset.i) };
    drag = grab();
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
    // Az új asztal nem viszi magával a már ott lévő helyeket.
    Object.assign(drag, { origin: { ...item() }, along: [], even: false });
  }
  if (drag.handle) resizeTo(drag, resized(drag.origin, drag.handle, x, y));
  else moveTo(drag, x - drag.x, y - drag.y);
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
    moveTo(grab(), arrow[0] * step, arrow[1] * step, event.shiftKey ? round : snapAlong(arrow));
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
  let error = "";
  if (feature) {
    for (const seat of isTable(s) ? seatsAt(selected.i) : [s]) {
      seat.features = seat.features.filter((f) => f !== feature);
      if (target.checked) seat.features.push(feature);
    }
  } else if (target === $("f-count")) {
    const count = target.valueAsNumber;
    error = Number.isInteger(count) && count >= 0 && count <= MAX_SEATS
      ? setSeatCount(selected.i, count)
      : `0 és ${MAX_SEATS} közötti egész számot adj meg!`;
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
    const value = round(clamp(target.valueAsNumber, min, max));
    if (!isTable(s)) s[field] = value;
    else if (/x$/.test(field) && field !== "rx") moveTo(grab(), value - s[field], 0, round);
    else if (/y$/.test(field)) moveTo(grab(), 0, value - s[field], round);
    else resizeTo(grab(), { ...s, [field]: value });
  }
  commit();
  $("count-error").textContent = error;
  delete $("count-error").dataset.seen;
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

$("plan-form").addEventListener("submit", (event) => {
  // Az épp elutasított helyszám ne vesszen el szó nélkül; újabb kattintásra nélküle ment.
  if ($("count-error").textContent && !$("count-error").dataset.seen) {
    event.preventDefault();
    $("count-error").dataset.seen = "1";
    $("f-count").focus();
    return;
  }
  dirty = false;
});
addEventListener("beforeunload", (event) => { if (dirty) event.preventDefault(); });

canvas.setAttribute("tabindex", "-1");
render();
