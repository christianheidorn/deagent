// The start screen. It shows the first scan, so it takes no extra time when the
// scan is slow. When the scan is fast, it stays for a short moment.

import { s } from "./dom.js";

const LEAST = matchMedia("(prefers-reduced-motion: reduce)").matches ? 1200 : 3100;

// The dots in the large switch: the same places at each start, with space between them.
// At the end, the knob is at 210, 210. A dot is behind it or to the right, so no dot stays.
const dots = [];
for (let i = 1; dots.length < 42 && i < 2000; i++) {
  const [a, b, c] = [12.9898, 78.233, 37.719].map((n) => Math.abs(Math.sin(i * n) * 43758.5453) % 1);
  const dot = { x: 40 + a * 590, y: 26 + b * 330, r: 6 + c * 9 };
  const gone = dot.x - dot.r > 210 || Math.hypot(dot.x - 210, dot.y - 210) + dot.r < 165;
  if (gone && dots.every((d) => Math.hypot(d.x - dot.x, d.y - dot.y) > d.r + dot.r + 14)) dots.push(dot);
}
document.getElementById("splash-dots").append(
  ...dots.map(({ x, y, r }, i) => {
    const el = s(`circle.dot.${i % 6 === 0 ? "high" : i % 3 === 0 ? "medium" : "low"}`, { cx: x, cy: y, r });
    el.style.setProperty("--wait", `${200 + ((i * 37) % 60) * 9}ms`);
    return el;
  }),
);

/** Shows the start screen until the work is complete. A click or a key ends the extra time. */
export async function splash(work, on = true) {
  const el = document.getElementById("splash");
  if (!on) return el.remove();
  const under = ["sidebar", "page"].map((id) => document.getElementById(id));
  under.forEach((part) => (part.inert = true));
  const time = new Promise((done) => setTimeout(done, Math.max(0, LEAST - performance.now())));
  const skip = new Promise((done) => ["click", "keydown"].forEach((name) => addEventListener(name, done, { once: true })));
  await Promise.all([work, Promise.race([time, skip])]);
  under.forEach((part) => (part.inert = false));
  document.body.classList.add("arrive");
  el.classList.add("leave");
  setTimeout(() => (el.remove(), document.body.classList.remove("arrive")), 1100);
}
