# Preparing a later upstream contribution

Phase 1 is developed in `k-undurkhaan-2/EVO-in-Android` on `codex/android-phase-1`. Its content and scoring baseline is `sallowayma-git/IELTS-practice` commit `ca4f15bd497aa5deb17316b5e580ffe456582a87`. The requested future product-contribution target is `EVO-in-Andriod`; creating that branch, opening a contribution PR and merging it are separate follow-up work. This is distinct from the existing Source-to-Base publication to `EVO-in-Android`, documented in the [root README](../../../README.md#original-commit-publishing). That workflow automatically forwards original signed commits after they reach this repository's `main`.

## Moving the implementation

1. Carry `apps/android/` and `developer/tests/android/` together, keeping their repository-relative paths. The app's test source sets refer to the latter directory. The Android Gradle wrapper and version catalog remain independent of the desktop build.
2. Carry the Android CI workflow and reconcile the relevant `.gitignore` and `.gitattributes` entries with the upstream files. Preserve upstream root documentation and licensing; merge the Android documentation links and third-party provenance instead of replacing upstream files wholesale.
3. Keep the six exact payload snapshots, the pinned Rust scorer and the generated reading pack together. A future content refresh must deliberately update source hashes, conversion fixtures and scoring expectations. Existing Room drafts and attempts retain their own content snapshots.
4. Read the target repository's current contributor instructions and run its required desktop regression checks as well as the Android content, unit, Lint, build and device checks. See [Android verification](README.md) for the latter commands.
5. Configure internal preview signing separately in the receiving repository only with the owner's authorization. The private key is not part of the source tree. Reusing the accepted certificate is required for updates to retain this preview installation's data. Release signing remains separate.
6. Use the local `gh` CLI, HTTPS remotes, signed English commits and English PR descriptions. Merging a PR requires explicit authorization.

## Compatibility boundaries

The Android package is `org.ielts.evo.android` with `.debug` appended for this preview. Room schema version 2 is Android-specific, with an explicit migration from schema 1; desktop SQLite files are not interchangeable. Future interchange should use `ReadingRepository`, `AnnotationRepository` and the retained exam/group/question IDs, display-number mappings and content provenance. The UI covers single-passage offline reading and native annotations associated with retained content versions; desktop AI, writing, listening, vocabulary, import/export and full-exam flows have not been ported.
