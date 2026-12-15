// Helyszerkesztő: kattintás az alaprajzon → x/y mezők és jelölő.
// JavaScript nélkül a koordináták kézzel adhatók meg (ADR-0005).
const plan = document.getElementById("seat-plan");
const marker = document.getElementById("seat-marker");
const [x, y, label] = ["x", "y", "label"].map((id) => document.getElementById(id));
const GRID = 5;

const snap = (value, input) =>
  Math.min(Math.max(Math.round(value / GRID) * GRID, input.min), input.max);

function draw() {
  const valid = x.value !== "" && y.value !== "";
  marker.classList.toggle("hidden", !valid);
  if (valid) marker.setAttribute("transform", `translate(${x.value} ${y.value})`);
  marker.querySelector("text").textContent = label.value;
}

plan.addEventListener("click", (event) => {
  if (event.target.closest("a")) return; // meglévő hely: szerkesztés
  const point = new DOMPoint(event.clientX, event.clientY)
    .matrixTransform(plan.getScreenCTM().inverse());
  x.value = snap(point.x, x);
  y.value = snap(point.y, y);
  draw();
  if (!label.value) label.focus({ preventScroll: true });
});

for (const input of [x, y, label]) input.addEventListener("input", draw);
