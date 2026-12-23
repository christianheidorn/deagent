import { checkPage, makeCheck } from "./check.js";
import { h, icon, items, plural, tile } from "./dom.js";
import { aboutPage } from "./about.js";
import { abilities, homePage, meter } from "./home.js";
import { accessMap, radar } from "./map.js";
import { openReset, perform } from "./sheet.js";
import { settingsPage } from "./settings.js";
import { splash } from "./splash.js";
import { useAppearance } from "./theme.js";
import { ACCESS, APP, APPS, AREAS, LINES, REACH, REACH_NAME, RISK, RISK_NAME, aboutPrograms, appName, canPreset, isYours, nameOf, programRank, rank, say, speakOf } from "./words.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const FIRST_ROWS = 8;
/** On a wide window, a panel beside the list shows the details. The styles use the same width. */
const wide = matchMedia("(min-width: 1400px)");
const CLEAR = { focus: null, selected: null, search: "", risk: null, mode: null, type: null, line: null };
/** `only`: the assistant that the pages show, or null for all. `checks`: the answers for each choice. */
/** The simple mode has these pages. A link to another page turns the advanced mode on. */
const SIMPLE = ["home", "check", "backups", "about", "settings"];
const state = { advanced: false, about: null, settings: null, full: null, report: null, only: null, checks: {}, view: "home", scanning: false, step: "", error: null, ...CLEAR };

const grants = () => state.report.findings.filter((f) => f.kind === "grant");
const programs = () => state.report.findings.filter((f) => f.area === "programs");
const canRemove = (f) => f.area === "programs" && f.reset.mode === "auto";

/* ---------- Messages ---------- */

let noticeTimer;
function notice(text) {
  const el = $("notice");
  el.textContent = text;
  el.hidden = false;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (el.hidden = true), 6000);
}

/** Runs a command and shows its error, if there is one. */
async function call(command, args) {
  try {
    return await invoke(command, args);
  } catch (e) {
    notice(String(e));
    return undefined;
  }
}

function tip(target, content) {
  const el = $("tip");
  if (!target) return void (el.hidden = true);
  el.replaceChildren(...content);
  el.hidden = false;
  const at = target.getBoundingClientRect();
  const x = at.left + at.width / 2 - el.offsetWidth / 2;
  const above = at.top - el.offsetHeight - 6;
  el.style.left = `${Math.max(8, Math.min(x, innerWidth - el.offsetWidth - 8))}px`;
  el.style.top = `${above < 8 ? at.bottom + 6 : above}px`;
}

/* ---------- Scan ---------- */

async function scan() {
  if (state.scanning) return;
  Object.assign(state, { scanning: true, error: null, step: "", checks: {} });
  if (state.view === "check") state.view = "home";
  draw();
  try {
    state.full = await invoke("scan");
    if (state.only && (!state.full.apps.includes(state.only) || state.full.apps.length < 2)) state.only = null;
    filter();
  } catch (e) {
    state.error = String(e);
  }
  state.scanning = false;
  draw();
  const { after } = state;
  state.after = null;
  after?.();
}

const reportOf = (only) => ({ ...state.full, only, findings: only ? state.full.findings.filter((f) => f.apps.includes(only)) : state.full.findings });

/** Makes the report for the pages, with the items of the selected assistant. */
function filter() {
  state.report = reportOf(state.only);
  speakOf(state.only ? [state.only] : state.full.apps);
}

/** Shows one assistant, or all with null. */
function show(only) {
  state.only = only;
  state.selected = null;
  filter();
  tip(null);
  draw();
}

/** Tells which assistant an item is for. With one assistant on the page, only the exceptions have a label. */
function label(f) {
  if (state.full.apps.length < 2 || (state.only && f.apps.length === 1)) return null;
  return h("span.app-label", null, f.apps.length > 1 ? "Both" : APPS[f.apps[0]].name);
}

listen("scan-step", (e) => {
  state.step = e.payload;
  document.querySelectorAll(".scan-step").forEach((el) => (el.textContent = state.step));
});

/** Changes between the simple and the advanced mode. The page stays, if both modes have it. */
function setMode(advanced) {
  if (state.advanced === advanced) return;
  state.advanced = advanced;
  change({ advanced });
  $("advanced").checked = advanced;
  document.body.classList.toggle("advanced", advanced);
  // The check has more questions in the advanced mode. The answers stay.
  for (const only of [null, ...Object.keys(APPS)]) {
    const old = state.checks[only];
    if (!old) continue;
    const now = makeCheck(reportOf(only), advanced);
    for (const s of now.steps) s.chosen = old.steps.find((o) => o.area === s.area)?.chosen ?? s.chosen;
    const summary = old.steps.length > 0 && old.at === old.steps.length;
    now.at = summary ? now.steps.length : Math.max(0, now.steps.findIndex((s) => s.area === old.steps[old.at]?.area));
    state.checks[only] = now;
  }
}

function drawMode() {
  const box = h("input.toggle", {
    id: "advanced",
    type: "checkbox",
    role: "switch",
    checked: state.advanced,
    onchange: () => {
      setMode(box.checked);
      go(!box.checked && !SIMPLE.includes(state.view) ? "home" : state.view);
      $("nav").classList.add("grow");
    },
  });
  $("mode").replaceChildren(h("span", null, h("strong", null, "Advanced mode"), h("span", null, "Shows everything")), box);
  document.body.classList.toggle("advanced", state.advanced);
}

/** Shows the items that need the user. */
function showYours() {
  if (state.advanced) return go("all", { risk: "high" });
  // After a reset, the new scan comes first.
  if (state.scanning) return void (state.after = showYours);
  go("home");
  const line = document.querySelector('[data-line="yours"]');
  if (!line) return;
  line.open = true;
  line.scrollIntoView({ block: "center", behavior: "smooth" });
}

function go(view, options = {}) {
  if (!SIMPLE.includes(view)) setMode(true);
  Object.assign(state, { view }, CLEAR, options);
  if (!state.search) searchBox.value = "";
  tip(null);
  draw();
  if (!options.focus) $("main").scrollTop = 0;
}

/* ---------- Frame ---------- */

const searchBox = h("input", {
  type: "search",
  placeholder: "Search",
  "aria-label": "Search all items",
  oninput: () => {
    if (!state.report || state.scanning) return;
    if (state.view !== "all") return go("all", { search: searchBox.value });
    state.search = searchBox.value;
    state.refresh();
  },
});
$("search").append(icon("search"), searchBox);

document.addEventListener("keydown", (e) => {
  if (!e.metaKey || !["f", ","].includes(e.key) || $("sheet").open) return;
  e.preventDefault();
  if (e.key === ",") return go("settings");
  if (!state.advanced) return;
  searchBox.focus();
  searchBox.select();
});
// The menu of the app has the same command.
listen("show-page", (e) => $("sheet").open || go(e.payload));

function drawSwitch() {
  const apps = state.full?.apps ?? [];
  const box = $("switch");
  box.hidden = apps.length < 2;
  if (box.hidden || box.children.length) return void box.querySelectorAll("input").forEach((i) => (i.checked = i.value === (state.only ?? "")));
  box.replaceChildren(
    h("legend.hidden", null, "Assistant"),
    ...[["", "All"], ...apps.map((a) => [a, APPS[a].name])].map(([value, name]) =>
      h("label", null, h("input", { type: "radio", name: "assistant", value, checked: value === (state.only ?? ""), onchange: () => show(value || null) }), h("span", null, name)),
    ),
  );
}

function drawSidebar() {
  drawSwitch();
  const list = state.report ? grants() : [];
  const item = (view, name, iconName = view) => {
    const high = AREAS[view] ? list.filter((f) => f.area === view && f.risk === "high").length : 0;
    return h(
      "button.nav",
      { type: "button", "aria-current": state.view === view ? "page" : null, onclick: () => go(view) },
      h("span.nav-icon", null, icon(iconName)),
      h("span.nav-name", null, name),
      high > 0 && h("span.nav-high", { title: `${high} high risk`, "aria-label": `${high} high risk` }, String(high)),
    );
  };
  $("search").hidden = !state.advanced;
  $("nav").classList.remove("grow");
  // The first three stay in their place in both modes.
  $("nav").replaceChildren(
    item("home", "Home"),
    item("check", "Check"),
    item("backups", "Backups", "undo"),
    ...(state.advanced
      ? [
          h("h2", null, say("What {ai} can use")),
          ...Object.entries(AREAS).map(([area, { name }]) => item(area, name)),
          h("h2", null, "The full picture"),
          item("all", "All items"),
          item("map", "Map"),
          item("limits", "Limits"),
          item("programs", "Programs"),
        ]
      : []),
  );
  for (const [id, view] of [["brand", "about"], ["gear", "settings"]]) {
    if (state.view === view) $(id).setAttribute("aria-current", "page");
    else $(id).removeAttribute("aria-current");
  }
}

/** At the bottom of the sidebar: the name of the app opens the About page, the sliders open the settings. */
function drawBrand() {
  $("brand").replaceChildren(h("img", { src: "mark.svg", alt: "" }), h("span", null, h("strong", null, APP), h("span", null, "About this app")));
  $("brand").onclick = () => go("about");
  $("gear").replaceChildren(icon("settings"));
  $("gear").onclick = () => go("settings");
}

const NAMES = { home: "Home", check: "Check", map: "Map", all: "All items", programs: "Programs", limits: "Limits", backups: "Backups", about: "About", settings: "Settings" };

function drawToolbar() {
  $("toolbar").replaceChildren(
    h("p.toolbar-title", { "data-tauri-drag-region": true }, NAMES[state.view] ?? AREAS[state.view].name),
    h("span.quiet", null, state.advanced && state.report && !state.scanning && `Last scan: ${new Date(state.report.scanned_at).toLocaleTimeString("en-GB", { timeStyle: "short" })}`),
    h("button.plain", { type: "button", disabled: state.scanning, onclick: scan }, icon("refresh"), "Scan again"),
  );
}
// A scroll bar makes the page narrower. The toolbar must stay in line with it.
new ResizeObserver(() => $("toolbar").style.setProperty("--bar", `${$("main").offsetWidth - $("main").clientWidth}px`)).observe($("main"));
$("main").addEventListener("scroll", () => $("toolbar").classList.toggle("scrolled", $("main").scrollTop > 24));

const message = (...content) => h("div.empty", null, content);

function draw() {
  drawSidebar();
  drawToolbar();
  const main = $("main");
  main.className = `view-${state.view}`;
  main.setAttribute("aria-busy", String(state.scanning));
  if (state.scanning || (!state.report && !state.error)) {
    return main.replaceChildren(message(radar(), h("h1", null, "Looking for AI assistants on this Mac"), h("p.scan-step", null, state.step)));
  }
  if (state.view === "backups") return void drawBackups(main);
  if (state.view === "about") return main.replaceChildren(...aboutPage(state.about, call));
  if (state.view === "settings") return main.replaceChildren(pageHead("settings", "", "Settings", "Each change applies immediately."), ...settingsPage({ ...state, change, call, notice, go }));
  if (state.error) {
    return main.replaceChildren(message(tile("alert", "high"), h("h1", null, "The scan did not finish"), h("p", null, state.error), h("button.main.large", { type: "button", onclick: scan }, "Scan again")));
  }
  const views = { home: () => homePage(app()), check, map, all: allItems, programs: programList, limits };
  main.replaceChildren(...(views[state.view] ?? (() => area(state.view)))().flat().filter(Boolean));
  if (state.focus) document.querySelector(`[data-group="${CSS.escape(state.focus)}"]`)?.scrollIntoView({ block: "start" });
}

/** What the pages can use. */
const app = () => ({ advanced: state.advanced, showYours, report: state.report, check: state.checks[state.only], wide, go, show, call, tip, label, reset, move, perform: start });

const pageHead = (iconName, tone, title, about, ...actions) => h("header.page-head", null, tile(iconName, tone), h("div", null, h("h1", null, title), h("p", null, about)), h("div.page-actions", null, actions));

/* ---------- Settings ---------- */

/** Saves a change. `again` draws the page again, for a change that has more than one control. */
async function change(values, again = false) {
  Object.assign(state.settings, values);
  useAppearance(state.settings.appearance);
  await call("save_settings", { settings: state.settings });
  if (again && state.view === "settings") draw();
}

/* ---------- Check ---------- */

function check() {
  if ((state.checks[state.only] ??= makeCheck(state.report, state.advanced)).steps.length) return checkPage(app());
  const more = grants().length > 0;
  const yours = grants().filter(isYours).length;
  return [
    message(
      yours ? tile("hand") : tile("done", "good"),
      h("h1", null, more ? "There is nothing risky to reset" : "There is nothing to check"),
      h("p", null, yours ? `${plural(yours, "risky permission needs", "risky permissions need")} you. The app shows you the steps.` : more ? "In the advanced mode, the check also asks about the other items." : "The scan found no access."),
      yours > 0 && h("button.main.large", { type: "button", onclick: showYours }, "Show the steps"),
      more && h("button.plain.large", { type: "button", onclick: () => (setMode(true), go("check")) }, "Check the other items"),
    ),
  ];
}

function move(at) {
  state.checks[state.only].at = at;
  draw();
  $("main").scrollTop = 0;
  $("main").querySelector("h1")?.focus({ preventScroll: true });
}

/* ---------- Map ---------- */

function map() {
  const list = grants();
  return [
    pageHead("map", "", "Map", say("How far {ai} can reach on this Mac.")),
    h(
      "div.map-page",
      null,
      h(
        "figure.night-card",
        null,
        accessMap(list, { tip, open: (a, group) => go(a, { focus: group ?? null }) }),
        h("figcaption", null, [...RISK].reverse().map((r) => h(`span.risk.${r}`, null, RISK_NAME[r]))),
      ),
      h(
        "section",
        null,
        h("h2", null, "How to read the map"),
        h(
          "ul.card.reading",
          null,
          [
            ["Distance", "A dot that is far from the center can reach more of this Mac."],
            ["Size", "A large dot has many items."],
            ["Color", "A red dot is high risk, an orange dot is medium risk, and a gray dot is low risk."],
          ].map(([name, text]) => h("li", null, h("strong", null, name), h("span", null, text))),
        ),
        h("p.quiet", null, "Click a dot or an area to see its items."),
      ),
    ),
    abilities(app(), list),
  ];
}

/* ---------- Lists ---------- */

function programList() {
  const list = programs();
  const mine = list.filter(canRemove);
  const many = new Set(mine.flatMap((f) => f.apps)).size > 1;
  return [
    listPage({
      head: pageHead("programs", "", "Programs", aboutPrograms(list), mine.length > 0 && h("button.plain", { type: "button", onclick: () => reset(mine.map((f) => f.id)) }, `Remove the terminal ${many ? "versions" : "version"}…`)),
      items: list.sort((a, b) => programRank(a) - programRank(b)),
      empty: "The scan found no installed program.",
      by: (f) => (f.group === "Terminal" ? "Terminal" : "Desktop apps"),
    }).page,
  ];
}

function area(name) {
  const mine = state.report.findings.filter((f) => f.area === name && f.kind !== "protection");
  const all = mine.filter(canPreset);
  const risky = all.filter((f) => f.risk === "high").map((f) => f.id);
  const high = mine.filter((f) => f.kind === "grant" && f.risk === "high").length;
  return [
    listPage({
      head: pageHead(
        name,
        "",
        [AREAS[name].name, high > 0 && h("span.badge", null, `${high} high risk`)],
        AREAS[name].about,
        risky.length > 0 && risky.length < all.length && h("button.main", { type: "button", onclick: () => reset(risky) }, `Reset ${items(risky.length).replace(" ", " risky ")}…`),
        all.length > 0 && h("button.plain", { type: "button", onclick: () => reset(all.map((f) => f.id)) }, all.length === 1 ? "Reset 1 item…" : `Reset all ${all.length}…`),
      ),
      items: mine,
      empty: say("{ai} has nothing here."),
    }).page,
  ];
}

function limits() {
  const mine = state.report.findings.filter((f) => f.kind === "protection");
  return [listPage({ head: pageHead("limits", "good", "Limits", say("These settings limit {ai} and protect this Mac. A reset does not remove them.")), items: mine, empty: "There are no limits on this Mac.", by: (f) => AREAS[f.area].name }).page];
}

function allItems() {
  const chips = h("div.chips", { role: "group", "aria-label": "Filter" });
  const line = () => LINES.find((l) => l.id === state.line);
  const find = () => {
    const words = state.search.toLowerCase().split(/\s+/).filter(Boolean);
    return grants().filter((f) => {
      if (state.line && !line().areas.includes(f.area)) return false;
      if (state.risk && f.risk !== state.risk) return false;
      if (state.mode && f.reset.mode !== state.mode) return false;
      if (state.type && !f.access.includes(state.type)) return false;
      const text = [...f.apps.map((a) => APPS[a].title), f.title, nameOf(f).text, f.summary, f.group, f.scope, f.source?.display, AREAS[f.area].name].join(" ").toLowerCase();
      return words.every((w) => text.includes(w));
    });
  };
  const chip = (name, on, change, title) => h("button", { type: "button", "aria-pressed": String(on), title, onclick: () => (Object.assign(state, change), state.refresh()) }, name);
  const drawChips = () =>
    chips.replaceChildren(
      chip("All", !state.risk && !state.mode && !state.type && !state.line, { risk: null, mode: null, type: null, line: null }),
      ...[...RISK].reverse().map((r) => chip(h(`span.risk.${r}`, null, RISK_NAME[r]), state.risk === r, { risk: state.risk === r ? null : r })),
      chip("Only you can change", state.mode === "manual", { mode: state.mode === "manual" ? null : "manual" }),
      ...(state.line ? [chip(`${line().name} ×`, true, { line: null }, "Remove this filter")] : []),
      ...(state.type ? [chip(`${ACCESS[state.type][0]} ×`, true, { type: null }, "Remove this filter")] : []),
    );
  drawChips();
  const { page, show } = listPage({
    head: [pageHead("all", "", "All items", `The scan found ${items(grants().length)}. Use the search or a filter to find one.`), chips],
    items: find(),
    empty: "No item agrees with your search.",
    by: (f) => AREAS[f.area].name,
  });
  state.refresh = () => (drawChips(), show(find()));
  return [page];
}

/** Makes a list. On a wide window, a panel beside it shows the selected item. */
function listPage({ head, items: found, empty, by }) {
  const list = h("div");
  const panel = h("aside.card.panel", { "aria-label": "Details" });
  const body = h("div", null, list, panel);
  const pick = (f) => {
    list.querySelector("[aria-current]")?.removeAttribute("aria-current");
    list.querySelector(`[data-id="${CSS.escape(f.id)}"]`)?.setAttribute("aria-current", "true");
    panel.replaceChildren(f.kind === "grant" ? h("p.pills", null, h(`span.pill.${f.risk}`, null, RISK_NAME[f.risk]), label(f)) : "", h("h2", null, title(f)), h("p", null, f.summary), rowDetails(f));
    panel.scrollTop = 0;
  };
  const show = (now) => {
    const beside = wide.matches && now.length > 0;
    body.className = beside ? "split" : "";
    panel.hidden = !beside;
    list.replaceChildren(...grouped(now, empty, by, { pick: beside && ((f) => ((state.selected = f.id), pick(f))) }));
    if (beside) pick(now.find((f) => f.id === state.selected) ?? now.find((f) => f.group === state.focus) ?? now[0]);
  };
  show(found);
  return { page: h("div", null, head, body), show };
}

wide.addEventListener("change", () => {
  if (!state.report || state.scanning || ["home", "map", "backups", "about", "settings"].includes(state.view)) return;
  draw();
  document.querySelector(".row[aria-current], details[open] > .row")?.scrollIntoView({ block: "nearest" });
});

function grouped(list, emptyText, by = (f) => f.group, options) {
  if (!list.length) return [message(h("p", null, emptyText))];
  const groups = list.reduce((m, f) => m.set(by(f), [...(m.get(by(f)) ?? []), f]), new Map());
  return [...groups].map(([name, mine]) => {
    const ids = mine.filter((f) => f.kind === "grant" && canPreset(f)).map((f) => f.id);
    return h(
      "section",
      { "data-group": name },
      h("div.group-head", null, h("h2", null, name, h("span.count", null, String(mine.length))), ids.length > 1 && groups.size > 1 && h("button.quiet-button", { type: "button", onclick: () => reset(ids), "aria-label": `Reset ${name}` }, "Reset…")),
      rows(mine, options),
    );
  });
}

function rows(list, options = {}) {
  const box = h(list.some(label) ? "ul.card.rows.labeled" : "ul.card.rows");
  const add = (from, to) => box.append(...list.slice(from, to).map((f) => row(f, options)));
  // The selected item is always in the list.
  if (list.length <= FIRST_ROWS + 1 || list.findIndex((f) => f.id === state.selected) >= FIRST_ROWS) {
    add(0);
    return box;
  }
  add(0, FIRST_ROWS);
  const more = h(
    "button.more",
    {
      type: "button",
      onclick: () => {
        add(FIRST_ROWS);
        more.remove();
        box.children[FIRST_ROWS]?.querySelector(".row")?.focus();
      },
    },
    `Show all ${list.length}`,
  );
  return h("div", null, box, more);
}

function title(f) {
  const { text, code } = nameOf(f);
  return h(code ? "code.row-title" : "span.row-title", null, text);
}

/** Makes a row that opens in the list, or a row that selects its item for the panel. */
function row(f, { pick } = {}) {
  const cells = [
    h(`span.mark.${f.kind === "grant" ? f.risk : f.kind}`, { title: f.kind === "grant" ? RISK_NAME[f.risk] : "" }),
    h("span.row-text", null, title(f), h("span.row-summary", null, f.summary)),
    h("span.row-app", null, label(f)),
    h("span.row-side", null, f.scope),
    h("span.reach", null, f.kind === "grant" && [meter(rank(REACH, f.reach)), REACH_NAME[f.reach]]),
  ];
  if (pick) return h("li", null, h("button.row", { type: "button", "data-id": f.id, onclick: () => pick(f), onkeydown: arrows }, cells));
  const details = h("details", null, h("summary.row", null, cells, icon("chevron")));
  // The details are only made when the user opens the row.
  details.addEventListener("toggle", () => {
    if (details.open && details.children.length === 1) details.append(rowDetails(f));
    if (details.open) state.selected = f.id;
    else if (state.selected === f.id) state.selected = null;
  });
  details.open = f.id === state.selected;
  return h("li", null, details);
}

/** The arrow keys select the next or the previous item. */
function arrows(e) {
  const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (!by) return;
  e.preventDefault();
  const all = [...document.querySelectorAll("#main button.row")];
  const next = all[all.indexOf(e.currentTarget) + by];
  next?.focus();
  next?.click();
}

/** First what a reset does, then the facts. */
function rowDetails(f) {
  const pair = (label, value) => value && [h("dt", null, label), h("dd", null, value)];
  const fixed = f.reset;
  const program = f.area === "programs";
  const what = fixed.mode === "auto" ? (program ? "If you remove it" : "If you reset it") : program ? "How to remove it" : "How to change it";
  return h(
    "div.row-more",
    null,
    fixed.mode !== "none" &&
      h("div.effect", null, icon(fixed.mode === "auto" ? "undo" : "hand"), h("p", null, h("strong", null, `${what}: `), fixed.effect, fixed.mode === "auto" && !fixed.undo && " The backup cannot bring this item back.")),
    h(
      "div.row-actions",
      null,
      fixed.mode === "auto" && h("button.plain", { type: "button", onclick: () => reset([f.id]) }, program ? "Remove this program…" : "Reset this item…"),
      fixed.mode === "manual" && fixed.link && h("button.plain", { type: "button", onclick: () => call("open_link", { id: f.id }) }, fixed.link.label),
      f.source && h("button.plain", { type: "button", onclick: () => call("show_in_finder", { id: f.id }) }, "Show in Finder"),
    ),
    h(
      "dl",
      null,
      f.kind === "grant" && pair(`${appName(f.apps)} can`, f.access.map((a) => ACCESS[a][0].toLowerCase()).join(", ")),
      f.kind === "grant" && pair("How far", REACH_NAME[f.reach]),
      !program && pair("Where", f.scope),
      f.shared && pair("Also for", APPS[f.apps[0]].also),
      nameOf(f).text !== f.title && pair("Rule", h("code", null, f.title)),
      f.details.map((d) => pair(d.label, h("span.value", null, d.value))),
      pair("Saved in", f.source && [h("code", null, f.source.display), f.source.key && h("span.key", null, f.source.key)]),
    ),
  );
}

/* ---------- Backups ---------- */

async function drawBackups(main) {
  const list = (await call("backups")) ?? [];
  if (state.view !== "backups") return;
  main.replaceChildren(
    pageHead("undo", "", "Backups", "Each reset makes a backup on this Mac. It can contain keys and conversations, so delete it when you do not need it."),
    list.length ? h("ul.card.backups", null, list.map(backupRow)) : message(tile("undo"), h("h1", null, "No backups yet"), h("p", null, "The first reset makes one. With a backup, you can undo the reset.")),
  );
}

function backupRow(b) {
  const date = new Date(b.created_at).toLocaleString("en-GB", { dateStyle: "long", timeStyle: "short" });
  const item = h("li");
  const normal = () => [
    b.can_restore && h("button.plain", { type: "button", onclick: () => restore(b, item) }, "Restore"),
    h("button.plain", { type: "button", onclick: () => ask() }, "Delete…"),
  ];
  const actions = h("div.row-actions", null, normal());
  const ask = () => {
    const keep = h("button.plain", { type: "button", onclick: () => actions.replaceChildren(...normal().filter(Boolean)) }, "Keep it");
    actions.replaceChildren(
      h("span", null, "Delete this backup? You cannot bring it back."),
      keep,
      h("button.danger", { type: "button", onclick: async () => ((await call("delete_backup", { id: b.id })), draw()) }, "Delete backup"),
    );
    keep.focus();
  };
  const names = b.titles.slice(0, 6).map((title) => nameOf({ title }).text).join(", ") + (b.titles.length > 6 ? ` and ${b.titles.length - 6} more` : "");
  item.append(
    h(
      "div",
      null,
      h("h2", null, date),
      h("p", null, `${items(b.titles.length)}: ${names}`),
      b.permanent.length > 0 && h("p.quiet", null, `${plural(b.permanent.length, "item is", "items are")} not in the backup: ${b.permanent.slice(0, 6).join(", ")}${b.permanent.length > 6 ? " and more" : ""}.`),
      b.restored_at && h("p.quiet", null, "You restored this backup."),
    ),
    actions,
  );
  return item;
}

async function restore(b, item) {
  item.querySelectorAll("button").forEach((x) => (x.disabled = true));
  const results = await call("restore", { id: b.id });
  if (!results) return draw();
  const bad = results.filter((r) => !r.ok);
  notice(bad.length ? `The restore is complete. ${plural(bad.length, "item")} did not change: ${bad[0].message}` : "The restore is complete.");
  await scan();
}

/* ---------- Reset ---------- */

const resetOptions = (only) => ({
  sheet: $("sheet"),
  report: state.report,
  label,
  only,
  run: (ids) => invoke("reset", { ids }),
  finish: scan,
  showBackups: () => go("backups"),
  showManual: () => (state.advanced ? go("all", { mode: "manual" }) : showYours()),
  advanced: state.advanced,
});

async function reset(only) {
  const running = (await call("running")) ?? {};
  openReset({ ...resetOptions(only), running });
}

/** Starts the reset of the check, without a second question. */
const start = (ids) => perform(ids, resetOptions(null));

document.addEventListener("scroll", () => tip(null), true);
document.title = APP;
[state.about, state.settings] = await Promise.all([call("about"), call("settings")]);
useAppearance(state.settings.appearance);
state.advanced = state.settings.advanced;
if (state.settings.first_view !== "all") state.only = state.settings.first_view;
drawBrand();
drawMode();
splash(scan(), state.settings.start_animation);
