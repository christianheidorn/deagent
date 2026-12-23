// The words of the user interface for the values in a report.

import { items } from "./dom.js";

/** The name of this app */
export const APP = "DeAgent";
export const TAGLINE = "See it. Take it back.";

/** The assistants: the short name, the name of the coding tool, and the title of the card. */
export const APPS = {
  claude: { name: "Claude", coder: "Claude Code", title: "Claude", also: "The Code tab of the Claude app" },
  chatgpt: { name: "ChatGPT", coder: "Codex", title: "ChatGPT and Codex", also: "The ChatGPT app" },
};

let who = "AI";
/** Sets the name for all texts: one assistant, or "AI" for more than one. */
export const speakOf = (apps) => (who = appName(apps));
export const say = (text) => text.replaceAll("{ai}", who);
export const appName = (apps) => (apps.length === 1 ? APPS[apps[0]].name : "AI");

export const both = (list) => list.join(" and ");
export const coders = (apps) => both(apps.map((a) => APPS[a].coder));

/**
 * name: in the sidebar. about: one line for the page. question, why and after:
 * for the check. risky: one line for the home page when an item is high risk.
 */
export const AREAS = {
  mac: {
    name: "Mac permissions",
    about: "What macOS lets {ai} do. This includes the terminal that starts it.",
    question: "Can {ai} see and control this Mac?",
    why: "With these permissions, {ai} can see your screen, listen, or use other apps.",
    after: "{ai} must ask you again before it can do this.",
    risky: "{ai} can see or control large parts of this Mac",
  },
  folders: {
    name: "Files and folders",
    about: "Files that {ai} can use without a new question.",
    question: "Which files can {ai} use?",
    why: "{ai} can read or change these files and does not ask you first.",
    after: "{ai} must ask you again before it uses these files.",
    risky: "{ai} can use large parts of your disk",
  },
  commands: {
    name: "Commands",
    about: "What {ai} can start on this Mac without a question.",
    question: "Can {ai} run commands without a question?",
    why: "A command can change or delete files. With these rules, {ai} does not ask you first.",
    after: "{ai} asks you before it runs a command.",
    risky: "{ai} can run powerful commands without a question",
  },
  connections: {
    name: "Connections",
    about: "Online services and helper programs that {ai} is connected to.",
    question: "Can {ai} use these services?",
    why: "Through these connections, {ai} can use other programs and online services.",
    after: "{ai} loses these connections. You can add them again.",
    risky: "New helper programs can start without a question",
  },
  automation: {
    name: "Automatic jobs",
    about: "What starts without you.",
    question: "Can {ai} work when you are not there?",
    why: "These jobs and commands start automatically. You do not see a question.",
    after: "These jobs do not start any more.",
    risky: "A powerful job starts without you",
  },
  extensions: {
    name: "Add-ons",
    about: "Plugins, skills and extensions that give {ai} more functions.",
    question: "Do you still need these add-ons?",
    why: "An add-on can have the same rights as you. Keep only the ones that you know.",
    after: "{ai} loses these add-ons. You can install them again.",
    risky: "An add-on has many rights",
  },
  browsers: {
    name: "Browsers and editors",
    about: "The connections to your browsers and code editors.",
    question: "Can {ai} use your browser?",
    why: "In your browser, {ai} can use the websites where you are signed in.",
    after: "{ai} must ask you again before it uses your browser.",
    risky: "{ai} can use your browser without a question",
  },
  sign_ins: {
    name: "Sign-ins and keys",
    about: "Saved sign-ins and keys. This app never shows their values.",
    question: "Can these sign-ins and keys stay?",
    why: "{ai} can use these keys. If a key is stored as text, other programs can read it too.",
    after: "You must sign in again.",
    risky: "Some keys are stored as text that all programs can read",
  },
  history: {
    name: "History",
    about: "What {ai} remembers about your work on this Mac.",
    question: "Can {ai} keep your history?",
    why: "{ai} keeps your conversations and copies of files on this Mac.",
    after: "{ai} forgets your conversations on this Mac. The backup keeps a copy.",
    risky: "{ai} keeps private data",
  },
};

for (const words of Object.values(AREAS)) {
  for (const [key, text] of Object.entries(words)) Object.defineProperty(words, key, { get: () => say(text), enumerable: true });
}

/** The desktop apps that have their own copy of the coding tool. */
const MAIN_APPS = { claude: "Claude app", chatgpt: "ChatGPT app" };
export const mainApps = (findings) => Object.keys(MAIN_APPS).filter((a) => findings.some((f) => f.area === "programs" && f.group === MAIN_APPS[a]));

/** The text about the installed programs. */
export function aboutPrograms(findings) {
  const apps = mainApps(findings);
  if (!apps.length) return "Copies of the coding tools on this Mac.";
  if (apps.length > 1) return "The Claude app and the ChatGPT app have their own copies of Claude Code and Codex. You can remove the terminal versions and continue to use the apps. Your settings stay.";
  return apps[0] === "claude"
    ? "The Claude app has its own copy of Claude Code. You can remove the terminal version and continue to use the Code tab. Both use the same settings, and these stay."
    : "The ChatGPT app has its own copy of Codex. You can remove the terminal version and continue to use the app. Both use the same settings, and these stay.";
}

/** Main apps first, then the terminal, then the other programs. */
export const programRank = (f) => (Object.values(MAIN_APPS).includes(f.group) ? 0 : f.group === "Terminal" ? 1 : 2);

/** The Code tab is easy to forget, so a reset tells it. Codex and the ChatGPT app are always together. */
export function sharedNote(findings) {
  const n = findings.filter((f) => f.shared && f.apps.includes("claude")).length;
  return n ? `${items(n)} also ${n === 1 ? "applies" : "apply"} to the Code tab of the Claude app.` : "";
}

/** What an assistant can do: name and icon. */
export const ACCESS = {
  read_files: ["Read files", "file"],
  change_files: ["Change files", "pencil"],
  run_commands: ["Run commands", "commands"],
  use_network: ["Use the network", "globe"],
  control_mac: ["Control apps", "cursor"],
  see_screen: ["See the screen", "mac"],
  listen: ["Use the microphone or camera", "mic"],
  personal_data: ["Read personal data", "person"],
  use_accounts: ["Use your accounts", "sign_ins"],
  keep_data: ["Keep your data", "history"],
};

export const REACH = ["item", "project", "account", "mac"];
export const REACH_NAME = {
  item: "Small part",
  project: "One project",
  account: "Large part",
  mac: "Whole Mac",
};

export const RISK = ["low", "medium", "high"];
export const RISK_NAME = { low: "Low risk", medium: "Medium risk", high: "High risk" };

/** Groups whose titles are rules or commands. */
const CODE_GROUPS = new Set([
  "Commands without a question",
  "File rules",
  "Web rules",
  "Other tool rules",
  "Server tools without a question",
  "Hooks",
  "Keys in settings",
  "Keys in terminal settings",
]);

/** Changes a rule such as `Read(~/Documents/**)` into words. */
export function nameOf(f) {
  const t = f.title;
  let m;
  if ((m = t.match(/^(?:Bash|PowerShell)\((.*)\)$/s))) return { text: m[1].replace(/(:| )\*$/, " …"), code: true };
  if ((m = t.match(/^WebFetch\(domain:(.*)\)$/))) return { text: `Read ${m[1]}` };
  if (t === "WebSearch") return { text: "Search the web" };
  if (t === "WebFetch") return { text: "Read all websites" };
  if ((m = t.match(/^(Read|Edit|Write)(?:\((.*)\))?$/))) {
    const verb = m[1] === "Read" ? "Read" : "Change";
    // In a rule, `//` is the start of the disk and `/` is the project folder.
    const path = m[2]?.replace(/\/\*\*$/, "").replace(/^\/(?!\/)/, "").replace(/^\/\//, "/");
    return { text: !path || path === "**" || path === "*" ? `${verb} all files` : `${verb} ${path}` };
  }
  if ((m = t.match(/^mcp__(.+?)(?:__(.+))?$/))) {
    const tool = !m[2] || m[2] === "*" ? "All tools" : m[2].replace(/[_-]+/g, " ");
    return { text: `${tool[0].toUpperCase()}${tool.slice(1)} (${m[1].replace(/_/g, " ")})` };
  }
  if ((m = t.match(/^Automation: (.+)$/))) {
    const app = m[1].replace(/^com\.apple\./, "").replace(/^systemevents$/, "System Events");
    return { text: `Control ${app[0].toUpperCase()}${app.slice(1)}` };
  }
  return { text: t, code: CODE_GROUPS.has(f.group) && !(f.area === "sign_ins" && t.includes(" ")) };
}

/** The app never selects these items for you: team settings, and hooks that can block an action. */
export const canPreset = (f) => f.reset.mode === "auto" && f.reset.preset !== "pick";

export const rank = (list, value) => list.indexOf(value);

/** The simple mode shows six lines in place of the nine areas. */
export const LINES = [
  { id: "mac", icon: "mac", name: "See and control this Mac", areas: ["mac"] },
  { id: "folders", icon: "folders", name: "Use your files", areas: ["folders"] },
  { id: "commands", icon: "commands", name: "Run commands", areas: ["commands", "automation"] },
  { id: "online", icon: "browsers", name: "Use your browser and online services", areas: ["browsers", "connections", "extensions"] },
  { id: "sign_ins", icon: "sign_ins", name: "Use your sign-ins and keys", areas: ["sign_ins"] },
  { id: "history", icon: "history", name: "Remember your work", areas: ["history"] },
];

/**
 * All items with a high risk are in one of two groups. The app can reset the first
 * group. The second group needs the user: only the user can change these items, or
 * the app does not select them, for example the settings of a team.
 */
export const isRisky = (f) => f.kind === "grant" && f.risk === "high" && canPreset(f);
export const isYours = (f) => f.kind === "grant" && f.risk === "high" && !canPreset(f);
