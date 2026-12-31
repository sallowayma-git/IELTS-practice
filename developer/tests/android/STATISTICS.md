# P4-05 learning statistics contract

The operator approved this contract on 2026-12-31 before implementation.
The candidate is **0.3.0-beta.5 / version code 12**, Room **7**, backup
format **6**. Preserve `org.ielts.evo.android.debug` and the authorized
internal preview certificate. Deliver incremental signed English commits and
complete evidence in a natively linked PR, stopping at In Review. Merge requires
separate authorization. Integrated acceptance follows fresh main and
Source-to-Base verification; physical integration remains P4-07.

## Metrics and attribution

Statistics are calculated from the currently retained committed records, never
from a persisted aggregate or by regrading frozen content.

| Module | Volume | Effective duration | Accuracy |
| --- | --- | --- | --- |
| Reading | Completed passage and set counts, shown separately | Sum of saved attempt durations; one set contributes once | Sum of saved correct scores divided by sum of saved totals |
| Mistake review | Independent completed review count | Sum of saved review durations | Sum of saved correct scores divided by sum of saved totals |
| Vocabulary | Retained saved-entry count and recorded viewing count | Sum of recorded lookup/result and saved-detail viewing time | Not applicable |
| Dictation | Completed round and word counts | Sum of saved completed-round durations | Sum of correct words divided by sum of total words |

Separate original attempts and intentional new retries count independently.
Repeated submission, repeated persistence, resumed practice and playback do not
create another completed activity. Reading sets are not expanded into three
additional attempts. Mistake source snapshots do not contribute reading volume.
Vocabulary meanings retain the existing entry identity; editing or duplicate
collection does not create a new collection. No blended cross-module accuracy
or volume is presented. The overview sums recorded effective duration only.

All-time, last seven days and last thirty days are supported. Recent ranges
include today, from local midnight N-1 days ago to tomorrow's local midnight,
using the current device time zone. Practice belongs to its submission date,
collections to creation date, and vocabulary viewing to its last committed
recording date. A multi-day record contributes its entire duration on that date;
the application does not reconstruct actual per-day study intervals. Refresh on
foregrounding, date/time-zone changes and midnight. Display the range and policy.

Unfinished reading, review and dictation counts and saved durations appear
separately, outside the date filter and all completed metrics. Partially answered
dictation rounds remain unfinished. A zero denominator means no graded results,
not zero-percent achievement. Vocabulary timing before this version was not
recorded and is never estimated. Empty data and read failures have distinct UI.

Deletion removes the deleted record's contribution. Deleting original reading
history preserves independently retained reviews. Deleting a mistake removes
its review contributions. Vocabulary deletion preserves independent dictation
snapshots. Restored statistics are calculated from the replacement records.

## Presentation and timing

The existing Records destination contains Statistics and Practice history tabs,
defaulting to Statistics / All time. Preserve history management, selected tabs,
filters and scroll positions during navigation and rotation. Present a duration
overview, four module cards, unfinished activity and expandable definitions.
Use a single column on phones, optional two columns in wide layouts, wrapping
controls, labelled semantics, large-text support and explicit error/retry states.

Vocabulary viewing records have stable UUIDs, source kind, optional saved-entry
identity or lookup key, start/last-recorded timestamps, cumulative milliseconds
and a revision. Rotation and temporary backgrounding retain the current record;
switching words or reopening creates a new viewing. Revision-checked cumulative
writes are idempotent and cannot resurrect deleted records.

Count only foreground interactive time with a matched dictionary definition or
saved-entry detail visible. Exclude background, obscuring dialogs, lookup waits,
editing, backup and restore. Reuse the monotonic practice clock, checkpoint every
five seconds and flush when leaving, switching or normally backgrounding. Failed
writes retain pending time for retry. Process death preserves committed time only;
never infer the missing tail from wall-clock elapsed time. Foreground reading is
not an inactivity detector; no arbitrary idle timeout is introduced.

Vocabulary overlays pause underlying reading/review clocks without changing
their manual-pause settings. Every start, resume and failure-recovery path uses
the same timing eligibility predicate. One interval has at most one module owner.

Delete a saved entry and its associated detail-viewing records atomically, with
an explicit confirmation description. Independent dictionary lookups remain.
Statistics provides a confirmed Clear lookup timing action that removes all
lookup records, including dates outside the current filter, without removing
saved-detail records, collections or dictation. Late writes cannot recreate them.

## Persistence and recovery

Add one vocabulary viewing table in the additive 6-to-7 Room migration, retaining
the complete 1-to-7 chain. Preserve every original column, raw snapshot, score and
annotation/content relationship. Do not invent historical viewing records.

Backup format 6/database 7 includes all fourteen categories in one consistent
snapshot, with validated export, preview counts, atomic replacement and readback.
Formats 1-5 preserve their original normalization and restore empty vocabulary
timing. Preview and confirmation explain that replacement clears current timing.
Unsupported versions are rejected before mutation. Keep size limits, empty
replacement, cancellation, rollback and stale-preview detection.

Flush and stop timing before restore. Shared restore generations invalidate old
sessions and queued writes after replacement. New journals use fingerprint 6;
freeze versions 1-5 serialization and eligibility. Legacy comparisons additionally
require empty vocabulary timing, so new records cannot match an old journal.

## Required evidence

Test empty data, unequal accuracy denominators, passage/set identity collisions,
intentional retries, duplicate submissions/collection, unfinished rounds, date
boundaries, time zones, deletion and exact restoration/restart totals. Inject clocks
for timer tests; exercise real process termination and independently compare raw
databases. Cover pending-write failures, stale callbacks, timer ownership and
deletion/restore isolation.

Retain thirteen device configurations and the coverage of 350 existing device
executions plus 58 dictation executions. Add statistics and timing cases for API
26/37, rotation, keyboard, dark appearance, 200% fonts and accessibility semantics.
Existing history checks explicitly select Practice history. Retain real offline
speech checks and the existing observed process-interruption gates.

Pin accepted original P4-04 source
`dee953df880c1c5b916585be8ae20dbb050df394`, run `52799699705`, artifact
`18261016933`, archive SHA-256
`2cd3edeec863252c3fa83567712e867d43251b3a67dba0b751637fa679ac8859`.
Application SHA-256: `e9eb81b592fe1cb5670d871358b42397d17619cae89c08405f75707d9a95780c`.
Test APK SHA-256: `cfba7ff00ebfa208afa016ed51518181a57de06bc4b1182cf01e574f29a3cea9`.
Require 24 unchanged-original-APK upgrades, 16 legacy imports and 14 original
receiver rejections of format 6 across API 26/37. Never rebuild historical APKs.

Pass content/dictionary conversion, Python, lifecycle, JVM, Lint and both APK
builds. The verify_statistics gate independently binds exact source, APK hashes,
signatures, raw logs, database snapshots and executed checks. Retain evidence for
at least 90 days and publish the candidate/recovery instructions with it.
