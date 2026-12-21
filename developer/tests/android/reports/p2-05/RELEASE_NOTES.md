# IELTS EVO 0.2.0-beta.1 — internal reading beta

Version code: **2**. Package: `org.ielts.evo.android.debug`.
The exact tested source, APK hashes, certificate and CI run are in the accompanying
`build-info.json`. `validation.json` records the executed acceptance matrix.

## Included

- Twelve curated passages and 160 scored positions, with native question controls,
  saved drafts, a foreground practice timer and immutable local history.
- Native passage highlights and optional notes, shared by matching content
  versions across practice and history; older versions keep independent snapshots.
- Keyboard and question-navigation corrections, responsive phone/tablet panes,
  rotation persistence, dark appearance and 200% font coverage from P2-04.
- A distinct beta version and verified updates from the original P1 and P2-04
  previews, using their actual distributed APKs rather than rebuilt substitutes.

## Updating

Use the existing authorized preview certificate, SHA-256
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
Save all input before updating. Follow UPGRADE.md and use a preserving installation.
Do not uninstall the preview or clear its data. PR APKs use an ephemeral certificate
and cannot replace the authorized preview. An installation failure is not a reason
to uninstall. This beta keeps Room schema 2 and the existing explicit 1-to-2 migration.

## Boundaries and evidence

This is an internal Debug-signed preview, not a store release. Release-signing
authority is unchanged. All reading content is bundled; no Internet permission is
added. Uninstalling removes local records. Unsaved note-editor input is not promised
across process termination. Export/restore, synchronization and other learning
modules remain later-phase work.

The kit is produced only after the existing 82 device executions and four real APK
upgrade paths pass. Physical-tablet upgrade results and final main integration are
separate evidence; consult the P2-05 report and issue #10 for their current status.
Actions downloads expire after 90 days; retain the complete kit locally.
