# P4-06 learning-data compatibility candidate

This kit contains the exact tested **0.3.0-beta.6 / versionCode 13** application
and instrumentation APKs. Package: `org.ielts.evo.android.debug`; Room: **7**;
backup format: **6**. Authorized certificate SHA-256:
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.

## Installation and recovery

1. Keep an external copy of a successful export before upgrading. Preserve the
   original file; inspect its preview before confirming a replacement.
2. Install `app-debug.apk` over the existing authorized installation. Do not
   uninstall to solve a version/signature error: uninstalling removes local data.
   Check `build-info.json`, package identity and certificate first.
3. Open history, drafts, annotations, set practice, review, vocabulary, dictation
   and statistics. Statistics are calculated from saved records; upgrades do not
   rescore immutable attempts or invent historical vocabulary timing.
4. To restore, choose the archive in Settings. Verify all fourteen source/target
   and local counts. Cancel leaves current data untouched. Confirmation replaces
   all learning records, including empty categories; it does not merge datasets.
   Appearance stays local. Dictionary cache is rebuilt when needed.
5. Supported format/database pairs are 1/2, 2/3, 3/4, 4/5, 5/6 and 6/7. The app
   version string is provenance, not the compatibility test. Original beta.5 can
   restore format 6; earlier receivers must reject it without changing their data.
6. After interruption, restart and read the recovery message. An interrupted read
   or uncommitted transaction preserves the complete old state; a completed
   transaction preserves the complete restored state. Re-select the archive when
   instructed. Do not manually remove the private database, WAL or recovery journal.

## Reproduce and independently check evidence

Dispatch the Android workflow on the candidate source with
`verify_learning_data=true`. It retains the existing regression executions and
adds 12 scenarios × seed/exercise/restart × 2 APIs = **72 passing executions**,
plus 3 interruption seeds/restarts × 2 APIs = **12 passing executions**.
The **6 deliberately terminated executions** are recorded separately and never
count as passing JUnit tests. Scenarios cover full replacement, cancellation,
stale preview, provider failure, rollback at the final table, old-generation
writes, empty replacement, future format, invalid format/database pair, damaged
archive, invalid references and staged-file modification. Existing device tests
retain provider write-failure and system document-picker checks.

`verification.json` contains 26 original upgrades, 18 original imports, 14
format-6 rejections and 2 same-format restores. `compatibility-matrix.json` lists
all original baseline keys and every persisted field. `evidence-origins.json`
identifies the source, run, original binaries and raw artifact IDs/digests.
Artifacts retain raw logs, SQLite/WAL/preferences, archives and screenshots for
at least **90 days**. The kit's APKs are copied, never rebuilt during packaging.

Download the indexed artifacts and verify their GitHub digests, then extract them
under the same root names used by `raw-evidence-index.json`: `build-artifacts`,
`device-artifacts`, `dictation-artifacts`, `statistics-artifacts`,
`learning-data-artifacts`, `upgrade-artifacts`, and `compatibility-artifacts`.
Run `verify_learning_data_kit.py --kit <downloaded-kit> --raw-root <download-root>
--expected-source <source_commit> --output <recomputed-report.json>` from the exact
source checkout. It checks `SHA256SUMS`, every indexed raw file, reruns the full
independent gate and compares its JSON with `verification.json`.
No device is required for this independent replay;
Android build-tools 37.0.0 verifies both APK signatures and manifests.

This is review evidence for P4-06. Physical workflow acceptance belongs to P4-07.
Merging and independently accepting #51 require separate authorization and
post-merge mainline validation. Neither the phase nor its milestone is closed by
producing this kit.
