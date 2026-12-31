# P4-05 statistics candidate and recovery guide

The candidate is **0.3.0-beta.5 (12)**, Room **7**, backup format **6**.
Install the authorized preview APK over the existing `org.ielts.evo.android.debug`
installation using the same signing certificate. Export a backup in the installed
application before updating. Do not uninstall or clear application data.

## Reading the statistics

Open **记录 → 学习统计**. The initial range is **累计**. **近 7 天** and
**近 30 天** include today in the displayed device time zone. The range is based
on submission time for practice, first creation for retained vocabulary, and the
last saved time for vocabulary viewing. A record crossing midnight belongs wholly
to its attribution date. Changing the time zone or returning to the foreground
refreshes the date boundaries.

Reading lists single-passage and whole-set completions separately. One whole set
contributes its saved duration once. Mistake review uses independent submitted
reviews, and dictation uses completed rounds and their frozen word grouping.
Accuracy divides summed saved correct points by summed possible points; it never
averages percentages or regrades historical snapshots. A zero denominator displays
**暂无成绩**. Vocabulary accuracy is **不适用**.

The total includes only recorded completed-practice and vocabulary viewing time.
All unfinished reading, review and dictation are displayed separately, across all
dates, with their saved time. Partially answered dictation remains unfinished.
**练习历史** retains the existing review and deletion controls. Tabs, ranges and
scroll positions survive navigation and Activity recreation.

## Vocabulary timing and deletions

Timing runs only while a matched definition or saved entry detail is visible and
interactive in the foreground. Waiting, editing, covered windows, background and
backup/recovery operations pause timing. A vocabulary overlay pauses the reading
or review beneath it and preserves any manual pause. Rotation and background return
continue the same viewing; switching or reopening creates a new identity.

The application checkpoints cumulative time every five seconds and saves the tail
on normal exit or backgrounding. A failed write leaves the pending value available
with **重试保存浏览时长**. Keep the application open to retry. Process termination
recovers only committed time; the missing tail is never inferred from wall time.
Vocabulary time before this version is **此前未记录**.

Statistics are calculated from retained records. Deleting reading history does not
remove independent review or dictation records. Deleting a mistake removes its
reviews. Deleting a vocabulary entry also removes its associated detail timing in
one transaction; independent lookup timing remains. **清除查词计时** removes every
independent lookup record, including dates outside the selected range, after a
separate confirmation. Saved vocabulary and its detail timing remain.

## Back up and restore

Format 6 contains fourteen learning categories, including vocabulary viewing
identities, sources, references, timestamps, cumulative durations and revisions.
All thirteen earlier categories retain every column and original snapshot JSON.
The packaged content, dictionary and local appearance preferences are not replaced.

Formats 1–5 remain importable using their original normalization rules. They contain
no vocabulary timing: both preview and final confirmation explicitly warn that
restoring one clears all local lookup and detail timing. An empty backup replaces
all learning data with empty categories. A newer backup is rejected by applications
that do not understand its format; retain an original older backup for those apps.

The preview is read-only. Recheck counts and version before confirming. A changed
local database invalidates an old preview. Recovery pauses and saves timing first,
then atomically replaces and rereads all fourteen categories. Cancellation before
commit or a failed transaction leaves the previous database intact. A successful
commit invalidates the old session generation, including queued retries.

After interruption, reopen and read the recovery status before retrying. The new
journal fingerprint is version 6. Versions 1–5 retain their original byte comparison
rules and cannot report success when additional vocabulary timing exists.

## Reproducible review evidence

Dispatch the Android workflow on the exact candidate branch with
`verify_statistics=true`. The independent gate requires the signed APK and test APK,
matching full source SHA, 101 or more passing JVM tests, Lint, all thirteen retained
device configurations and 350 existing executions, the 58 offline dictation
executions, 39 additional statistics layout executions, and 34 statistics storage
and process-recovery executions. It also verifies 24 original-APK upgrades,
16 original legacy exports restored into this version, and 14 original applications
rejecting format 6. P4-04 uses run `52799699705`, artifact `18261016933`.

Raw logs, screenshots, stopped-process databases, original archives, APK hashes,
certificate hashes and the independent report are retained for at least 90 days.
The generated statistics kit contains the candidate, this guide and checksums.
Physical-device integrated acceptance remains P4-07. This delivery stops at
**In Review**; merging and independent acceptance require their separate steps.
