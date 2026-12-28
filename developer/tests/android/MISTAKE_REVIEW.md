# P4-02 persistent mistake review

The review candidate is **0.3.0-beta.2 / version code 9**, Room **4**, backup
format **3**. It retains the Debug package and authorized internal preview
signature. Delivery ends at review; merging and independent integration
acceptance are separate operations. Physical integration remains P4-07 scope.

## Product behavior

The **错题** tab opens **待复习** by default. **已答对** and **全部** are alternate
filters. Entries are ordered by the original submission instant, newest first,
then by stable identity. Each row identifies the source, question numbers,
original incorrect/unanswered counts, review count and most recent result.

Every original attempt has its own progress, even when another attempt contains
the same question. An ordinary question is one review unit. A shared-selection
group is one unit: it retains the original incorrect/unanswered subset and
retries the complete group. The latest committed review moves a unit to
**已答对** only when every question is correct. A later wrong or unanswered
result returns it to **待复习**. A draft does not replace the latest result.

Details use the retained original content, answers and grading snapshot.
Reference answers and explanations are visible in details and submitted review
results. A retry hides both until submission. A new retry starts blank; an
unfinished retry resumes its answers, marks, pane positions, pause state and
saved active duration. Only foreground time on the retry page counts; manual
pause, background time, navigation away and submission work do not count.

Deleting original reading history leaves mistakes and their progress available.
Details explicitly identify a removed original history. Confirmed deletion in
the mistake book removes that unit, its draft and all review results, then
removes a source snapshot only when no remaining entry references it. Other
history, drafts and annotations remain independent. No daily startup collection
runs, so a manually deleted mistake does not reappear.

## Stored identities and transactions

`MistakeSourceSnapshot` holds the original attempt JSON once per source. Its
identity is an encoded tuple of source kind (`passage` or `set`) and original
attempt ID. `MistakeEntry` adds passage ID, unit kind (`question` or `group`)
and unit ID. Tuple encoding prevents delimiter, passage and source-type
collisions. Neither table references the original history through a foreign key.

Original passage/set submission saves history, collects mistakes from its stored
`isCorrect == false` comparisons, and removes the original draft in the same
transaction. Collection never regrades or changes original results. Shared
selection uses the existing group scoring rules when a review is submitted.
Review submission creates neither reading history nor another mistake source.

`MistakeReviewDraft` is unique per entry and has a unique draft ID. Its revisions
reject delayed replacement. `MistakeReviewAttempt` is keyed by that draft ID;
repeated submission returns the committed result, and a delayed save cannot
recreate the ended draft. Within each entry, a unique incrementing sequence
determines the latest result independently of wall-clock timestamps. Inserts,
draft removal, deletion and unused-source cleanup are transactional.

All learning repositories share `LearningDataCoordinator`. Restore increments
its generation and invalidates retained review UI and queued writes. A failed
save retains input and blocks navigation until a successful retry. Failed
submit/delete transactions retain the previously committed data.

## Migration and backup boundaries

Room 3-to-4 creates four tables and backfills from all existing single/set
history inside Room's migration transaction. Empty and populated 1-to-2-to-3-to-4,
2-to-3-to-4 and 3-to-4 paths are tested. Existing six-table columns and original
JSON strings are not rewritten. Parse or insertion failure aborts migration;
there is no skipped-record or destructive fallback.

Formats 1/database 2 and 2/database 3 are validated before deterministic
backfill. Preview distinguishes original file counts from restoration counts
and explains replacement of existing reviews. Format 3 restores exactly the
saved ten categories, including independent sources and deleted entry subsets;
it does not recollect from history. See [BACKUP_FORMAT.md](BACKUP_FORMAT.md) and
the [candidate recovery guide](../../../apps/android/MISTAKE_RECOVERY.md).

New restore journals use fingerprint version 3. Version 1/2 comparison is
eligible only when the new tables equal deterministic backfill with no reviews,
drafts or deletions; version 1 additionally requires empty set tables. Changed
review state cannot be reported as matching an old successful restore.

## Candidate evidence gate

Dispatch Android with `verify_mistakes=true`. The gate requires content conversion,
Android Python and project lifecycle checks, at least 55 passing JVM tests,
Lint, both APKs, and **309 instrumentation executions over the retained 13
emulator configurations**. These include review rotation, keyboard, dark theme,
200% font, labelled actions, separate process resumes, and six observed restore
interruptions across API 26 and 37. Interrupted stages are never counted as
passing JUnit tests; independent restarts verify the committed or rolled-back
ten-table state.

Nine unchanged original APK pairs exercise **18 upgrade paths**. The P4-01
baseline is source `74b9fce6006316ea669faeebd82c919d128d07c4`, accepted run
`52093198402`, artifact `17969632795`; its artifact/APK hashes are pinned in
`upgrade-baselines.json`. Originals are downloaded and verified, never rebuilt.
Actual original format-1 and format-2 exports exercise ten forward imports.
Fresh original P3 beta.4, beta.5, stable and P4-01 receivers exercise eight
format-3 rejection paths, retaining every original column and local preference.

`verify_mistakes.py --expected-source SHA` independently verifies exact source,
APK hashes and signatures, raw instrumentation logs, original artifact bytes,
all-column database snapshots, deterministic backfill, full format-3 roundtrips,
rejection results and screenshots. `android-mistake-review-evidence` contains
the machine-readable verification report. Build, device, upgrade and compatibility
artifacts retain their original logs and snapshots for at least **90 days**.
The report is candidate evidence; it does not claim merge or issue acceptance.
