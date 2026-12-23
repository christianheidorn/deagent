# Architecture

DeAgent has three parts. Each part knows only the part below it.

```mermaid
flowchart TD
  ui["ui/<br/>HTML, CSS, JavaScript"] -- "commands with IDs" --> window["src-tauri/<br/>the window"]
  window --> session["deagent-core: Session"]
  session --> scan["scan/<br/>one file for each place"]
  session --> reset["reset"]
  reset --> backup["backup"]
  scan --> mac[("The Mac<br/>files, databases, macOS tools")]
  reset --> mac
  backup --> folder[("~/Library/Application Support/DeAgent")]
```

| Folder | Content |
| --- | --- |
| `crates/deagent-core` | The engine: the scan, the reset, the backups and the settings of the app |
| `crates/deagent-core/tests/support` | The fake Mac for the tests and the preview |
| `crates/deagent-core/examples/preview.rs` | Shows the interface in a browser with the fake Mac |
| `src-tauri` | The window, the menu and the list of permitted commands |
| `ui` | The interface. No build step and no libraries |
| `docs` | The documents and the pictures |

## Scan

`Session::scan` starts all scanners in [`scan/`](../crates/deagent-core/src/scan). They run at the same time. Each one adds findings, and gaps for places that it could not read.

A finding has an area, a title, one sentence, the types of access, a reach (small part, one project, large part, whole Mac), a risk (low, medium, high), its source, and one of three ways to reset it:

- `Auto`: the app can do it. The finding contains the action.
- `Manual`: only the user can do it. The finding contains the steps.
- `None`: there is nothing to do.

The settings files can have comments and a special order. The scan reads JSON and TOML without a change to them.

## Reset

The window sends the IDs of the selected items. `Session` finds them in its own last report, so the window cannot ask for a change to another file.

1. The app makes a backup folder with a `manifest.json`. If this fails, it stops.
2. For each settings file, it makes a copy and removes only the selected entries. Comments and the order of the other entries stay.
3. Folders and files that go away move into the backup.
4. macOS permissions go through `tccutil`, Keychain items through `security`.

The manifest is on the disk before each step, so a backup is also complete after a crash.

## Restore

A restore goes from the last step to the first. If no program changed a file after the reset, the old file comes back without a difference. If a program changed it, the app puts back only the removed entries and never replaces a newer value.

## Window

[`capabilities/main.json`](../src-tauri/capabilities/main.json) lists all commands that the page can use. The content security policy in [`tauri.conf.json`](../src-tauri/tauri.conf.json) permits no network, no inline code and no inline styles.

## The two modes

The simple mode and the advanced mode use the same report and the same reset. The simple mode shows fewer pages and only the items with a high risk. A link to another page turns the advanced mode on. The list of the pages is `SIMPLE` in [`main.js`](../ui/main.js), and the six lines on Home are `LINES` in [`words.js`](../ui/words.js).

An item with a high risk is in one of two groups: the app can reset it (`isRisky`), or it needs the user (`isYours`). A line never says "nothing is risky" when an item in it needs the user.

## Settings of the app

They are in `~/Library/Application Support/DeAgent/settings.json`. The app uses the standard value for each setting that is missing or not correct.

## Demo mode

With `DEAGENT_DEMO=/a/folder`, the app uses that folder as the Mac and starts no system tools.
