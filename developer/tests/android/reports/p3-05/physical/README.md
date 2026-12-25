# HONOR stable recovery exercise

[Sanitized verification](verification.json) records a fresh exercise of the
[recovery guide](../../../../../../apps/android/RECOVERY.md) on HONOR ELN-W09,
Android 13 / API 33. The already installed application was the accepted original
**0.2.0 / code 7**, APK SHA-256
`26ab6a00fa412a757309daa152bf59125a77330c7769b4d9ca86810420d7ad29`.
No APK update, test APK, database clearing, downgrade or fault injection was used.

## Observations

| Step | Observed result |
| --- | --- |
| G1: preserve the saved state | The library was visible with saved drafts. A stopped copy retained the database, WAL/SHM where present and display preferences before export. |
| G2–G4: export through Downloads | The actual stable application saved and read back a new ZIP. An independent parser compared every exported column with the stopped source database. |
| G5–G6: preview and cancel | Source 0.2.0 / 7, format 1 / database 2 and all four backup/local counts matched. Returning from confirmation and canceling left every table and display preference unchanged. |
| G6–G7: same-source replacement | The separately confirmed restore reported success. Every persisted column in all four tables and the local appearance bytes matched the baseline. |
| G8: independent restart | A new process retained the same exact state; the original export still matched its database. |
| Post-comparison UI checks | Draft, history and annotations reopened in portrait and landscape. All six screenshots were inspected locally; controls and retained content were visible. |

The preserved dataset contains **4 drafts, 5 attempts, 2 annotations and 1
annotation-version row**. The independent checks compare columns and values,
not counts alone. They include original JSON, identifiers, revisions, timestamps,
score snapshots and annotation/content relationships.

Exact comparisons occur before reopening practice screens. Reading can advance
draft timers, revisions and scroll positions. After the six UI checks, draft IDs,
content, answers and marks remained preserved; history, annotation and version
tables remained exact. Display preference bytes were unchanged, and temporary
rotation settings were restored and read back.

## Repeat the preserving procedure

Use an explicitly authorized physical device. Verify the installed APK bytes and
preview certificate against the accepted kit before proceeding. Save current
input; do not terminate an unsaved practice or annotation editor.

1. From the saved library, stop the application and retain its raw database,
   associated WAL/SHM files where present and display preference file locally.
   The existing `upgrade_support.Adb.snapshot` and `database_snapshot` helpers
   copy and inspect this stopped state without changing the retained files.
2. Follow G2–G4 in the production application and retain the newly exported ZIP.
   Use `backup_compatibility.verify_export` against the stopped database to check
   provenance, counts, checksum and every stored column. Take another stopped
   snapshot and require `compare_snapshots` to pass.
3. Follow G5–G6 through **返回核对** and **取消恢复**. Compare another stopped
   snapshot with the original. Do not proceed to replacement without this pass.
4. Select that same verified ZIP again, recheck its source and four counts, then
   confirm replacement once. Compare the stopped restored state and an independent
   restart with the original. Require another export/database comparison.
5. Only after these exact comparisons, reopen a preserved draft, history detail
   and its annotations in each orientation. Inspect the screens and verify the
   stable draft identity/answers/marks and unchanged immutable records afterwards.
   Restore and read back any temporary orientation settings.

These are maintainer verification steps, not a raw-database import feature.
Private database copies, exported ZIPs, device identity, UI hierarchies, command
logs and screenshots stay in local evidence storage. The public JSON contains
only build identity, aggregate counts/digests and verified results. Simulator
fault injection and empty-backup clearing are never run on this tablet.
