# What DeAgent finds and resets

- [The areas](#the-areas)
- [Reset](#reset)
- [Remove only the terminal versions](#remove-only-the-terminal-versions)
- [Backups](#backups)

## The areas

| Area | Claude | ChatGPT and Codex |
| --- | --- | --- |
| Mac permissions | Accessibility, Screen Recording, Full Disk Access, computer use | The same, also for the helper Codex Computer Use, and Locked Use |
| Files and folders | Trusted folders, file rules, more folders | Trusted folders, folders outside the sandbox, permission profiles |
| Commands | Commands without a question, permission modes | Command rules, sandbox modes, approval modes |
| Connections | MCP servers, connectors, SSH computers | MCP servers, remote control |
| Automatic jobs | Hooks, scheduled tasks, launch agents, cron jobs | The same |
| Add-ons | Plugins, skills, agents, extensions of the app | Plugins, plugin sources, skills, agents |
| Browsers and editors | Browser extension, native messaging hosts, editor add-ons | The same, also allowed websites |
| Sign-ins and keys | Saved sign-ins and API keys | The same |
| History | Conversations, file copies, logs | The same |

The app reads the names of keys and never shows their values.

Each item has a reach (small part, one project, large part, whole Mac) and a risk (low, medium, high).

The app does not find:

- access that you gave online on claude.ai or chatgpt.com, for example to a mail or calendar account. Remove it there.
- Location Services and Login Items. Look in System Settings.

Some places of the ChatGPT app have no official description. For these, the app uses facts from the user community: the folder of the scheduled tasks and the ID of the browser extension.

## Reset

| Selection | What it resets |
| --- | --- |
| Only the risky items | All items with a high risk |
| All permissions | Permissions, trusted folders, approvals and servers |
| Clean slate | Also add-ons, jobs, sign-ins and history |

You can also choose each item yourself. In the advanced mode, you can reset one item, one group or one area from its page.

- **Limits stay.** The app never removes rules that block an assistant.
- **Your comments stay.** The app removes only the selected entries from `config.toml`, JSON and rules files.
- **Some items are never selected for you:** settings that a project shares with other people, and hooks that can block an action.
- **Quit the assistants first.** The app does not move the data of an app while that app is open. An open terminal session can write its old settings again.
- **Some items need you.** For example, only you can remove the Full Disk Access of your terminal, or turn off Locked Use in the ChatGPT app. The app shows the steps.
- **Desktop apps share settings with the terminal.** Claude Code and the Code tab of the Claude app use the same files, for example `~/.claude/settings.json`. Codex and the ChatGPT app both use `~/.codex`. A reset changes both. The app shows this in the details of the item ("Also for").

## Remove only the terminal versions

The Claude app has its own copy of Claude Code, and the ChatGPT app has its own copy of Codex. They do not need the `claude` and `codex` commands in your terminal. On the **Programs** page of the advanced mode, "Remove the terminal versions…" removes these commands. The desktop apps, your settings and your conversations stay.

| Installed with | What the app does |
| --- | --- |
| Standard installer, old installer | Moves the program files into a backup |
| npm, in your home folder (nvm, fnm, mise, asdf) | Moves the package and its command into a backup |
| npm, in a system folder | Shows the `npm` command that removes it |
| Homebrew, Bun, Volta, pnpm | Shows the command of that tool |
| Not known, for example your own script | Changes nothing |

Before the removal, the app tells you which background jobs use the command. The Claude Code add-on for JetBrains editors also needs `claude`. The add-on for VS Code has its own copy.

## Backups

Each reset first makes a backup in `~/Library/Application Support/DeAgent/Backups`. Only your user account can read it. A backup can contain keys and conversations, so delete it when you do not need it.

The app had the name Claude Cleaner before. It also shows, restores and deletes the backups in `~/Library/Application Support/Claude Cleaner/Backups`.

A restore cannot bring back macOS permissions and Keychain items. The assistants ask for them again when they need them.

The app keeps all backups until you delete them. If you want, choose a time in Settings after which the app deletes old backups.
