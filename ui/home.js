// The home page: one clear answer, one main action, then the details.

import { h, icon, items, plural, riskBar, tile } from "./dom.js";
import { accessMap } from "./map.js";
import { ACCESS, APP, APPS, AREAS, REACH, REACH_NAME, RISK, coders, mainApps, programRank, rank, say } from "./words.js";

export function homePage(app) {
  const { report } = app;
  const list = report.findings.filter((f) => f.kind === "grant");
  return [h("div.home", null, hero(app, list), assistants(app, list), gaps(app), areas(app, list), abilities(app, list), net(app))];
}

function hero(app, list) {
  const high = list.filter((f) => f.risk === "high");
  const tone = high.length ? "high" : "good";
  // Without Full Disk Access, the scan does not see everything. Then the good news is only for now.
  const sure = app.report.full_disk_access;
  const status = high.length ? "Needs attention" : !sure ? "Good so far" : list.length ? "Looks good" : "Clean";
  const title = high.length
    ? `${plural(high.length, "thing needs", "things need")} your attention`
    : list.length
      ? `Nothing ${sure ? "here" : "that the scan can see"} is high risk`
      : sure
        ? say("{ai} has no access on this Mac")
        : "No access found so far";
  const yours = high.length > 0 && high.every((f) => f.reset.mode !== "auto");
  const one = app.report.only;
  const found = `The scan found ${items(list.length)}${one ? ` for ${APPS[one].title}` : ""}`;
  const text = yours
    ? "Only you can change what is left. The check shows you the steps."
    : high.length
      ? `${found}.${high.length * 2 < list.length ? " Most of them are normal." : ""} The check goes through the important ones with you, one simple question at a time.`
      : list.length
        ? `${found}. You can look at each one, or start again with a clean slate.`
        : `The scan found no permissions, settings or data of ${one ? APPS[one].title : "Claude, ChatGPT or Codex"}.`;
  return h(
    "section.hero",
    null,
    h(
      "div.hero-text",
      null,
      h(`p.status.${tone}`, null, icon(high.length ? "alert" : "check"), status),
      h("h1", null, title),
      h("p.hero-about", null, text),
      list.length > 0 &&
        h(
          "div.hero-actions",
          null,
          h("button.main.large", { type: "button", onclick: () => app.go("check") }, "Start the check"),
          h("button.night.large", { type: "button", onclick: () => app.reset(null), disabled: !list.some((f) => f.reset.mode === "auto") }, one ? `Reset ${APPS[one].name}…` : "Reset access…"),
        ),
      list.length > 0 && risks(app, list),
    ),
    h("div.hero-map", null, accessMap(list, { small: true, tip: app.tip, open: (area, group) => app.go(area, { focus: group ?? null }) })),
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
