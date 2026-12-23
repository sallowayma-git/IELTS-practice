# Learning-data backup format, version 1

P3-01 exports `application/zip` documents named `IELTS-EVO-learning-backup-<UTC timestamp>-<UUID>.zip`. The filename is a suggestion; the system picker may change it. Compatibility is determined by the manifest, not the filename or the application's version name.

The archive has exactly two UTF-8 JSON entries at its root:

| Entry | Contract |
| --- | --- |
| `manifest.json` | `format` = `evo-learning-backup`, `formatVersion` = 1, `exportedAt` (UTC ISO instant), `applicationId`, `versionName`, `versionCode`, `databaseVersion` = 2, `counts`, `payloadSha256` |
| `learning-data.json` | Arrays `drafts`, `attempts`, `annotationVersions`, `annotations`; empty arrays are valid |

`counts` has the four corresponding names, each equal to its array's length. `payloadSha256` is the lowercase hexadecimal SHA-256 of the exact uncompressed `learning-data.json` UTF-8 bytes. It detects corruption; it is not encryption or origin authentication. Archive format version and Room version are independent.

Rows preserve all persisted columns:

- Drafts: `assetId`, `draftId`, `revision`, `updatedAt`, `draftJson`, `assetJson`.
- Attempts: `id`, `assetId`, `title`, `submittedAt`, `correct`, `total`, `durationMs`, `attemptJson`.
- Annotation versions: `id`, `assetId`, `title`, `createdAt`, `assetJson`.
- Annotations: `id`, `versionId`, `blockIndex`, `start`, `end`, `quote`, `note`, `createdAt`, `updatedAt`, `revision`.

JSON snapshot columns are strings containing their **original stored JSON**, not rewritten models. Thus old question content, grading snapshots, draft answers/marks/timer/positions and version associations are retained without regrading. Annotation offsets remain UTF-16 offsets. Version rows with no remaining annotations are retained. Rows are sorted by their primary key for reproducibility; consumers must not infer chronology from array order.

The exporter reads all four tables in one Room transaction, then validates identifiers, duplicates, frozen JSON, redundant columns, content-version identities and annotation anchors. Inconsistent or unreadable records fail the export; records are never silently skipped. Appearance DataStore, database/WAL files, unrelated application files, credentials and the unused bundled catalog are excluded.

`fixtures/backup-v1-learning-data.json` and `fixtures/backup-v1-manifest.json` form a synthetic fixture with a draft, historical attempt, Unicode annotation and two content versions, one without annotations. Python independently creates/checks the payload checksum; JVM tests require byte-for-byte payload preservation. These are not real user records.

The application validates a private staged archive before opening the system picker. Success requires destination write, flush, close and complete readback matching the staged archive's length and SHA-256. It deletes private staged files after completion/cancellation and cleans interrupted files on the next application initialization. It does not delete uncertain external documents or resume writes after process death. A provider that cannot return the saved bytes cannot yield verified success.

This document defines an export contract. External archive parsing, compatibility preview and database restoration belong to P3-02; the internal generated-archive verifier is not a general import API.
