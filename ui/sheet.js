// The reset dialog: choose, read what changes, confirm, see the result.

import { h, icon, items, plural, tile } from "./dom.js";
import { radar } from "./map.js";
import { APPS, AREAS, canPreset, coders, isYours, mainApps, nameOf, say, sharedNote } from "./words.js";

const things = (n, removal) => (removal ? plural(n, "program") : items(n));

const appsOf = (list) => Object.keys(APPS).filter((a) => list.some((f) => f.apps.includes(a)));

/** The warning about open programs of these assistants. */
export function openNow(running, apps, removal) {
  const claude = apps.includes("claude");
  const chatgpt = apps.includes("chatgpt");
  const open = [
    claude && !removal && running.claude_app && "Claude app",
    claude && !removal && running.app_sessions > 0 && plural(running.app_sessions, "session of the Claude app", "sessions of the Claude app"),
    claude && running.terminal_sessions > 0 && plural(running.terminal_sessions, "terminal session of Claude Code", "terminal sessions of Claude Code"),
    chatgpt && !removal && running.chatgpt_app && "ChatGPT app",
    chatgpt && running.codex_sessions > 0 && plural(running.codex_sessions, "terminal session of Codex", "terminal sessions of Codex"),
  ].filter(Boolean);
  if (!open.length) return null;
  return [
    h("strong", null, `Open now: ${open.join(", ")}.`),
    removal ? " Quit the terminal sessions before you continue. An open session can install the program again." : " Quit these programs before you continue. An open program can write its old settings again.",
  ];
}

/** Copies for the terminal that only their own tool can remove. */
function otherCopies(report, apps) {
  const n = report.findings.filter((f) => f.area === "programs" && f.group === "Terminal" && f.reset.mode === "manual" && f.apps.some((a) => apps.includes(a))).length;
  return n > 0 && `${plural(n, "other copy", "other copies")} for the terminal ${n === 1 ? "stays" : "stay"}, because another tool installed ${n === 1 ? "it" : "them"}. The Programs page shows how to remove ${n === 1 ? "it" : "them"}.`;
}

/** Starts a reset and shows its result. */
export async function perform(ids, { sheet, report, run, finish, showBackups, showManual, only, advanced }) {
  const chosen = report.findings.filter((f) => ids.includes(f.id));
  const removal = chosen.every((f) => f.area === "programs");
  const manual = report.findings.filter((f) => (advanced ? f.kind === "grant" && f.reset.mode === "manual" : isYours(f) && !ids.includes(f.id))).length;
  sheet.replaceChildren(h("div.sheet-work", null, radar(), h("h2", { tabindex: -1 }, removal ? "Removing the programs" : "Resetting the access"), h("p.quiet", null, "Do not close the app.")));
  sheet.oncancel = (e) => e.preventDefault();
  if (!sheet.open) sheet.showModal();

  const result = (title, tone, content, changed, withManual) => {
    const close = (next) => () => {
      sheet.close();
      if (changed) finish();
      next?.();
    };
    sheet.oncancel = () => changed && finish();
    const done = h("button.main", { type: "button", onclick: close() }, "Done");
    sheet.replaceChildren(
      h("div.sheet-body.result", null, tile(tone === "good" ? "done" : "alert", tone), h("h2", null, title), content),
      h("footer", null, h("p.sheet-sum"), changed && h("button.plain", { type: "button", onclick: close(showBackups) }, "Show backups"), withManual && h("button.plain", { type: "button", onclick: close(showManual) }, "Show the steps"), done),
    );
    done.focus();
  };

  let outcome;
  try {
    // The progress stays for a moment. If not, it is only a flash.
    [outcome] = await Promise.all([run(ids), new Promise((r) => setTimeout(r, 900))]);
  } catch (e) {
    return result("Nothing changed", "high", [h("p", null, String(e))]);
  }
  const bad = outcome.results.filter((r) => !r.ok);
  const good = outcome.results.length - bad.length;
  const reasons = new Map();
  for (const r of bad) reasons.set(r.message, [...(reasons.get(r.message) ?? []), r.title]);
  const left = removal && otherCopies(report, appsOf(chosen));
  result(
    good ? `${things(good, removal)} ${good === 1 ? "is" : "are"} ${removal ? "removed" : "reset"}` : "Nothing changed",
    good ? "good" : "high",
    [
      bad.length > 0 && h("p", null, `${things(bad.length, removal)} did not change:`),
      bad.length > 0 && h("ul.problems", null, [...reasons].map(([reason, titles]) => h("li", null, h("strong", null, reason), h("p.quiet", null, titles.join(", "))))),
      good > 0 && !removal && h("p", null, "Start the open programs again, so that they use the new settings."),
      left && h("p", null, left),
      good > 0 && removal && h("p", null, "The programs are now in a backup, which uses the same disk space. Delete the backup when you do not need it."),
      manual > 0 && !only && h("p", null, `${advanced ? `${plural(manual, "item is", "items are")} left that only you can change` : plural(manual, "risky permission needs you", "risky permissions need you")}. The app shows the steps.`),
    ],
    good > 0,
    !only && manual > 0,
  );
}

export function openReset(options) {
  const { sheet, report, running, only } = options;
  const all = report.findings.filter((f) => f.reset.mode === "auto" && (only ? only.includes(f.id) : f.area !== "programs"));
  // The user removes programs, and not access.
  const removal = all.every((f) => f.area === "programs");
  const apps = appsOf(all);
  const desktop = mainApps(report.findings).filter((a) => apps.includes(a));
  const left = removal && otherCopies(report, apps);
  const presets = [
    ["limits", "Only the risky items", say("{ai} keeps all other permissions."), (f) => canPreset(f) && f.risk === "high"],
    ["lock", "All permissions", say("{ai} must ask you again for everything. Your add-ons, jobs, sign-ins and history stay."), (f) => f.reset.preset === "access"],
    ["clean", "Clean slate", say("Also add-ons, jobs, sign-ins and history. {ai} starts again as on the first day."), canPreset],
  ].map(([name, title, text, fits]) => {
    const ids = all.filter(fits).map((f) => f.id);
    return { name, title, text, ids, input: h("input", { type: "radio", name: "preset", onchange: () => choose(ids) }) };
  }).filter((p, i, list) => p.ids.length > 0 && p.ids.length !== list[i + 1]?.ids.length);
  // The first choice is the smallest one: only the risky items. After a clean slate, no size is
  // left, but the user can still select single items.
  const first = presets.find((p) => p.name === "limits") ?? presets[0];
  const selected = new Set(only ?? first?.ids);
  const simple = !options.advanced && !removal;

  const boxes = new Map();
  const areaBoxes = new Map();
  const footer = h("p.sheet-sum");
  const sharedLine = h("p.quiet");
  const own = h("span.quiet");
  const heading = h("h2", { tabindex: -1 });
  const backup = h("span");
  const shared = h("span");
  const confirm = h("button.main", { type: "button", onclick: () => perform([...selected], options) });

  function choose(ids) {
    selected.clear();
    ids.forEach((id) => selected.add(id));
    update();
  }

  function update() {
    for (const [id, box] of boxes) box.checked = selected.has(id);
    for (const { box, ids, count } of areaBoxes.values()) {
      const n = ids.filter((id) => selected.has(id)).length;
      box.checked = n === ids.length;
      box.indeterminate = n > 0 && n < ids.length;
      count.textContent = `${n} of ${ids.length}`;
    }
    for (const p of presets) p.input.checked = p.ids.length === selected.size && p.ids.every((id) => selected.has(id));
    own.textContent = presets.some((p) => p.input.checked) ? "For full control" : `Your own choice: ${items(selected.size)}`;
    const lost = all.filter((f) => selected.has(f.id) && !f.reset.undo).length;
    const limits = !only && first?.name === "limits" && first.input.checked;
    heading.textContent = selected.size ? `Reset ${limits ? plural(selected.size, "risky permission") : items(selected.size)}?` : "What do you want to reset?";
    const both = report.only ? all.filter((f) => selected.has(f.id) && f.apps.length > 1).length : 0;
    shared.textContent = both ? `${plural(both, "item also changes", "items also change")} for the other assistant.` : "";
    shared.parentElement?.toggleAttribute("hidden", !both);
    const gone = plural(lost, "macOS permission or key", "macOS permissions and keys");
    const again = `The apps ask you for ${lost === 1 ? "it" : "them"} again.`;
    backup.textContent = !lost ? "The app makes a backup first, so you can undo the reset." : lost === selected.size ? `The backup cannot bring back ${gone}. ${again}` : `The app makes a backup first, so you can undo the reset, except for ${gone}. ${again}`;
    footer.textContent = simple ? "" : lost ? `The backup cannot bring back ${items(lost)} (macOS permissions and Keychain items).` : "The app makes a backup first.";
    sharedLine.textContent = sharedNote(all.filter((f) => selected.has(f.id)));
    sharedLine.hidden = !sharedLine.textContent;
    confirm.textContent = `${removal ? "Remove" : "Reset"} ${selected.size ? things(selected.size, removal) : ""}`.trim();
    confirm.disabled = selected.size === 0;
  }

  const areaName = (area) => AREAS[area]?.name ?? `${coders(apps)} for the terminal`;

  function areaList(area) {
    const mine = all.filter((f) => f.area === area);
    if (!mine.length) return null;
    const ids = mine.map((f) => f.id);
    const count = h("span.count");
    const box = h("input", {
      type: "checkbox",
      "aria-label": `All items in ${areaName(area)}`,
      onchange: () => {
        ids.forEach((id) => (box.checked ? selected.add(id) : selected.delete(id)));
        update();
      },
    });
    areaBoxes.set(area, { box, ids, count });
    return h(
      "div.pick-area",
      null,
      box,
      h(
        "details",
        { open: Boolean(only) && only.length <= 12 },
        h("summary", null, h("span", null, areaName(area)), count, icon("chevron")),
        h(
          "ul",
          null,
          mine.map((f) => {
            const input = h("input", { type: "checkbox", onchange: () => (input.checked ? selected.add(f.id) : selected.delete(f.id), update()) });
            boxes.set(f.id, input);
            return h(
              "li",
              null,
              h(
                "label",
                null,
                input,
                h("span", null, itemText(f)),
              ),
            );
          }),
        ),
      ),
    );
  }

  /** The text of one item: its name and what the reset does. */
  function itemText(f) {
    const caution = f.details.find((d) => d.label === "Caution");
    const name = nameOf(f);
    return [options.label(f), h(name.code ? "code" : "span.pick-title", null, name.text), h("span.pick-effect", null, f.reset.effect, !f.reset.undo && " Not in the backup."), caution && h("span.pick-caution", null, caution.value)];
  }

  const lists = all.length === 1 ? h("p.card.one", null, itemText(all[0])) : [...Object.keys(AREAS), "programs"].map(areaList);
  const warning = openNow(running, apps, removal);
  sheet.oncancel = null;
  const choices = [
    !only &&
      presets.length > 0 &&
      h(
        "fieldset.answers",
        null,
        h("legend.hidden", null, "How much do you want to reset?"),
        presets.map((p) => h("label.choice", null, p.input, h("span", null, h("strong", null, p.title), h("span.choice-count", null, items(p.ids.length)), h("span.choice-text", null, p.text)), tile(p.name))),
      ),
    only ? lists : h("details.own-choice", { open: !presets.length }, h("summary", null, h("strong", null, "Choose the items yourself"), own, icon("chevron")), lists, h("p.quiet", null, "The app does not select settings that a project shares, or hooks that can block an action. Limits always stay.")),
    sharedLine,
  ];
  if (simple) {
    // The items of one area have their own sentence about the effect.
    const one = only && all.every((f) => f.area === all[0].area) && all[0].area;
    sheet.replaceChildren(
      h("header.with-tile", null, tile("undo"), h("div", null, heading, h("p.quiet", null, one ? AREAS[one].after : say("{ai} loses this access and must ask you again.")))),
      h(
        "div.sheet-body",
        null,
        warning && h("p.warning", null, warning),
        h("ul.facts", null, h("li", null, icon("check"), backup), h("li", null, icon("connections"), shared)),
        h("details.wider", { open: !only && !presets.length }, h("summary.quiet-button", null, only ? (all.length === 1 ? "See the item" : "See the items") : "Reset more, or choose yourself", icon("chevron")), h("div", null, choices)),
      ),
      h("footer", null, footer, h("button.plain", { type: "button", onclick: () => sheet.close() }, "Cancel"), confirm),
    );
    update();
    sheet.showModal();
    // Not on the button: a second Enter must not start the reset.
    heading.focus();
    return;
  }
  sheet.replaceChildren(
    h(
      "header",
      null,
      h("h2", null, removal ? `Remove the terminal ${apps.length > 1 ? "versions" : "version"}` : !only ? "How much do you want to reset?" : only.length === 1 ? "Reset this item" : `Reset ${items(only.length)}`),
      removal && h("p.quiet", null, `${{ claude: "The Claude app, its Code tab, your", chatgpt: "The ChatGPT app, your" }[desktop.length === 1 && desktop[0]] ?? (desktop.length ? "The desktop apps, your" : "Your")} settings and your conversations stay.`),
      !removal && !only && report.only && h("p.quiet", null, `This is only for ${APPS[report.only].title}. ${all.some((f) => f.apps.length > 1) ? "Items with the label “Both” also change for the other assistant." : "The other assistant does not change."}`),
    ),
    h(
      "div.sheet-body",
      null,
      warning && h("p.warning", null, warning),
      left && h("p", null, left),
      choices,
    ),
    h("footer", null, footer, h("button.plain", { type: "button", onclick: () => sheet.close() }, "Cancel"), confirm),
  );
  update();
  sheet.showModal();
}
