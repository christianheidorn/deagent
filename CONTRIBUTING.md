# Contribute to DeAgent

Thank you for your help. This page tells you how to change the code and how to send your change.

## Ways to help

- **Tell us about a place that the scan does not know.** Assistants change often, so this helps most. Use the form ["A place that the scan does not find"](https://github.com/christianheidorn/deagent/issues/new/choose).
- Report a problem.
- Correct a text or a document.
- Write code. For a large change, open an issue first, so that we can agree on the idea.

Security problems go into a [private report](SECURITY.md).

## Prepare your Mac

You need macOS 12 or newer, the Xcode command line tools, [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) (only for the Tauri command and the check of the interface).

```bash
git clone https://github.com/christianheidorn/deagent.git
cd deagent
cargo test -p deagent-core
```

## Work with the fake Mac

You do not need real access data for your work, and you should not use it. The tests and the preview use a fake Mac in a temporary folder.

```bash
cargo run -p deagent-core --example preview
```

Then open <http://127.0.0.1:4173>. This is the real interface with the real scan and reset code. Options after `--` show other cases: `--no-full-disk-access`, `--app-open`, `--only-claude`, `--only-chatgpt`.

The [architecture](docs/architecture.md) tells you where each part is.

## Rules for the code

- **Safety first.** Each change on the disk goes through the backup. If the backup fails, nothing changes.
- **The window gives only IDs.** It never gives a path to the engine.
- **Never show the value of a key.** Also not in a message or a test result.
- **No network.** The app sends and loads nothing.
- **Be honest about the risk.** Do not make an item look more dangerous than it is.
- Give the source for a fact about an assistant: the address of the official documentation, or the word "community" in a comment.
- Keep it small. A new library needs a good reason.

## Rules for the words

All texts use simple English, near to ASD-STE100: short sentences, active verbs, one word for one thing. The texts for the areas are in [`ui/words.js`](ui/words.js).

## Before you send a pull request

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p deagent-core
```

- Add a test for new behavior. A new place in the scan needs an example in the [fake Mac](crates/deagent-core/tests/support/mod.rs).
- For a change in the interface, add a picture in light and in dark appearance.
- Add one line to the [changelog](CHANGELOG.md).

You keep the copyright of your contribution and give it to the project with the [MIT license](LICENSE).

## Decisions

Christian Heidorn maintains the project and makes the final decision on each change.
