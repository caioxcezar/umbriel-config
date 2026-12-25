# Working on umbriel-config

Read the linked sections in the [spec index](docs/README.md) before changing behavior.
Specs take precedence over intuition.

## Stack and layout
Rust 2024 (1.95 or newer) with `eframe`/egui 0.38.1 on glow, and `toml` 1.x. `Cargo.lock` pins exact
versions. Target compositor: Umbriel 1.1.0. The reasons are in [the decision record](docs/decisions.md).

- `crates/core`: schema, include merging, file layout, backup, saving and calls to `umbriel`. No GUI code.
- `crates/app`: the egui app. No direct file access to the configuration; go through `Store`.
- `packaging`: desktop entry, icon and Arch package (REL-001).

## Commands
- Build: `cargo build --workspace`
- Test: `cargo test --workspace`; add `-- --ignored` for tests that need the `umbriel` binary
- Format and lint: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
- AppImage of the current commit: `bash scripts/release/appimage.sh`; releases follow the `release` skill
- Run on a copy: see [README.md](README.md#run-from-source)

The full merge gate is `bash scripts/ci/check.sh all`.

## Rules
- Never write to the configuration folder without a backup made by `Store::take_over` or an
  unchanged managed state.
- Tests and manual runs use a temporary folder or a copy, never `~/.config/umbriel`, and never change
  the running compositor. Live preview is tested in a session of its own, from
  `crates/app/src/app/live.rs`.
- Every write is validated by `umbriel config validate` in a staging folder first, except when undoing
  a save (CFG-001).
- Take option names, types, ranges and defaults from the schema. Do not hard-code them.
- Every control has an accessible name.
- Show people plain names, never only a config path. New settings need a name and a one-sentence
  description without jargon.
- Never write user-visible text in code. Put it in `crates/app/locales/en-US/*.ftl` and read it through
  `Text`. Do not build sentences from pieces: use one message with variables, and plural forms for
  counts.
- `crates/core` returns typed errors and no sentences. The app words them in `Text::error`.
- Pick a control by the kind of value (UI-001), in `control::kind`. A text field is the last resort.
- A new section needs an icon in `sidebar.rs`, a name and a description of at most six or seven words.
- Do not size controls to fit the English text. Let them grow or wrap.
- The docs site describes newer versions than 1.1.0. Check features against the installed binary.

## Contributions
Follow the [issue workflow](docs/agent-workflow.md). Claim one eligible issue, post the plan and branch
from the current base branch as `issue/<number>-<key>-<short-slug>`. Prefix commits with the backlog
key. Open a ready-for-review PR titled `[<KEY>] <issue title>` that links the issue and tests.
