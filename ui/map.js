// The access map. A sector is an area. A ring is the reach of the access: the
// farther from the center, the more of the Mac an assistant can use. A dot is a group
// of entries: its size is the number of entries, its color is the highest risk.

import { h, s, items } from "./dom.js";
import { APPS, AREAS, REACH, REACH_NAME, RISK, RISK_NAME, both, rank, say } from "./words.js";

const WIDTH = 720;
const HEIGHT = 496;
const CX = WIDTH / 2;
const CY = 230;
/** The borders of the four rings. */
const RINGS = [34, 90, 134, 178, 222];
/** The open part at the top has the names of the rings. */
const OPEN = 44;
const GAP = 1.2;

const point = (radius, angle) => {
  const a = ((angle - 90) * Math.PI) / 180;
  return [CX + radius * Math.cos(a), CY + radius * Math.sin(a)];
};

function sector(from, to, inner, outer) {
  const [x1, y1] = point(outer, from);
  const [x2, y2] = point(outer, to);
  const [x3, y3] = point(inner, to);
  const [x4, y4] = point(inner, from);
  return `M${x1} ${y1}A${outer} ${outer} 0 0 1 ${x2} ${y2}L${x3} ${y3}A${inner} ${inner} 0 0 0 ${x4} ${y4}Z`;
}

function arc(radius, from, to) {
  const [x1, y1] = point(radius, from);
  const [x2, y2] = point(radius, to);
  return `M${x1} ${y1}A${radius} ${radius} 0 1 1 ${x2} ${y2}`;
}

/** Moves the dots of one cell apart, but keeps them in the cell. */
function place(dots, from, to, inner, outer) {
  const middle = (from + to) / 2;
  const half = (((to - from) / 2) * Math.PI) / 180;
  const done = dots.map((d, i) => ({ ...d, x: (inner + outer) / 2 + (i % 2 ? i : -i), y: i % 3 }));
  let overlap = 0;
  for (let step = 0; step < 200; step++) {
    overlap = 0;
    for (const [i, a] of done.entries()) {
      for (const b of done.slice(i + 1)) {
        const distance = Math.hypot(b.x - a.x, b.y - a.y) || 1;
        const push = a.r + b.r + 3 - distance;
        if (push <= 0) continue;
        overlap = Math.max(overlap, push);
        const [dx, dy] = [((b.x - a.x) / distance) * (push / 2), ((b.y - a.y) / distance) * (push / 2)];
        Object.assign(a, { x: a.x - dx, y: a.y - dy });
        Object.assign(b, { x: b.x + dx, y: b.y + dy });
      }
    }
    if (overlap < 0.5) break;
    for (const d of done) {
      const radius = Math.min(Math.max(Math.hypot(d.x, d.y), inner + d.r + 2), outer - d.r - 2);
      const side = Math.max(0, half - (d.r + 1) / radius);
      const angle = Math.min(Math.max(Math.atan2(d.y, d.x), -side), side);
      Object.assign(d, { x: radius * Math.cos(angle), y: radius * Math.sin(angle) });
    }
  }
  const dotsAt = done.map((d) => {
    const [x, y] = point(Math.hypot(d.x, d.y), middle + (Math.atan2(d.y, d.x) * 180) / Math.PI);
    return { ...d, x, y };
  });
  return { dots: dotsAt, overlap };
}

/** Makes one dot for each group and reach. */
function dotsOf(findings) {
  const groups = new Map();
  for (const f of findings) {
    const key = `${f.area}|${f.reach}|${f.group}`;
    const g = groups.get(key) ?? { area: f.area, reach: f.reach, group: f.group, count: 0, risk: "low", apps: new Set() };
    g.count++;
    f.apps.forEach((a) => g.apps.add(APPS[a].name));
    if (rank(RISK, f.risk) > rank(RISK, g.risk)) g.risk = f.risk;
    groups.set(key, g);
  }
  return [...groups.values()]
    .sort((a, b) => b.count - a.count);
}

const sectorOf = (i, open) => {
  const step = (360 - open) / Object.keys(AREAS).length;
  return [open / 2 + i * step + GAP, open / 2 + (i + 1) * step - GAP];
};

/** Gives all dots a place. If a cell is too full, all large dots become
 * smaller, so that you can still compare the sizes. */
function layout(groups, open) {
  for (let scale = 1.7; ; scale -= 0.1) {
    const sized = groups.map((g) => ({ ...g, r: Math.min(3.6 + Math.sqrt(g.count) * scale, 15) }));
    const cells = Object.keys(AREAS).flatMap((area, i) =>
      REACH.map((reach, ring) => place(sized.filter((d) => d.area === area && d.reach === reach), ...sectorOf(i, open), RINGS[ring], RINGS[ring + 1])),
    );
    if (scale <= 0.3 || cells.every((c) => c.overlap < 1.5)) return cells.flatMap((c) => c.dots);
  }
}

/** The large map has names. The small one, on the home page, has no names and no open part. */
export function accessMap(findings, { open, tip, small = false, still = false }) {
  const gap = small ? 0 : OPEN;
  const dots = layout(dotsOf(findings), gap);
  const parts = [];
  const hide = () => tip(null);
  const button = (label, action, content) => {
    // In the simple mode the map is only a picture.
    if (still) return null;
    const show = content && ((e) => tip(e.currentTarget, content()));
    return {
      tabindex: 0,
      role: "button",
      "aria-label": label,
      onclick: action,
      onkeydown: (e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), action()),
      onmouseenter: show,
      onfocus: show,
      onmouseleave: hide,
      onblur: hide,
    };
  };

  for (const [i, [area, { name }]] of Object.entries(AREAS).entries()) {
    const [from, to] = sectorOf(i, gap);
    const mine = findings.filter((f) => f.area === area);
    const farthest = Math.max(-1, ...mine.map((f) => rank(REACH, f.reach)));
    const high = mine.filter((f) => f.risk === "high").length;
    const count = mine.length === 0 ? "No items" : high ? `${mine.length}, ${high} high risk` : `${mine.length}`;
    const [lx, ly] = point(RINGS[4] + 16, (from + to) / 2);
    const down = ly > CY + 150 ? 8 : ly < CY - 150 ? -6 : 0;
    const anchor = lx > CX + 40 ? "start" : lx < CX - 40 ? "end" : "middle";
    parts.push(
      s(
        "g.sector",
        button(
          mine.length === 0 ? `${name}: no items` : `${name}: ${items(mine.length)}, up to ${REACH_NAME[REACH[farthest]].toLowerCase()}`,
          () => open(area),
          small && (() => [h("strong", null, name), h("span", null, count)]),
        ),
        s("path.base", { d: sector(from, to, RINGS[0], RINGS[4]) }),
        farthest >= 0 && s("path.reach", { d: sector(from, to, RINGS[0], RINGS[farthest + 1]) }),
        !small && s("text.name", { x: lx, y: ly + down, "text-anchor": anchor }, name),
        !small && s("text.number", { x: lx, y: ly + 15 + down, "text-anchor": anchor }, count),
      ),
    );
  }
  for (const d of dots) {
    const extent = REACH_NAME[d.reach];
    const dot = s(
      `g.dot.${d.risk}`,
      button(`${d.group}: ${items(d.count)}. ${extent}. ${RISK_NAME[d.risk]}.`, () => open(d.area, d.group), () => [
        h("strong", null, d.group),
        h("span", null, both([...d.apps])),
        h("span", null, `${items(d.count)}, ${extent.toLowerCase()}`),
        h(`span.risk.${d.risk}`, null, RISK_NAME[d.risk]),
      ]),
      s("circle.target", { cx: d.x, cy: d.y, r: Math.max(d.r + 4, 12) }),
      s("circle.mark", { cx: d.x, cy: d.y, r: d.r }),
    );
    // The dots appear from the center to the edge.
    dot.style.setProperty("--wait", `${rank(REACH, d.reach) * 110 + 80}ms`);
    parts.push(dot);
  }

  const edge = RINGS[4] + 4;
  return s(
    small ? "svg.map.small" : "svg.map",
    { viewBox: small ? `${CX - edge} ${CY - edge} ${edge * 2} ${edge * 2}` : `0 0 ${WIDTH} ${HEIGHT}`, role: still ? "presentation" : "group", "aria-label": still ? null : "Access map", "aria-hidden": still ? "true" : null },
    parts,
    RINGS.slice(1).map((r) => (small ? s("circle.ring", { cx: CX, cy: CY, r }) : s("path.ring", { d: arc(r, OPEN / 2 + GAP, 360 - OPEN / 2 - GAP) }))),
    !small && REACH.map((reach, i) => s("text.scale", { x: CX, y: CY - (RINGS[i] + RINGS[i + 1]) / 2 + 4, "text-anchor": "middle" }, REACH_NAME[reach])),
    s("circle.core", { cx: CX, cy: CY, r: RINGS[0] - 6 }),
    s(say("{ai}").length < 3 ? "text.core-name.short" : "text.core-name", { x: CX, y: CY + (say("{ai}").length < 3 ? 6 : 4), "text-anchor": "middle" }, say("{ai}")),
  );
}

/** The radar on the scan page. */
export const radar = () =>
  h(
    "div.radar",
    { "aria-hidden": "true" },
    h("div.beam"),
    s("svg", { viewBox: "0 0 200 200" }, [96, 72, 48, 24].map((r) => s("circle.ring", { cx: 100, cy: 100, r })), s("circle.core", { cx: 100, cy: 100, r: 9 })),
  );
