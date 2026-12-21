# Instructions for coding agents

DeAgent is a macOS app (Rust, Tauri 2, plain HTML/CSS/JavaScript). It shows and resets the access that Claude, ChatGPT and Codex have on a Mac.

## Safety

- **Never run a scan, a reset or a program removal on the real Mac of the user.** Use the fake Mac: `cargo test -p cleaner-core`, or `cargo run -p cleaner-core --example preview` and <http://127.0.0.1:4173>.
- To start the app itself, set `DEAGENT_DEMO=/an/empty/folder`. The app then uses that folder as the Mac and starts no system tools.
- Do not read `~/.claude`, `~/.codex` or the data of the desktop apps of the user.

## Commands

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p cleaner-core
npx @tauri-apps/cli@2 build   # target/release/bundle/macos/DeAgent.app
```

## Map of the code

- `crates/cleaner-core/src/scan/` one file for each place. `session.rs` is the only entry point for the window.
- `crates/cleaner-core/src/reset.rs`, `backup.rs` changes and their way back
- `crates/cleaner-core/tests/support/mod.rs` the fake Mac
- `src-tauri/` the window. A new command needs an entry in `build.rs`, `capabilities/main.json`, `src/main.rs` and in `examples/preview.rs`.
- `ui/` the interface. No build step, no libraries, no inline styles (the content security policy blocks them).

## Rules

- A change on the disk always goes through the backup.
- The window gives only IDs to the engine, never paths.
- Never show the value of a key.
- No network requests.
- Text in simple English: short sentences, active verbs.
- Red and orange only show risk. Lime is the only strong color.
