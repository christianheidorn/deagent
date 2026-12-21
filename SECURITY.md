# Security policy

DeAgent reads and changes files that control what AI assistants can do on a Mac. A security problem in this app is important.

## Report a problem

**Do not open a public issue.** Use [a private report on GitHub](https://github.com/christianheidorn/deagent/security/advisories/new).

Include these facts if you can:

- the version of DeAgent and of macOS
- the steps that show the problem
- the result that you expect, and the result that you get

Do not include real keys or conversations. The goal is a first answer in 7 days. After a correction is available, the report becomes public and names you, if you agree.

## Supported versions

Only the newest version gets security corrections.

## What the app promises

A report about one of these points is always welcome.

| Promise | How the code does it |
| --- | --- |
| No network | The app has no code for network requests. The window cannot load content from the network, because of its [content security policy](src-tauri/tauri.conf.json) |
| No values of keys | The scan gives only the names of keys to the window. A [test](crates/cleaner-core/tests/scan_and_reset.rs) looks for the values in the full report |
| The window cannot select files | The window sends only the ID of an item. The [engine](crates/cleaner-core/src/session.rs) gets the path from its own last scan |
| Text from files is never code | All text from the scan goes into the page [as text](ui/dom.js), never as HTML |
| A backup before each change | If the app cannot make the backup, it changes nothing |
| Private backups | Only your user account can open the backup folder |

## Limits of the app

- DeAgent is not a virus scanner. It looks at the settings of known assistants. It does not find an unknown program that acts against you.
- It shows the access at the time of the scan.
- It does not see access that you gave online, for example on claude.ai or chatgpt.com.
- A backup can contain keys and conversations. Delete it when you do not need it.
