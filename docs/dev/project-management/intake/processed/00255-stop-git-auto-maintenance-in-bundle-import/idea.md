# Stop the automatic git maintenance that a bundle import starts

Status: processed, specced as PRD 00255. Recorded 2026-12-24.

## Idea (from the follow-up pass)

Source: nightly 51565850129 (2026-12-24, commit 5b83de5), job `linux-e2e`, and the plan step "Write PRD: bundle import must not start the detached maintenance of git" in `docs/dev/project-management/plans/next-master.md`.

The e2e test `bundle_import_success_preserves_sibling_and_legacy_refs` failed once. Its `git clone` of the importing repository stopped with "failed to copy file to 'repo/.git/objects/83/c145...': No such file or directory". The cause is in the product: the `git fetch` that `ddb bundle import` runs (`unbundle_git_objects`, `ddb-core/src/bundle/mod.rs`) lets git start its automatic maintenance as a detached process. Since git 2.54 that maintenance often runs `git repack -d`, which rewrites the packs and deletes loose objects after `ddb bundle import` has returned, and during the merge step of the same import.

The tests no longer copy files during a clone (commit 5b142c7, `--no-local`). The product must not start that process: the fetch of a bundle import runs with the automatic maintenance of git turned off.
