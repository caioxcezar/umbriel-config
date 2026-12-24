# Specification index

These specs are the source of truth. The app edits the configuration of the Umbriel
compositor. It backs up the user's files, then generates and owns a fixed set of files, so it always
knows the folder's state and structure.

| ID | Spec |
| --- | --- |
| CFG-001 | [Configuration ownership: backup, generated files, saving](specs/CFG-001-ownership.md) |
| I18N-001 | [Translation](specs/I18N-001-translation.md) |
| UI-001 | [Generic settings editor](specs/UI-001-settings-editor.md) |
| UI-002 | [Monitors](specs/UI-002-monitors.md) |
| UI-003 | [Keyboard shortcuts](specs/UI-003-keyboard-shortcuts.md) |
| UI-004 | [Action picker](specs/UI-004-action-picker.md) |
| UI-005 | [Window rules](specs/UI-005-window-rules.md) |
| UI-006 | [Panel rules](specs/UI-006-panel-rules.md) |
| UI-007 | [Settings per input device](specs/UI-007-input-devices.md) |
| UI-008 | [Named workspaces](specs/UI-008-named-workspaces.md) |
| UI-009 | [Scratchpads](specs/UI-009-scratchpads.md) |
| UI-010 | [App shortcuts](specs/UI-010-app-shortcuts.md) |
| UI-011 | [Environment variables](specs/UI-011-environment-variables.md) |
| UI-012 | [Rules for sandboxed apps](specs/UI-012-sandboxed-apps.md) |
| UI-013 | [Effects and effect groups](specs/UI-013-effects.md) |
| UI-014 | [Custom curves and springs](specs/UI-014-curves.md) |
| UI-015 | [Backups and restoring](specs/UI-015-backups.md) |
| UI-016 | [App settings](specs/UI-016-app-settings.md) |
| UI-017 | [About](specs/UI-017-about.md) |

Reserved for specs that are not written yet. The issue that builds one writes it first, from
[the template](specs/TEMPLATE.md):

| ID | Spec |
| --- | --- |
| REL-001 | Packaging |

- [Open questions](open-questions.md): every `UNSPECIFIED` item
- [Decisions](decisions.md): choices already made, with reasons
- [Agent workflow](agent-workflow.md): how an issue becomes a PR, and [the loop](agent-loop.md) that runs it

## Conventions
- IDs are stable. Never renumber or reuse one.
- Where the sources are silent, write a concrete best guess tagged `UNSPECIFIED (OQ-nnn)` and list it
  in the open questions, so work is never blocked and guesses stay visible.
- When sources disagree, direct observation of real behavior wins over documentation.
