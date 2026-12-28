# Recover learning data and mistake reviews — P4-02 candidate

This guide applies to **0.3.0-beta.2 / 9**, package
`org.ielts.evo.android.debug`, with the authorized preview signature. The
[0.2.0 recovery guide](RECOVERY.md) remains the historical guide for that exact
accepted release. P4-02 is a review candidate, not independent stable acceptance.

## Before recovery

Finish saving practice and review answers, save annotation edits, and return to
the library. In **设置 → 学习数据备份 → 导出备份**, select a trusted destination
through the Android system picker. Wait for **备份已保存并验证**. Keep the ZIP,
source version, date and displayed counts; a filename alone does not prove a
verified save. Keep a separate copy outside the device if device loss matters.
Backups contain readable answers, content and notes; keep them private.

The new export preserves all ten categories: passage drafts/history, annotation
versions/notes, set drafts/history, independent mistake sources, mistake entries,
review drafts and review results. It retains original snapshot strings. Local
appearance settings remain on the receiving device. Unsaved editor input and
unrelated files are excluded.

## Preview and replace

1. Choose **选择备份并恢复** and select the original ZIP without extracting or
   editing it. Wait for **备份预览**. Check source version, time and compatibility.
2. Compare **备份中**, **将恢复** and **本机当前**. Format 1/database 2 contains
   four original categories; format 2/database 3 contains six. The candidate
   deterministically creates mistakes from their stored wrong/unanswered history.
   Restoration counts can therefore exceed file counts. Format 1 also replaces
   existing set data with empty collections.
3. Format 3/database 4 restores exactly its ten saved categories. Deleted mistakes
   stay deleted even if their original history remains in the file. Mistakes whose
   original history was deleted remain usable because their sources are independent.
4. **取消恢复** changes no learning data. **恢复此备份** opens a second confirmation.
   Read the full replacement counts before choosing **确认覆盖并恢复**. Existing
   reviews, drafts and results are replaced together with all other learning data.
   Empty backups clear all ten categories. There is no merge or automatic undo.
5. If local data changed after preview, review the refreshed counts and confirm
   again. Wait for **学习数据已完整恢复**. Old practice/review/editor state is
   invalidated; reopen records from their lists.
6. Reopen the application and verify passage/set history, annotations, **错题 →
   全部**, an unfinished review and its previous results. An independent source
   can correctly show **原阅读历史已删除**. Check local appearance separately.

## Deletion and interruptions

Deleting reading history does not delete its mistakes or reviews. Delete a
mistake separately in its details; confirmation removes its draft and all review
results. To recover a deleted mistake, restore a verified earlier backup. That
also replaces newer work, so export the current state first. Restoring a legacy
format intentionally reconstructs mistakes from its original history; it has no
record of later manual mistake deletion.

A failed read or transaction preserves current learning data. After process
interruption, the application compares complete data with its private operation
journal and reports the observed result without replaying restoration. Old
journals can be recognized after migration only while deterministic backfill is
unchanged. A later review or deletion prevents an old fingerprint from proving
success. If the reported state is uncertain, inspect the actual records and keep
both backups before deciding to retry. Cleanup failure after commit is reported
separately from data restoration.

The original P3 and P4-01 applications reject format 3. Keep their original
backups when retaining an older installation. Do not downgrade an installed APK,
change the manifest version, or remove categories to bypass incompatibility.
Supported import limits remain 32 MiB ZIP, 64 KiB manifest and 32 MiB decompressed
payload. Keep an oversized export and existing app data; partial import is not
supported. See the [format contract](../../developer/tests/android/BACKUP_FORMAT.md)
and [candidate verification contract](../../developer/tests/android/MISTAKE_REVIEW.md).
