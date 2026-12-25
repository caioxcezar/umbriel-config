---
name: release
description: Prepare and publish a version of umbriel-config with an AppImage. Use when asked to make a release, a new version, a tag or an AppImage.
---

Follow `docs/specs/REL-001-packaging.md` and `AGENTS.md`. `scripts/release/appimage.sh` builds and checks the file; do not assemble an AppImage by hand.

If only an AppImage was asked for, do step 4 on the current commit, report the file and stop.

**Ask the owner before each of these, naming the version:** pushing the version branch, pushing the tag, publishing the release. Approval of one does not cover the next. Never merge the PR, move or reuse a pushed tag, or replace the file of a published release: make a new version instead.

1. **Check the start.** Run `git fetch --tags origin`. Work from `origin/main`, in a worktree of its own if the current checkout has changes or `scripts/orchestrator/run-loop.sh` is running. List open PRs and issues that the owner may want in this version.
2. **Choose the version.** Read the commits since the last tag. Before 1.0.0, raise the minor number for new features or changed behavior and the patch number for fixes only. Propose one version with the reason, and let the owner decide. If there is no tag yet, the version already in `Cargo.toml` can be the first.
3. **Raise it.** Skip this if `Cargo.toml` already has the version. On the branch `release/<version>`, change `version` under `[workspace.package]`, run `cargo update --workspace` and confirm that `Cargo.lock` changed only for the two crates of this repository. Commit as `Release <version>` and open a PR. Wait for the owner to merge it, then fetch and continue from the merged commit.
   For the first release, also add the AppImage to "Install" in `README.md`: download, `chmod +x`, run, and that Umbriel must be installed.
4. **Check and build**, on the exact commit to be tagged, with no uncommitted changes:
   - `bash scripts/ci/check.sh all`
   - `bash scripts/release/appimage.sh`, which needs Docker running. `--host` builds without it, but the file then needs a C library as new as this computer's. Use it for trials only, never for a published version.
   Stop at the first failure and report it.
5. **Write the notes** in English, in a temporary file: what is new, what is fixed, the Umbriel versions tested (`TESTED_VERSIONS` in `crates/core/src/schema.rs`), and how to run the file. Describe what people will notice, not commits. Take every item from a merged PR.
6. **Tag and draft.** With approval, run `git tag -a v<version> -m "umbriel-config <version>" <commit>` and `git push origin v<version>`. Then run `gh release create v<version> --draft --verify-tag --title "umbriel-config <version>" --notes-file <notes> <AppImage> <AppImage>.sha256`.
7. **Publish.** Download the files of the draft into an empty folder and run `sha256sum -c`. Show the owner the notes and the link. With approval, run `gh release edit v<version> --draft=false`.

Report the version, commit, links, checks that passed, and anything skipped. The Arch package follows the main branch and needs no change.
