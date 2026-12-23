<div align="center">

<img src="docs/images/icon.png" width="112" height="112" alt="">

# DeAgent

**See it. Take it back.**

See what Claude, ChatGPT and Codex can access on your Mac, and reset it.

[![CI](https://github.com/christianheidorn/deagent/actions/workflows/ci.yml/badge.svg)](https://github.com/christianheidorn/deagent/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-c6f24e?labelColor=141712)](LICENSE)
![macOS 12 or newer](https://img.shields.io/badge/macOS-12_or_newer-c6f24e?labelColor=141712)
![Made with Rust and Tauri](https://img.shields.io/badge/Rust_+_Tauri-c6f24e?labelColor=141712)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/home-light.webp">
  <img src="docs/images/home-dark.webp" width="860" alt="The Home page of DeAgent. It says that AI has 35 risky permissions. Below it, seven lines show what AI can do, for example use your files or run commands.">
</picture>

</div>

AI assistants collect access with time: a permission here, a trusted folder there, a command that runs without a question. macOS shows only a part of it. The rest is in settings files that most people never open.

DeAgent does one job. It scans your Mac, shows this access on one page in simple words, and resets what you select.

- **Everything in one place.** Nine areas: Mac permissions, files and folders, commands, connections, automatic jobs, add-ons, browsers and editors, sign-ins and keys, and history.
- **Clear words.** Each item has a risk, a reach, and one sentence that tells you what it means.
- **Simple for everyone.** The app shows only the risky permissions. Reset them in one step, or go through them one by one.
- **Everything for experts.** The advanced mode shows each item, a map and a search. Reset one item, one group, one area, or start with a clean slate.
- **A way back.** Each reset makes a backup first.
- **Private.** The app uses no network. It never shows the values of your keys.

> [!NOTE]
> DeAgent is an independent project, and not a product of Anthropic or OpenAI. Claude is a trademark of Anthropic. ChatGPT and Codex are trademarks of OpenAI.

## Install

There is no finished download yet. You can build the app yourself in a few minutes.

You need macOS 12 or newer, the Xcode command line tools (`xcode-select --install`), [Rust](https://rustup.rs) and [Node.js](https://nodejs.org).

```bash
git clone https://github.com/christianheidorn/deagent.git
```

```bash
cd deagent && npx @tauri-apps/cli@2 build
```

```bash
open target/release/bundle/macos/DeAgent.app
```

You can move `DeAgent.app` to your Applications folder.

### Full Disk Access

macOS shows its permission list only to apps with Full Disk Access. Without it, the app works, but it cannot show single macOS permissions, and it does not look for projects in Desktop, Documents, Downloads, Movies, Music, Pictures and on external disks. Home tells you what is missing.

Open System Settings → Privacy & Security → Full Disk Access, add DeAgent, and open the app again. macOS can ask for this again after each new build, because a build of your own has no developer signature.

## Use

DeAgent starts in a simple mode with three pages. **Advanced mode**, the switch at the bottom of the sidebar, shows all pages. The app remembers your choice.

| Page | What it is for |
| --- | --- |
| **Home** | One answer: how many risky permissions AI has, what it can do with them, and what only you can change |
| **Check** | One simple question for each area, with three answers: reset the risky ones, reset all, or keep all |
| **Backups** | The way back after a reset |
| **Settings** (⌘,) | Light, dark or system appearance, the scan, and the time to keep backups |

These pages are only in the advanced mode:

| Page | What it is for |
| --- | --- |
| **Map** | How far the assistants can reach. A dot far from the center can reach more of the Mac |
| **The nine areas** | All items of the area, with the risk, the reach and the effect of a reset |
| **All items** | Search (⌘F) and filters |
| **Limits, Programs** | The rules that protect the Mac, and the installed programs |

The switch at the top of the sidebar shows all assistants or only one.

| Name in the app | What it includes |
| --- | --- |
| Claude | The Claude app with its Code tab, Claude Code in the terminal, the browser extension |
| ChatGPT | The ChatGPT app, Codex in the terminal, ChatGPT Classic, the helper Codex Computer Use, ChatGPT Atlas, the browser extension |

[**What DeAgent finds and resets**](docs/what-it-finds.md) has all the details, also for the backups and for the removal of the terminal versions.

<table>
  <tr>
    <td><img src="docs/images/check-dark.webp" alt="The Check asks: Can AI see and control this Mac? Three answers are below the question."></td>
    <td><img src="docs/images/advanced-dark.webp" alt="The Home page in the advanced mode. The sidebar shows all pages, and the page shows all numbers."></td>
  </tr>
  <tr>
    <td><img src="docs/images/map-dark.webp" alt="The Map shows the nine areas around the word AI."></td>
    <td><img src="docs/images/commands-dark.webp" alt="The page Commands shows a list of commands that run without a question."></td>
  </tr>
</table>

<sub>All pictures show the fake Mac from the tests, not a real person's data.</sub>

## Is it safe?

- **It asks before it changes something.** You see each item and the effect of its reset.
- **It makes a backup first.** If the backup fails, the app changes nothing. A restore brings back each file without a difference. Two things cannot come back: macOS permissions and Keychain items. The assistants ask for them again when they need them.
- **It keeps your limits.** Rules that block an assistant stay.
- **It does not guess.** It never resets settings that a project shares with other people, unless you select them yourself.

The [security policy](SECURITY.md) has the promises of the app and the place in the code for each one.

**What it cannot do:** it does not see access that you gave online, for example on claude.ai or chatgpt.com. It is not a virus scanner.

## Development

```bash
cargo test -p deagent-core
```

```bash
cargo run -p deagent-core --example preview
```

The second command shows the real interface at <http://127.0.0.1:4173> with a fake Mac. The tests and the preview never read your real settings.

| Document | Content |
| --- | --- |
| [Contribute](CONTRIBUTING.md) | How to send a change |
| [Architecture](docs/architecture.md) | The parts of the app and how they work together |
| [Releases](docs/releasing.md) | How to make a version, with signature and notarization |
| [AGENTS.md](AGENTS.md) | Rules for coding agents |
| [Changelog](CHANGELOG.md) | What changed |
| [Security](SECURITY.md) · [Support](SUPPORT.md) · [Code of conduct](CODE_OF_CONDUCT.md) | How we work together |

## License

[MIT](LICENSE) © 2026 Christian Heidorn
