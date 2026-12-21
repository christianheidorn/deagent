// Small helpers that make page elements. Text from the scan can come from any
// project file, so it always goes into the page as text and never as HTML.

const SVG = "http://www.w3.org/2000/svg";

function fill(el, props, children) {
  for (const [name, value] of Object.entries(props ?? {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith("on")) el.addEventListener(name.slice(2), value);
    else if (name in el && !(el instanceof SVGElement) && !name.includes("-")) el[name] = value;
    else el.setAttribute(name, value === true ? "" : value);
  }
  el.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}

/** h("div.row.high", { title: "x" }, "text", child) */
export function h(spec, props, ...children) {
  const [tag, ...classes] = spec.split(".");
  const el = document.createElement(tag || "div");
  if (classes.length) el.className = classes.join(" ");
  return fill(el, props, children);
}

export function s(spec, props, ...children) {
  const [tag, ...classes] = spec.split(".");
  const el = document.createElementNS(SVG, tag);
  if (classes.length) el.setAttribute("class", classes.join(" "));
  return fill(el, props, children);
}

const ICONS = {
  home: ["M2.2 7.300 8 2.200l5.800 5.100v6.300H9.700V9.700H6.300v3.900H2.200z"],
  check: ["M8 1.600 13.400 3.600v4c0 3.200-2.200 5.600-5.400 6.800-3.200-1.200-5.400-3.600-5.400-6.800v-4z", "m5.500 7.800 1.800 1.800 3.200-3.300"],
  map: ["M8 14.200a6.200 6.200 0 1 0 0-12.400 6.200 6.200 0 0 0 0 12.400Z", "M8 10.800a2.800 2.800 0 1 0 0-5.600 2.800 2.800 0 0 0 0 5.600Z", "M8 1.800v3.400"],
  refresh: ["M13.600 8a5.600 5.600 0 1 1-1.700-4", "M13.700 1.700v2.900h-2.900"],
  file: ["M3.400 1.800h5.400l3.800 3.800v8.600H3.400z", "M8.700 1.900v3.800h3.800"],
  pencil: ["m2.400 13.600.7-3 8-8 2.300 2.300-8 8z", "m9.500 4.200 2.300 2.300"],
  globe: ["M8 14.200a6.200 6.200 0 1 0 0-12.400 6.200 6.200 0 0 0 0 12.400Z", "M1.900 8h12.200M8 1.800c1.700 1.700 2.500 3.900 2.500 6.200S9.700 12.500 8 14.200C6.300 12.500 5.500 10.300 5.500 8S6.300 3.500 8 1.800Z"],
  cursor: ["m2.800 2.600 10.400 4.100-4.500 1.900-1.900 4.500z", "m9 9 4 4"],
  mic: ["M8 1.800a2 2 0 0 1 2 2v3.800a2 2 0 0 1-4 0V3.800a2 2 0 0 1 2-2Z", "M3.700 7.400a4.300 4.300 0 0 0 8.600 0M8 11.700v2.500"],
  person: ["M8 7.600a2.700 2.700 0 1 0 0-5.400 2.700 2.700 0 0 0 0 5.400Z", "M2.800 13.800c.4-2.700 2.400-4.300 5.200-4.300s4.800 1.600 5.200 4.300"],
  alert: ["M8 2.200 14.400 13.400H1.600z", "M8 6.500v3.100M8 11.600v.1"],
  undo: ["M5.200 2.800 2.200 5.800l3 3", "M2.400 5.800h7a4 4 0 0 1 0 8H5.600"],
  clean: ["M7 2.400 8.300 6.700 12.600 8 8.300 9.300 7 13.600 5.700 9.300 1.400 8l4.300-1.300z", "M12.600 1.800v3M11.100 3.300h3"],
  hand: ["M4.700 8.400V4a1 1 0 0 1 2 0v3.200V2.800a1 1 0 0 1 2 0v4.400V3.600a1 1 0 0 1 2 0v4.200V5.800a1 1 0 0 1 2 0v4c0 2.600-1.600 4.400-4.200 4.400-2 0-3-.8-3.900-2.400L2.900 8.900c-.5-1 .8-1.700 1.400-.9z"],
  lock: ["M3.200 7.200h9.600v6.600H3.200z", "M5.200 7.200V5a2.800 2.800 0 0 1 5.600 0v2.200"],
  all: ["M5.5 4h8.7M5.5 8h8.7M5.5 12h8.7", "M2 4h.6M2 8h.6M2 12h.6"],
  programs: ["M8 1.8 13.6 4.900v6.200L8 14.200 2.400 11.100V4.900z", "M2.600 5 8 8l5.400-3M8 8v6"],
  mac: ["M2 3.2h12v7.6H2z", "M6 13.6h4M8 10.8v2.8"],
  folders: ["M1.8 12.8V3.2h4.3l1.5 1.7h6.6v7.9z"],
  commands: ["M1.8 2.8h12.4v10.4H1.8z", "m4.4 6 2.1 2-2.1 2M8.2 10.2h3"],
  connections: ["M5.6 5.6a2.2 2.2 0 1 0-3.1-3.1 2.2 2.2 0 0 0 3.1 3.1ZM13.5 13.5a2.2 2.2 0 1 0-3.1-3.1 2.2 2.2 0 0 0 3.1 3.1Z", "m5.6 5.6 4.8 4.8"],
  automation: ["M8 14.2a6.2 6.2 0 1 0 0-12.4 6.2 6.2 0 0 0 0 12.4Z", "M8 4.6V8l2.4 1.5"],
  extensions: ["M2 2h4.8v4.8H2zM2 9.2h4.8V14H2zM9.2 9.2H14V14H9.2z", "M11.6 2v4.8M9.2 4.4H14"],
  browsers: ["M1.8 2.8h12.4v10.4H1.8z", "M1.8 6h12.4M4 4.4h.4M6 4.4h.4"],
  sign_ins: ["M5.4 13.4a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z", "m7.7 7.9 5.7-5.7M11 4.6l1.9 1.9"],
  history: ["M2.4 4c0-1.2 2.5-2.1 5.6-2.1s5.6.9 5.6 2.1S11.100 6.100 8 6.100 2.400 5.200 2.400 4Z", "M2.400 4v8c0 1.200 2.500 2.100 5.600 2.100s5.600-.9 5.600-2.100V4M2.400 8c0 1.200 2.500 2.100 5.600 2.100s5.600-.9 5.600-2.100"],
  limits: ["M8 1.6 13.400 3.600v4c0 3.200-2.200 5.600-5.400 6.800-3.200-1.200-5.400-3.600-5.400-6.800v-4z"],
  backups: ["M2.200 8a5.800 5.800 0 1 0 1.900-4.300L2.200 5.500", "M2.200 2.200v3.300h3.300M8 5v3.200l2.200 1.300"],
  chevron: ["m6 3.500 4.500 4.500L6 12.500"],
  search: ["M7 11.800a4.800 4.800 0 1 0 0-9.600 4.800 4.800 0 0 0 0 9.600Z", "m10.500 10.500 3.500 3.500"],
  open: ["M9 2.500h4.500V7", "M13.300 2.700 7.500 8.500M11.500 9.500v4h-9v-9h4"],
  settings: ["M2 5h6.800M13.200 5h.8M2 11h.8M7.200 11H14", "M11 7.200a2.200 2.200 0 1 0 0-4.400 2.200 2.200 0 0 0 0 4.400ZM5 13.200a2.200 2.200 0 1 0 0-4.400 2.200 2.200 0 0 0 0 4.400Z"],
  done: ["m3 8.500 3.200 3.200L13 4.800"],
};

export function icon(name) {
  return s(
    "svg.icon",
    { viewBox: "0 0 16 16", "aria-hidden": "true" },
    ICONS[name].map((d) => s("path", { d })),
  );
}

export const plural = (n, one, many = one + "s") => `${n} ${n === 1 ? one : many}`;

export const items = (n) => plural(n, "item");

/** An icon on a dark tile. A tone shows a state in its place. */
export const tile = (name, tone = "") => h(`span.tile${tone && "." + tone}`, { "aria-hidden": "true" }, icon(name));

/** The bar with the number of items for each risk. */
export function riskBar(counts) {
  return h(
    "div.risk-bar",
    { "aria-hidden": "true" },
    counts.filter(([, n]) => n).map(([risk, n]) => {
      const part = h(`i.${risk}`);
      part.style.flexGrow = n;
      return part;
    }),
  );
}
