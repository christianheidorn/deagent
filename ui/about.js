// The page about this app: the developer, the source code and the license.

import { h, icon, tile } from "./dom.js";
import { APP, TAGLINE } from "./words.js";

export function aboutPage(about, call) {
  const open = (page, text) => h("button.plain", { type: "button", onclick: () => call("open_page", { page }) }, icon("open"), text);
  const fact = (name, label, title, text, action) => h("li.card", null, tile(name), h("div", null, h("p.quiet", null, label), h("h2", null, title), h("p", null, text), action));
  return [
    h(
      "header.about-head",
      null,
      h("img.about-mark", { src: "mark.svg", alt: "" }),
      h("h1", null, APP),
      h("p", null, TAGLINE),
      h("p.about-version", null, `Version ${about.version}`),
    ),
    h(
      "ul.facts-grid",
      null,
      fact("person", "Developer", about.developer, `${about.developer} made this app. It is an independent project, and not a product of Anthropic or OpenAI.`, about.website && open("website", "Open the website")),
      fact(
        "commands",
        "Source code",
        `Open source, ${about.license} license`,
        about.source ? "You can read all the code, change it and share it." : "You can read all the code, change it and share it. The code is not online yet.",
        about.source && h("div.row-actions", null, open("source", "View the source code"), open("issues", "Report a problem")),
      ),
      fact("lock", "Privacy", "Your data stays on this Mac", "The app sends no data to other computers. It never shows the values of your keys."),
      fact("clean", "Made with", "Rust, Tauri and SQLite", "The interface uses the web view of macOS."),
    ),
  ];
}
