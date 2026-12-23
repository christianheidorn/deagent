// The home page: one clear answer, one main action, then the details. The simple
// mode shows six lines. The advanced mode shows all numbers and areas.

import { h, icon, items, plural, riskBar, tile } from "./dom.js";
import { accessMap } from "./map.js";
import { ACCESS, APP, APPS, AREAS, LINES, REACH, REACH_NAME, RISK, both, coders, isRisky, isYours, mainApps, nameOf, programRank, rank, say } from "./words.js";

export function homePage(app) {
  const { report } = app;
  const list = report.findings.filter((f) => f.kind === "grant");
  if (!app.advanced) return [h("div.home.simple", null, hero(app, list), gaps(app), lines(app, list))];
  return [h("div.home", null, hero(app, list), assistants(app, list), gaps(app), areas(app, list), abilities(app, list), net(app))];
}

function hero(app, list) {
  const { report, advanced } = app;
  const risky = list.filter(isRisky).length;
  const yours = list.filter(isYours).length;
  // Without Full Disk Access, the scan does not see everything. Then the good news is only for now.
  const sure = report.full_disk_access;
  const status = risky || yours ? "Needs attention" : !sure ? "Good so far" : list.length ? "Looks good" : "Clean";
  const title = risky
    ? say(`{ai} has ${plural(risky, "risky permission")}`)
    : yours
      ? `${plural(yours, "risky permission needs", "risky permissions need")} you`
      : list.length
        ? `Nothing ${sure ? "here" : "that the scan can see"} is risky`
        : sure
          ? say("{ai} has no access on this Mac")
          : "No access found so far";
  const names = both((report.only ? [report.only] : report.apps).map((a) => APPS[a].name));
  const found = `The scan found ${items(list.length)}.`;
  const text = risky
    ? advanced
      ? `${found} ${risky + yours === 1 ? "1 is" : `${risky + yours} are`} high risk.${yours ? ` The app can reset ${risky} of them, and ${yours} ${yours === 1 ? "needs" : "need"} you.` : ""}`
      : `With them, ${names} can do a lot on this Mac without a question. Reset them, and you decide again.`
    : yours
      ? "The app cannot decide this for you, but it shows you the steps."
      : list.length
        ? "You can look at each item, or start again with a clean slate."
        : `The scan found no permissions, settings or data of ${report.only ? names : "Claude, ChatGPT or Codex"}.`;
  const button = (kind, name, onclick) => h(`button.${kind}.large`, { type: "button", onclick }, name);
  return h(
    "section.hero",
    null,
    h(
      "div.hero-text",
      null,
      h(`p.status.${risky || yours ? "high" : "good"}`, null, icon(risky || yours ? "alert" : "check"), status),
      h("h1", null, title),
      h("p.hero-about", null, text),
      list.length > 0 &&
        h(
          "div.hero-actions",
          null,
          risky > 0 && button("main", "Reset them…", () => app.reset(null)),
          risky > 0 && button("night", "Go one by one", () => app.go("check")),
          !risky && yours > 0 && button("main", "Show the steps", () => app.showYours()),
          !risky && list.some((f) => f.reset.mode === "auto") && button("night", "Reset more…", () => app.reset(null)),
        ),
      advanced && list.length > 0 && risks(app, list),
    ),
    h("div.hero-map", null, accessMap(list, { small: true, still: !advanced, tip: app.tip, open: (area, group) => app.go(area, { focus: group ?? null }) })),
  );
}

const SHORT = 4;

/** The simple mode: six lines. A line opens in its place and shows only the risky items. */
function lines(app, list) {
  if (!list.length) return null;
  const yours = list.filter(isYours);
  const rows = LINES.map((l) => {
    const mine = list.filter((f) => l.areas.includes(f.area));
    const risky = mine.filter(isRisky);
    const main = l.areas.find((a) => risky.some((f) => f.area === a)) ?? l.areas.find((a) => mine.some((f) => f.area === a)) ?? l.areas[0];
    // A line with more than one area opens the page with all items.
    const more = () => (new Set(mine.map((f) => f.area)).size > 1 ? app.go("all", { line: l.id }) : app.go(main));
    return { ...l, mine, risky, main, more };
  }).sort((a, b) => (b.risky.length > 0) - (a.risky.length > 0) || (b.mine.length > 0) - (a.mine.length > 0));
  return h(
    "section.areas",
    null,
    h("h2", null, say("What {ai} can do")),
    h("ul.card.lines", null, rows.map((l) => line(app, l)), yours.length > 0 && yoursLine(app, yours)),
  );
}

/** A line that makes its content when the user opens it. Only one line is open. */
function opener({ id, icon: name, tone, title, text, side }, content) {
  const el = h("details", { name: "line", "data-line": id }, h("summary", null, tile(name, tone), h("span.link-text", null, h("strong", null, title), h("span", null, text)), side, icon("chevron")));
  el.addEventListener("toggle", () => el.open && el.children.length === 1 && el.append(content()));
  return h("li", null, el);
}

function line(app, { id, icon: name, name: title, mine, risky, main, more: open }) {
  const yours = mine.filter(isYours).length;
  if (!mine.length) return h("li", null, h("div.line-none", null, tile(name), h("span.link-text", null, h("strong", null, title), h("span", null, say("{ai} has nothing here"))), h("span.ok", null, icon("done"))));
  return opener(
    {
      id,
      icon: name,
      title,
      text: risky.length ? AREAS[main].risky : `${items(mine.length)}, ${yours ? `${yours} risky` : "nothing is risky"}`,
      side: risky.length ? h("span.risk.high", null, `${risky.length} risky`) : yours ? h("span.quiet", null, `${yours} ${yours === 1 ? "needs" : "need"} you`) : h("span.ok", { title: "Nothing is risky" }, icon("done")),
    },
    () => {
      const list = h("ul.line-items", null, risky.slice(0, SHORT).map((f) => item(app, f)));
      const more = risky.length > SHORT + 1 && h("button.quiet-button", { type: "button", onclick: () => (list.append(...risky.slice(SHORT).map((f) => item(app, f))), more.remove()) }, `Show ${risky.length - SHORT} more`);
      if (risky.length === SHORT + 1) list.append(item(app, risky[SHORT]));
      return h(
        "div.line-more",
        null,
        risky.length > 0 && list,
        h(
          "div.row-actions",
          null,
          risky.length > 0 && h("button.plain", { type: "button", onclick: () => app.reset(risky.map((f) => f.id)) }, risky.length === 1 ? "Reset this…" : `Reset only these ${risky.length}…`),
          !risky.length && yours > 0 && h("button.plain", { type: "button", onclick: () => app.showYours() }, "Show the steps"),
          more,
          h("span.space"),
          h("button.quiet-button", { type: "button", onclick: open }, `All ${items(mine.length)} in the advanced mode`),
        ),
      );
    },
  );
}

function item(app, f) {
  const { text, code } = nameOf(f);
  return h("li", null, h("span.link-text", null, h(code ? "code" : "strong", null, text), h("span", null, f.summary)), app.label(f));
}

/** The button for an item that needs the user. */
function step(app, f) {
  const button = (name, onclick) => h("button.plain", { type: "button", onclick }, name);
  if (f.reset.mode === "auto") return button("Reset this…", () => app.reset([f.id]));
  if (f.reset.link) return button(f.reset.link.label, () => app.call("open_link", { id: f.id }));
  return f.source && button("Show in Finder", () => app.call("show_in_finder", { id: f.id }));
}

/** The items that need the user, each one with its steps. */
function yoursLine(app, yours) {
  return opener(
    { id: "yours", icon: "hand", title: "What needs you", text: "The app shows you the steps", side: h("span.risk.high", null, `${yours.length} risky`) },
    () =>
      h(
        "div.line-more",
        null,
        h(
          "ul.line-items",
          null,
          yours.map((f) =>
            h(
              "li",
              null,
              h("span.link-text", null, h("strong", null, nameOf(f).text), h("span", null, f.reset.effect)),
              app.label(f),
              step(app, f),
            ),
          ),
        ),
      ),
  );
}

/** The number of items for each risk, as a bar and as text. */
function risks(app, list) {
  const counts = countRisks(list);
  return h(
    "div.risks",
    null,
    riskBar(counts),
    h("div.risk-names", null, counts.map(([r, n]) => h("button", { type: "button", onclick: () => app.go("all", { risk: r }), disabled: !n }, h(`span.risk.${r}`, null, h("strong", null, String(n)), r === "high" ? "high risk" : r)))),
  );
}

const countRisks = (list) => [...RISK].reverse().map((r) => [r, list.filter((f) => f.risk === r).length]);

/** One card for each assistant. A click shows only this assistant. */
function assistants({ report, show }, list) {
  if (report.only || report.apps.length < 2) return null;
  const shared = list.filter((f) => f.apps.length > 1).length;
  return h(
    "section.assistants",
    null,
    h("h2", null, "Your assistants"),
    h(
      "ul",
      null,
      report.apps.map((id) => {
        const mine = list.filter((f) => f.apps.includes(id));
        const counts = countRisks(mine);
        const high = counts[0][1];
        const programs = report.findings.filter((f) => f.area === "programs" && f.apps.includes(id)).sort((a, b) => programRank(a) - programRank(b)).map((f) => (f.group === "Terminal" ? `${APPS[id].coder} in the terminal` : f.group));
        return h(
          "li",
          null,
          h(
            "button.card",
            { type: "button", onclick: () => show(id) },
            h(
              "span.assistant-head",
              null,
              h("span.link-text", null, h("strong", null, APPS[id].title), h("span", null, [...new Set(programs)].join(", ") || "Only settings and data")),
              high > 0 ? h("span.badge", null, `${high} high risk`) : h("span.ok", { title: "Nothing is high risk" }, icon("done")),
              icon("chevron"),
            ),
            riskBar(counts),
            h("span.quiet", null, `${items(mine.length)}: ${counts.filter(([, n]) => n).map(([r, n]) => `${n} ${r}`).join(", ")}`),
          ),
        );
      }),
    ),
    shared > 0 && h("p.quiet", null, `${plural(shared, "item counts", "items count")} for both, for example a permission of your terminal.`),
  );
}

function gaps({ report, call }) {
  if (!report.gaps.length) return null;
  const fda = report.gaps.some((g) => g.needs_full_disk_access);
  return h(
    "section.card.gaps",
    null,
    tile("lock", "medium"),
    h(
      "div",
      null,
      h("h2", null, fda ? "The scan cannot see everything yet" : "The scan could not read some places"),
      h("p.quiet", null, fda ? `Turn on Full Disk Access for ${APP}. Then open the app again.` : "The other results are complete."),
      h("details", null, h("summary", null, "What is missing?"), h("ul", null, report.gaps.map((g) => h("li", null, h("strong", null, `${g.title}: `), g.reason)))),
    ),
    fda && h("button.plain", { type: "button", onclick: () => call("open_full_disk_access") }, "Open System Settings"),
  );
}

/** All areas, with the ones that need attention first. */
function areas({ go }, list) {
  const rows = Object.entries(AREAS)
    .map(([id, a]) => {
      const mine = list.filter((f) => f.area === id);
      return { id, ...a, mine, high: mine.filter((f) => f.risk === "high").length };
    })
    .sort((a, b) => (b.high > 0) - (a.high > 0) || (b.mine.length > 0) - (a.mine.length > 0));
  return h(
    "section.areas",
    null,
    h("h2", null, "At a glance"),
    h(
      "ul.card.links",
      null,
      rows.map((a) =>
        h(
          "li",
          null,
          h(
            "button",
            { type: "button", onclick: () => go(a.id) },
            tile(a.id),
            h("span.link-text", null, h("strong", null, a.name), h("span", null, a.high ? a.risky : a.mine.length ? `${items(a.mine.length)}, nothing is high risk` : say("{ai} has nothing here"))),
            a.high ? h("span.badge", null, `${a.high} high risk`) : h("span.ok", { title: "Nothing is high risk" }, icon("done")),
            icon("chevron"),
          ),
        ),
      ),
    ),
  );
}

/** What the assistants can do, and how far each type goes. */
export function abilities({ go }, list) {
  const types = Object.keys(ACCESS)
    .map((type) => ({ type, mine: list.filter((f) => f.access.includes(type)) }))
    .filter((t) => t.mine.length)
    .map((t) => ({ ...t, reach: Math.max(...t.mine.map((f) => rank(REACH, f.reach))) }))
    .sort((a, b) => b.reach - a.reach || b.mine.length - a.mine.length);
  if (!types.length) return null;
  return h(
    "section.abilities",
    null,
    h("h2", null, say("What {ai} can do")),
    h(
      "ul.tiles",
      null,
      types.map(({ type, mine, reach }) =>
        h(
          "li",
          null,
          h(
            "button.card",
            { type: "button", onclick: () => go("all", { type }), "aria-label": `${ACCESS[type][0]}: ${items(mine.length)}, up to ${REACH_NAME[REACH[reach]].toLowerCase()}` },
            h("span.tile-head", null, tile(ACCESS[type][1]), h("span.count", null, String(mine.length))),
            h("strong", null, ACCESS[type][0]),
            h("span.reach", null, meter(reach), REACH_NAME[REACH[reach]]),
          ),
        ),
      ),
    ),
  );
}

export const meter = (reach) => h("span.meter", { "aria-hidden": "true" }, REACH.map((_, i) => h(i <= reach ? "i.on" : "i")));

/** What protects the user: limits, backups, and the choice to remove the terminal version. */
function net({ report, go, call }) {
  const limits = report.findings.filter((f) => f.kind === "protection").length;
  const terminal = report.findings.filter((f) => f.area === "programs" && f.group === "Terminal");
  const tools = report.apps.filter((a) => terminal.some((f) => f.apps.includes(a)));
  const free = tools.every((a) => mainApps(report.findings).includes(a));
  const last = h("span", null, "Each reset makes a backup first.");
  call("backups").then((list) => list?.length && (last.textContent = `The last one is from ${new Date(list[0].created_at).toLocaleDateString("en-GB", { dateStyle: "long" })}.`));
  const card = (view, name, tone, title, text) => h("li", null, h("button.card", { type: "button", onclick: () => go(view) }, tile(name, tone), h("span.link-text", null, h("strong", null, title), text), icon("chevron")));
  return h(
    "section.net",
    null,
    h("h2", null, "Your safety net"),
    h(
      "ul",
      null,
      card("limits", "limits", limits ? "good" : "", limits ? `${plural(limits, "limit protects", "limits protect")} this Mac` : "No limits", h("span", null, limits ? "A reset does not remove them." : say("{ai} has no rules that block it."))),
      card("backups", "undo", "", "Backups", last),
      terminal.length > 0 && card("programs", "programs", "", "Programs", h("span", null, free ? "Your desktop apps do not need the terminal versions." : `${plural(terminal.length, "terminal version")} of ${coders(tools)}.`)),
    ),
  );
}
