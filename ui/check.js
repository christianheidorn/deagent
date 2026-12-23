// The check: one question for each area, then a summary. The usual answer is
// one click. The list of items is there for people who want more control.

import { h, icon, items, plural, tile } from "./dom.js";
import { openNow } from "./sheet.js";
import { AREAS, RISK, canPreset, isYours, nameOf, rank, say, sharedNote } from "./words.js";

/** Makes the questions, with the recommended answer for each one. */
export function makeCheck(report, advanced) {
  const steps = Object.keys(AREAS)
    .map((area) => {
      const mine = report.findings.filter((f) => f.kind === "grant" && f.area === area).sort((a, b) => rank(RISK, b.risk) - rank(RISK, a.risk));
      const all = mine.filter(canPreset).map((f) => f.id);
      const risky = mine.filter((f) => canPreset(f) && f.risk === "high").map((f) => f.id);
      return {
        area,
        auto: mine.filter((f) => f.reset.mode === "auto"),
        yours: mine.filter((f) => f.reset.mode === "manual" && f.risk !== "low"),
        high: mine.filter((f) => f.risk === "high").length,
        all,
        risky,
        chosen: new Set(risky),
      };
    })
    // The simple mode asks only about the areas with a risky item that the app can reset.
    .filter((s) => (advanced ? s.auto.length || s.yours.length : s.risky.length))
    .sort((a, b) => (b.high > 0) - (a.high > 0));
  return { steps, at: 0 };
}

export function checkPage(app) {
  const { check } = app;
  return [check.at < check.steps.length ? question(app, check.steps[check.at]) : summary(app)];
}

const same = (set, ids) => set.size === ids.length && ids.every((id) => set.has(id));

function frame({ check, go, move }, body, foot) {
  const n = check.steps.length;
  return h(
    "section.check",
    { onkeydown: (e) => e.key === "Enter" && !e.target.closest("button, summary") && (e.preventDefault(), e.currentTarget.querySelector(".check-foot .next")?.click()) },
    h(
      "header.check-top",
      null,
      h(
        "ol.steps",
        { "aria-hidden": "true" },
        check.steps.map((_, i) => h(i < check.at ? "li.past" : i === check.at ? "li.now" : "li")),
      ),
      h("p", null, check.at < n ? `Question ${check.at + 1} of ${n}` : "Summary"),
      h("button.quiet-button", { type: "button", onclick: () => go("home") }, "Close"),
    ),
    body,
    h(
      "footer.check-foot",
      null,
      check.at > 0 && h("button.plain.large", { type: "button", onclick: () => move(check.at - 1) }, "Back"),
      h("span.space"),
      foot,
    ),
  );
}

function question(app, step) {
  const { check, move, call, wide } = app;
  const area = AREAS[step.area];
  const total = step.auto.length;
  const boxes = new Map();
  const own = h("p.own", { hidden: true });
  const answers = [
    step.risky.length > 0 && step.risky.length < step.all.length && ["risky", "Reset the risky ones", `${step.risky.length} of ${items(total)}. The others stay.`, step.risky],
    step.all.length > 0 && ["all", total === 1 ? "Reset it" : "Reset all", area.after, step.all],
    step.all.length > 0 && ["keep", total === 1 ? "Keep it" : "Keep all", "Nothing changes here.", []],
  ]
    .filter(Boolean)
    .map(([id, name, text, ids]) => ({ name, text, ids, tip: step.risky.length > 0 && same(new Set(step.risky), ids), input: h("input", { type: "radio", name: "answer", value: id, onchange: () => choose(ids) }) }));

  function choose(ids) {
    step.chosen = new Set(ids);
    update();
  }
  function update() {
    for (const [id, box] of boxes) box.checked = step.chosen.has(id);
    for (const a of answers) a.input.checked = same(step.chosen, a.ids);
    own.hidden = answers.some((a) => a.input.checked) || !answers.length;
    own.textContent = `Your own choice: reset ${step.chosen.size} of ${items(total)}.`;
  }

  const list =
    total > 0 &&
    h(
      "details.card.choose",
      { open: app.advanced && wide.matches },
      h("summary", null, h("strong", null, total === 1 ? "The item" : `The ${items(total)}`), h("span.quiet", null, "Selected items lose their access"), icon("chevron")),
      h(
        "ul",
        null,
        step.auto.map((f) => {
          const box = h("input", { type: "checkbox", onchange: () => (box.checked ? step.chosen.add(f.id) : step.chosen.delete(f.id), update()) });
          boxes.set(f.id, box);
          const name = nameOf(f);
          return h(
            "li",
            null,
            h(
              "label",
              null,
              box,
              h("span.choose-text", null, h(name.code ? "code" : "strong", null, name.text), h("span", null, f.summary), !canPreset(f) && h("span.note", null, "A project or a safety rule can need this. The app does not select it for you.")),
              app.label(f),
              h(`span.mark.${f.risk}`, { title: `${f.risk[0].toUpperCase()}${f.risk.slice(1)} risk` }),
            ),
          );
        }),
      ),
    );

  const body = h(
    "div.check-body",
    null,
    h(
      "div.ask",
      null,
      tile(step.area),
      h("h1", { tabindex: -1 }, area.question),
      h("p.why", null, area.why),
      answers.length > 0 &&
        h(
          "fieldset.answers",
          null,
          h("legend.hidden", null, area.question),
          answers.map((a) => h("label.choice", null, a.input, h("span", null, h("strong", null, a.name), a.tip && h("span.tag", null, "Recommended"), h("span.choice-text", null, a.text)))),
        ),
      own,
      app.advanced &&
        step.yours.length > 0 &&
        h(
          "div.yours",
          null,
          h("h2", null, icon("hand"), "Only you can change this"),
          h(
            "ul",
            null,
            step.yours.map((f) =>
              h(
                "li",
                null,
                h("strong", null, nameOf(f).text, app.label(f)),
                h("p", null, f.reset.effect),
                f.reset.link ? h("button.plain", { type: "button", onclick: () => call("open_link", { id: f.id }) }, f.reset.link.label) : f.source && h("button.plain", { type: "button", onclick: () => call("show_in_finder", { id: f.id }) }, "Show in Finder"),
              ),
            ),
          ),
        ),
    ),
    list,
  );
  if (!list || !app.advanced) body.classList.add("single");
  update();
  const last = check.at === check.steps.length - 1;
  return frame(app, body, [
    !last && h("button.quiet-button", { type: "button", title: "The app uses the recommended answers for the other questions", onclick: () => move(check.steps.length) }, "Skip to the summary"),
    h("button.main.large.next", { type: "button", onclick: () => move(check.at + 1) }, last ? "See the summary" : "Continue"),
  ]);
}

function summary(app) {
  const { check, report, call, move, go, perform } = app;
  const ids = check.steps.flatMap((s) => [...s.chosen]);
  const found = report.findings.filter((f) => ids.includes(f.id));
  const lost = found.filter((f) => !f.reset.undo).length;
  const yours = app.advanced ? check.steps.reduce((n, s) => n + s.yours.length, 0) : report.findings.filter(isYours).length;
  const open = h("p.warning", { hidden: true });
  if (ids.length) {
    call("running").then((running) => {
      const now = openNow(running ?? {}, report.apps, false);
      if (!now) return;
      open.hidden = false;
      open.replaceChildren(...now);
    });
  }
  const body = h(
    "div.check-body.single",
    null,
    h(
      "div.ask",
      null,
      tile(ids.length ? "check" : "done", ids.length ? "accent" : "good"),
      h("h1", { tabindex: -1 }, ids.length ? `Ready to reset ${items(ids.length)}` : "You keep everything"),
      h("p.why", null, ids.length ? "Look at your answers. The app makes a backup first, then it resets the items." : "Nothing changes on this Mac. You can do the check again at any time."),
      open,
      h(
        "ul.card.answers-list",
        null,
        check.steps.map((s, i) =>
          h(
            "li",
            null,
            tile(s.area),
            h("span.link-text", null, h("strong", null, AREAS[s.area].name), h("span", null, !s.auto.length ? "Only you can change this" : s.chosen.size ? `Reset ${s.chosen.size} of ${s.auto.length}` : "Keep all")),
            h("button.quiet-button", { type: "button", onclick: () => move(i), "aria-label": `Change: ${AREAS[s.area].name}` }, s.auto.length ? "Change" : "Show"),
          ),
        ),
      ),
      h(
        "ul.facts",
        null,
        lost > 0 && h("li", null, icon("undo"), say(`The backup cannot bring back ${items(lost)} (macOS permissions and Keychain items). {ai} asks for them again.`)),
        sharedNote(found) && h("li", null, icon("programs"), sharedNote(found)),
        yours > 0 && h("li", null, icon("hand"), `${plural(yours, "other item needs", "other items need")} you. The app shows the steps after the reset.`),
      ),
    ),
  );
  return frame(app, body, ids.length ? h("button.main.large.next", { type: "button", onclick: () => perform(ids) }, `Reset ${items(ids.length)}`) : h("button.main.large.next", { type: "button", onclick: () => go("home") }, "Done"));
}
