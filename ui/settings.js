// The settings page. Each change applies immediately, so there is no "Save" button.

import { h, icon, plural } from "./dom.js";
import { APP, APPS } from "./words.js";

const STANDARD = { appearance: "system", start_animation: true, first_view: "all", external_disks: false, keep_backups_days: null };
const KEEP = [
  [null, "Never"],
  [30, "After 30 days"],
  [90, "After 90 days"],
  [365, "After 1 year"],
];
const DAY = 864e5;

const size = (bytes) => new Intl.NumberFormat("en", { style: "unit", unit: bytes < 1e6 ? "kilobyte" : bytes < 1e9 ? "megabyte" : "gigabyte", maximumFractionDigits: 1 }).format(bytes / (bytes < 1e6 ? 1e3 : bytes < 1e9 ? 1e6 : 1e9));

const section = (name, ...rows) => h("section.set", null, h("h2", null, name), h("ul.card", null, rows.filter(Boolean).map((row) => h("li", null, row))));

/** One line: the name, one sentence, and the control at the right. */
const line = (name, text, ...control) => h("div.set-line", null, h("div", null, h("h3", null, name), h("p", null, text)), control);

const toggle = (name, text, checked, onchange, disabled = false) =>
  h("label.set-line", null, h("span", null, h("strong", null, name), h("span.set-text", null, text)), h("input.toggle", { type: "checkbox", role: "switch", checked, disabled, onchange: (e) => onchange(e.target.checked) }));

/** A small picture of the app in this appearance. */
const picture = (name) => h(`span.look.${name}`, { "aria-hidden": "true" }, (name === "system" ? ["light", "dark"] : [name]).map((look) => h(`span.look-${look}`, null, h("i"), h("b"), h("b"), h("b"))));

export function settingsPage({ about, full, settings, change, call, notice, go }) {
  const looks = h(
    "fieldset.looks",
    null,
    h("legend.hidden", null, "Appearance"),
    [["system", "System"], ["light", "Light"], ["dark", "Dark"]].map(([value, name]) =>
      h("label", null, h("input", { type: "radio", name: "appearance", value, checked: settings.appearance === value, onchange: () => change({ appearance: value }) }), picture(value), h("span", null, name)),
    ),
  );

  const first = h(
    "fieldset.switch",
    null,
    h("legend.hidden", null, "Assistant after the start"),
    [["all", "All"], ...Object.entries(APPS).map(([id, a]) => [id, a.name])].map(([value, name]) =>
      h("label", null, h("input", { type: "radio", name: "first-view", value, checked: settings.first_view === value, onchange: () => change({ first_view: value }) }), h("span", null, name)),
    ),
  );

  const access = full?.full_disk_access;
  return [
    h(
      "div.sets",
      null,
      section(
        "Appearance",
        looks,
        toggle("Start screen", "Shows the switch and the dots for a short time when the app opens.", settings.start_animation, (on) => change({ start_animation: on })),
      ),
      section(
        "Scan",
        full && line("Full Disk Access", access ? "It is on. The scan can see all places." : `It is off, so the scan cannot see all places. Turn it on for ${APP}, then open the app again.`, access ? h("span.pill.good", null, icon("done"), "On") : h("button.plain", { type: "button", onclick: () => call("open_full_disk_access") }, "Open System Settings")),
        toggle(
          "External disks",
          access === false ? "Looks for projects also on external and network disks. This needs Full Disk Access." : "Looks for projects also on external and network disks. The scan takes more time.",
          settings.external_disks,
          (on) => change({ external_disks: on }).then(() => notice("Scan again to use this setting.")),
          access === false && !settings.external_disks,
        ),
        line("First view", "The assistant that the app shows after the start, if it finds more than one.", first),
      ),
      backups({ settings, change, call, go }),
      section(
        "This app",
        line("New versions", `This is version ${about.version}. The app uses no network, so it does not look for new versions. You can look on GitHub.`, h("button.plain", { type: "button", onclick: () => call("open_page", { page: "releases" }) }, icon("open"), "See all versions")),
        line("Problems and ideas", "Tell the project about a problem. Do not include your keys or the names of your projects.", h("button.plain", { type: "button", onclick: () => call("open_page", { page: "issues" }) }, icon("open"), "Report a problem")),
        line("Standard settings", "Sets this page back to its first state. It does not change your backups or your assistants.", h("button.plain", { type: "button", onclick: () => change(STANDARD, true) }, "Use the standard settings")),
      ),
    ),
  ];
}

function backups({ settings, change, call, go }) {
  const text = h("p", null, "Each reset makes a backup first.");
  const count = (list) => list.length && call("backups_size").then((bytes) => (text.textContent = `${plural(list.length, "backup uses", "backups use")} ${size(bytes ?? 0)} on this Mac.`));
  const all = call("backups").then((list) => (count(list ?? []), list ?? []));

  const select = h(
    "select",
    { "aria-label": "Delete old backups", onchange: () => choose(KEEP[select.selectedIndex][0]) },
    KEEP.map(([days, name]) => h("option", { selected: settings.keep_backups_days === days }, name)),
  );
  const question = h("div.set-question", { hidden: true, role: "alert" });
  const done = () => ((question.hidden = true), (select.disabled = false));

  // Old backups go away immediately, so the page asks first.
  async function choose(days) {
    const old = days ? (await all).filter((b) => Date.parse(b.created_at) < Date.now() - days * DAY).length : 0;
    if (!old) return change({ keep_backups_days: days });
    select.disabled = true;
    const keep = h("button.plain", { type: "button", onclick: () => ((select.selectedIndex = KEEP.findIndex(([d]) => d === settings.keep_backups_days)), done()) }, old === 1 ? "Keep it" : "Keep them");
    question.replaceChildren(
      h("p", null, `${plural(old, "backup is", "backups are")} older than that. The app deletes ${old === 1 ? "it" : "them"} now, and you cannot bring ${old === 1 ? "it" : "them"} back.`),
      keep,
      h("button.danger", { type: "button", onclick: () => change({ keep_backups_days: days }, true) }, `Delete ${plural(old, "backup")}`),
    );
    question.hidden = false;
    keep.focus();
  }

  return section(
    "Backups",
    h("div", null, line("Delete old backups", "A backup can contain keys and conversations. The app can delete it after some time.", h("span.select", null, select, icon("chevron"))), question),
    h("div.set-line", null, h("div", null, h("h3", null, "Space on the disk"), text), h("button.plain", { type: "button", onclick: () => call("show_backups") }, "Show in Finder"), h("button.plain", { type: "button", onclick: () => go("backups") }, "See the backups")),
  );
}
