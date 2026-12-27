# Learning-data backup formats 1 and 2

P4-01 exports format 2 and imports formats 1 and 2. P3 applications export format 1 and reject format 2. The exporter writes `application/zip` documents named `IELTS-EVO-learning-backup-<UTC timestamp>-<UUID>.zip`. The filename is a suggestion; the system picker may change it. Compatibility is determined by the manifest, not the filename or the application's version name.

The archive has exactly two UTF-8 JSON entries at its root:

| Entry | Contract |
| --- | --- |
| `manifest.json` | `format` = `evo-learning-backup`, `formatVersion` = 2, `exportedAt` (UTC ISO instant), `applicationId`, `versionName`, `versionCode`, `databaseVersion` = 3, `counts`, `payloadSha256` |
| `learning-data.json` | Arrays `drafts`, `attempts`, `annotationVersions`, `annotations`, `setDrafts`, `setAttempts`; empty arrays are valid |

`counts` has the six corresponding names, each equal to its array's length. `payloadSha256` is the lowercase hexadecimal SHA-256 of the exact uncompressed `learning-data.json` UTF-8 bytes. It detects corruption; it is not encryption or origin authentication. Archive format version and Room version are independent.

Rows preserve all persisted columns:

- Drafts: `assetId`, `draftId`, `revision`, `updatedAt`, `draftJson`, `assetJson`.
- Attempts: `id`, `assetId`, `title`, `submittedAt`, `correct`, `total`, `durationMs`, `attemptJson`.
- Annotation versions: `id`, `assetId`, `title`, `createdAt`, `assetJson`.
- Annotations: `id`, `versionId`, `blockIndex`, `start`, `end`, `quote`, `note`, `createdAt`, `updatedAt`, `revision`.
- Set drafts: `setId`, `draftId`, `revision`, `updatedAt`, `draftJson`, `snapshotJson`.
- Set attempts: `id`, `setId`, `title`, `submittedAt`, `correct`, `total`, `durationMs`, `attemptJson`.

JSON snapshot columns are strings containing their **original stored JSON**, not rewritten models. Thus old question content, grading snapshots, draft answers/marks/timer/positions and version associations are retained without regrading. Annotation offsets remain UTF-16 offsets. Version rows with no remaining annotations are retained. Rows are sorted by their primary key for reproducibility; consumers must not infer chronology from array order.

The exporter reads all six tables in one Room transaction, then validates identifiers, duplicates, frozen JSON, redundant columns, content-version identities and annotation anchors. Inconsistent or unreadable records fail the export; records are never silently skipped. Appearance DataStore, database/WAL files, unrelated application files, credentials and the unused bundled catalog are excluded.

`fixtures/backup-v1-learning-data.json` and `fixtures/backup-v1-manifest.json` form a synthetic fixture with a draft, historical attempt, Unicode annotation and two content versions, one without annotations. Python independently creates/checks the payload checksum; JVM tests require byte-for-byte payload preservation. These are not real user records.

The application validates a private staged archive before opening the system picker. Success requires destination write, flush, close and complete readback matching the staged archive's length and SHA-256. It deletes private staged files after completion/cancellation and cleans interrupted files on the next application initialization. It does not delete uncertain external documents or resume writes after process death. A provider that cannot return the saved bytes cannot yield verified success.

Import uses a separate, bounded external parser. The current application ID and format name must match. Accepted version pairs are **format 1 / database 2** and **format 2 / database 3**. Format 1 requires exactly the original four categories; its absent set categories become empty collections. Preview and confirmation explicitly warn that existing set drafts and history will be cleared. Format 2 requires all six categories even when empty. New exports always use format 2; no lossy format-1 export is offered. Source application version is displayed, not used as a compatibility gate. Required fields, exact root entries, UTF-8, ZIP lengths/CRC, payload SHA-256, counts, unique identifiers and all frozen-record/content relationships are checked before preview. Unknown versions, missing fields, extra entries and unreadable providers are rejected without modifying learning data.

Import limits are inclusive: **32 MiB compressed archive**, **64 KiB uncompressed manifest**, **32 MiB uncompressed payload**. Actual bytes read determine the limit; provider metadata and ZIP declared sizes cannot bypass it. Input is streamed to a private staging file, then bounded decompression and checksum verification precede model decoding. The same staged file is retained for preview and rechecked before applying. An export larger than these import limits must be retained but cannot be restored by the current importer.

The preview shows provenance and all six backup/local counts. Restoration requires a second explicit confirmation of **complete replacement**. Empty backups explicitly clear all six tables. Appearance settings remain local. A changed local fingerprint refreshes the preview and requires confirmation again; the archive is never silently applied to a changed database.

Replacement drains existing writes and uses one Room transaction: delete annotations before versions, insert versions before annotations, preserve every stored column, and read back all six tables before commit. Queued writes from the old generation are rejected. Success invalidates old practice, history-selection and annotation-editor state. Room schema 3 adds only the two set tables and their indices; the original four tables and raw JSON are unchanged. The explicit 1-to-2-to-3 migration chain is retained; committed flows supply lists and counts.

A private operation journal contains an operation ID, before/target fingerprints and a fingerprint version. New journals use version 2, covering all six categories. A missing version means legacy version 1: the original four-category canonical serialization is used only when both set tables are empty. Thus upgrading with a pending legacy journal cannot mistake an algorithm change for changed learning data. Reading interruptions have no target fingerprint. On restart, the app checks the current complete snapshot, reports the observed result, and cleans staging without replaying a restore. A transaction failure preserves the old snapshot. Cleanup failure after commit is reported separately and does not turn committed success into a failed restore. Rotation retains the workflow; repeated actions are ignored while an operation is active. Export and restore are mutually exclusive. Each ViewModel holds a distinct operation owner; Activity disposal retains that ownership until cancellation cleanup completes, and a different instance cannot release it or clean an active archive/journal.
