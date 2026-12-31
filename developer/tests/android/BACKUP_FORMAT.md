# Learning-data backup formats 1–6

P4-05 exports **format 6 / database 7** and imports formats 1–6. It adds
`vocabularyStudy` to the thirteen categories below, including an empty array and
matching integer count. Each record preserves `id`, `kind`, `entryId`, `lookupKey`,
`startedAt`, `updatedAt`, `durationMs` and `revision`. UUIDs, source types, normalized
lookup keys, nonnegative cumulative values, chronology and saved-entry references
are checked before preview. Deleting an entry cascades to its detail timing;
independent lookup records have no saved-entry reference.

Export, atomic replacement and pre-commit readback cover all fourteen categories.
No history is given an invented viewing duration. Formats 1–5 produce an empty
timing category and explicitly warn about clearing local timing in both preview
and final confirmation. Fingerprint 6 covers all fourteen categories. Original
fingerprints 1–5 keep their exact serialization and eligibility rules and also
require empty vocabulary timing. See [statistics recovery](STATISTICS_RECOVERY.md).

The following details document the retained format-5 contract.

P4-04 exports **format 5 / database 6** and imports formats 1–5. The exact
thirteen-category payload adds `dictationDrafts` and `dictationAttempts` to
format 4, including empty arrays and matching integer counts. Draft rows contain
`id`, `revision`, `updatedAt`, and `draftJson`; attempt rows contain `id`,
`submittedAt`, `correct`, `total`, `durationMs`, and `attemptJson`. Both snapshot
strings retain their original bytes, fixed question order, frozen vocabulary
meanings/contexts/source IDs, per-word playback provenance, committed answers,
comparison policy, timing, input and feedback phase. Source vocabulary may be
absent. The two tables have no deletion cascade to vocabulary.

Validation checks round identity, disjoint draft/result IDs, unique normalized
question keys and source IDs, policy-1 scores, completed playback before every
answer, unchanged future questions, completion phase, time and redundant columns.
One transaction exports or replaces all thirteen categories and reads them back
before committing. A last-word submission inserts its immutable result and
removes only its draft atomically; repeating it returns the same result.

Formats 1–4 populate both dictation categories with empty arrays. Preview and
final confirmation explicitly warn that this clears local dictation. Original
normalization and size limits are unchanged. Fingerprint version 5 covers all
thirteen categories; versions 1–4 retain their frozen serialization and are
eligible only when both dictation tables are empty, in addition to their prior
requirements. A successful restore invalidates playback and pending writes in
the previous generation. See [dictation recovery](DICTATION_RECOVERY.md).

The following details document the retained format-4 contract.

P4-03 exports **format 4 / database 5** and imports all four formats. It retains
the ten format-3 categories below and adds `vocabulary`, including an empty
array when nothing is saved. `counts.vocabulary` equals that array's length.
Each row preserves `id`, `identity`, `createdAt`, `updatedAt`, `revision` and
`entryJson`. The exact JSON string contains the word, final saved meaning, note,
optional dictionary source snapshot, deduplicated paragraph contexts and the
same identity/timestamp/revision values. UUIDs, normalized duplicate identities,
source metadata, UTF-16 quote ranges and redundant columns are validated before
preview. The packaged dictionary is excluded. Replacement and pre-commit readback
cover all eleven tables; format 4 never queries the dictionary to reconstruct a row.

Formats 1–3 supply empty vocabulary and explicitly warn that restoration clears
current words and contexts. Their existing set/mistake normalization remains
unchanged. Journal fingerprint 4 covers eleven categories; frozen fingerprints
1–3 can classify an operation only with empty vocabulary and their original
eligibility conditions. Original P3, P4-01 and P4-02 applications reject format 4.
See the [vocabulary recovery guide](../../../apps/android/VOCABULARY_RECOVERY.md).

The following details document the retained format-3 contract.

P4-02 exports format 3 and imports formats 1, 2 and 3. P4-01 exports format 2 and imports formats 1 and 2. Original P3 and P4-01 applications reject format 3. The exporter writes `application/zip` documents named `IELTS-EVO-learning-backup-<UTC timestamp>-<UUID>.zip`. The filename is a suggestion; the system picker may change it. Compatibility is determined by the manifest, not the filename or the application's version name.

The archive has exactly two UTF-8 JSON entries at its root:

| Entry | Contract |
| --- | --- |
| `manifest.json` | `format` = `evo-learning-backup`, `formatVersion` = 3, `exportedAt` (UTC ISO instant), `applicationId`, `versionName`, `versionCode`, `databaseVersion` = 4, `counts`, `payloadSha256` |
| `learning-data.json` | Arrays `drafts`, `attempts`, `annotationVersions`, `annotations`, `setDrafts`, `setAttempts`, `mistakeSources`, `mistakes`, `reviewDrafts`, `reviewAttempts`; empty arrays are valid |

`counts` has the ten corresponding names, each equal to its array's length. `payloadSha256` is the lowercase hexadecimal SHA-256 of the exact uncompressed `learning-data.json` UTF-8 bytes. It detects corruption; it is not encryption or origin authentication. Archive format version and Room version are independent.

Rows preserve all persisted columns:

- Drafts: `assetId`, `draftId`, `revision`, `updatedAt`, `draftJson`, `assetJson`.
- Attempts: `id`, `assetId`, `title`, `submittedAt`, `correct`, `total`, `durationMs`, `attemptJson`.
- Annotation versions: `id`, `assetId`, `title`, `createdAt`, `assetJson`.
- Annotations: `id`, `versionId`, `blockIndex`, `start`, `end`, `quote`, `note`, `createdAt`, `updatedAt`, `revision`.
- Set drafts: `setId`, `draftId`, `revision`, `updatedAt`, `draftJson`, `snapshotJson`.
- Set attempts: `id`, `setId`, `title`, `submittedAt`, `correct`, `total`, `durationMs`, `attemptJson`.
- Mistake sources: `id`, `snapshotJson` (including the original attempt JSON once per source).
- Mistakes: `id`, `sourceId`, `entryJson`.
- Review drafts: `mistakeId`, `draftId`, `revision`, `updatedAt`, `draftJson`.
- Review attempts: `id`, `mistakeId`, `sequence`, `submittedAt`, `correct`, `total`, `durationMs`, `attemptJson`.

JSON snapshot columns are strings containing their **original stored JSON**, not rewritten models. Thus old question content, grading snapshots, draft answers/marks/timer/positions and version associations are retained without regrading. Annotation offsets remain UTF-16 offsets. Version rows with no remaining annotations are retained. Rows are sorted by their primary key for reproducibility; consumers must not infer chronology from array order.

The exporter reads all ten tables in one Room transaction, then validates identifiers, duplicates, frozen JSON, redundant columns, content-version identities and annotation anchors. Mistake identities, original wrong-question subsets, source references, one draft per entry, completed draft exclusion and contiguous review sequences are checked. Independent sources are valid after original history deletion. Inconsistent or unreadable records fail the export; records are never silently skipped. Appearance DataStore, database/WAL files, unrelated application files, credentials and the unused bundled catalog are excluded.

`fixtures/backup-v1-learning-data.json` and `fixtures/backup-v1-manifest.json` form a synthetic fixture with a draft, historical attempt, Unicode annotation and two content versions, one without annotations. Python independently creates/checks the payload checksum; JVM tests require byte-for-byte payload preservation. These are not real user records.

The application validates a private staged archive before opening the system picker. Success requires destination write, flush, close and complete readback matching the staged archive's length and SHA-256. It deletes private staged files after completion/cancellation and cleans interrupted files on the next application initialization. It does not delete uncertain external documents or resume writes after process death. A provider that cannot return the saved bytes cannot yield verified success.

Import uses a separate, bounded external parser. The current application ID and format name must match. Accepted pairs are **format 1 / database 2**, **format 2 / database 3**, and **format 3 / database 4**. Format 1 requires exactly the original four categories; its absent set categories become empty collections. Preview and confirmation warn that existing set data will be cleared. Format 2 requires six categories; format 3 requires ten, including empty arrays. The complete original file is validated before legacy normalization. Formats 1/2 deterministically collect mistakes from the original stored scores and create no review progress. Format 3 restores its exact saved mistake subset and independent sources without recollection, so deleted mistakes do not reappear. New exports always use format 3; no lossy older-format export is offered. Source application version is provenance, not a compatibility gate. Required fields, root entries, UTF-8, ZIP lengths/CRC, payload SHA-256, original counts, unique identifiers and frozen-record relationships are checked before preview. Unknown versions, missing fields, extra entries and unreadable providers are rejected without modifying learning data.

Import limits are inclusive: **32 MiB compressed archive**, **64 KiB uncompressed manifest**, **32 MiB uncompressed payload**. Actual bytes read determine the limit; provider metadata and ZIP declared sizes cannot bypass it. Input is streamed to a private staging file, then bounded decompression and checksum verification precede model decoding. The same staged file is retained for preview and rechecked before applying. An export larger than these import limits must be retained but cannot be restored by the current importer.

The preview shows provenance, original file counts, normalized restoration counts and current local counts. Legacy imports explain that existing mistakes and all review progress will be replaced. Restoration requires a second explicit confirmation of **complete replacement**. Empty backups clear all ten tables. Appearance settings remain local. A changed local fingerprint refreshes the preview and requires confirmation again; the archive is never silently applied to a changed database.

Replacement drains existing writes and uses one Room transaction: delete review children before entries/sources and annotations before versions, insert parents before children, preserve every stored column, and read back all ten tables before commit. Queued writes from the old generation are rejected. Success invalidates old practice, review, history-selection and annotation-editor state. Room 3-to-4 adds only the four review tables and their indices, then deterministically backfills existing history in the same migration transaction. The original six tables and raw JSON are unchanged. Parse/write failure rolls back instead of skipping rows. The explicit 1-to-2-to-3-to-4 chain is retained; ordinary startup never backfills again.

A private operation journal contains an operation ID, before/target fingerprints and a fingerprint version. New journals use version 3 over all ten categories. Version 2 uses the frozen six-category canonical serialization; missing version means version 1 over the original four categories. Both old fingerprints are eligible only while new review data equals deterministic backfill, with no subsequent review drafts, results or entry deletions. Version 1 also requires empty set tables. Reading interruptions have no target fingerprint. On restart, the app checks the complete snapshot, reports the observed result and cleans staging without replaying a restore. A transaction failure preserves the old snapshot. Cleanup failure after commit is reported separately from committed success. Rotation retains the workflow; repeated actions are ignored while active. Export and restore are mutually exclusive. Distinct ViewModel owners retain exclusivity until cancellation cleanup completes; another instance cannot release or clean an active operation.
