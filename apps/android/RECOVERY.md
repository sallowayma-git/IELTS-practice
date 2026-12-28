# Back up and recover learning data — internal stable 0.2.0

For the P4-02 mistake-review candidate, use the separate
[ten-category recovery guide](MISTAKE_RECOVERY.md). The procedures and accepted
artifact below remain specific to internal stable 0.2.0.

This guide applies to **0.2.0 (version code 7)**, package
`org.ielts.evo.android.debug`, with the authorized preview signature. It covers
saved drafts, practice history, annotations and their retained article versions.
The application runs offline; copying a backup between devices is a separate
file-transfer step.

Use the [accepted stable kit](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853/artifacts/17783675980)
from source `98b4527526d850d61867a22e5509ae286bc94513`. Follow the
[installation and signature checks](../../developer/tests/android/reports/p3-04/UPGRADE.md)
before installing it. The application APK SHA-256 is
`26ab6a00fa412a757309daa152bf59125a77330c7769b4d9ca86810420d7ad29`.
The [recovery exercise report](../../developer/tests/android/reports/p3-05/README.md)
maps the steps below to execution evidence and distinguishes device actions,
controlled test failures and previously accepted compatibility results.

## What a backup preserves

| Included | Meaning after recovery |
| --- | --- |
| Saved drafts | Answers, marks, saved timer and reading positions, identifiers and revisions, with the original passage/question snapshot |
| Practice history | Submitted answers and original scores, timestamps and duration; old attempts are not regraded |
| Annotations | Highlights, notes, anchors, identifiers, revisions and timestamps |
| Retained article versions | Frozen content associated with annotations, including versions with no remaining annotation |

Appearance preferences stay on the receiving device. Unsaved input, unsaved
annotation editor text, credentials and unrelated files are not included. A ZIP
backup is not a copy of the raw database and is not a desktop synchronization
file. See the [format contract](../../developer/tests/android/BACKUP_FORMAT.md)
for the exact stored fields.

**Recovery replaces all four categories together. It does not merge records or
restore just one deleted item. An empty backup clears all four categories after
confirmation. There is no automatic undo.** Export the current state first if
you might need to return to it. Restoring an older file also replaces newer work.

## Export and keep a verified copy

1. **G1 — Finish saving.** In practice, wait for **已保存**. Save annotation
   edits explicitly and leave the editor. Return to the library before opening
   **设置**. Resolve any save failure first: a backup contains persisted data,
   not input still waiting to save.
2. **G2 — Export.** In **学习数据备份**, select **导出备份**. Choose a trusted
   location in the Android system file picker, for example the device's Downloads
   folder, and use its Save action. Keep the suggested unique ZIP name or another
   name you can recognize. Picker wording and folder arrangement depend on Android
   and the document provider. Canceling the picker changes no learning data.
3. **G3 — Check completion.** Wait for **备份已保存并验证** and its four counts.
   The app writes, closes and reads the destination back before reporting this
   result. Merely seeing a ZIP filename does not prove success. Note the file,
   date, source version and counts. As an additional non-destructive check, use
   G5 to preview this file, then **取消恢复** without applying it.
4. **G4 — Retain the original.** Keep the verified ZIP in a location you control.
   For recovery after device loss, retain a second copy outside that device.
   Transfer the complete ZIP without extracting or editing it, then preview the
   transferred copy on the receiving app. Keep both the old and new backups until
   the intended recovery has been checked.

The ZIP is **unencrypted**. Anyone who can read it can read answers, notes,
history and stored text. Use storage and account access controls appropriate for
that data. Do not attach a real backup to a public issue, pull request or support
log. The app does not upload it; a selected cloud document provider can transfer
the file under that provider's settings. Its checksum detects corruption, not
the identity of whoever supplied the file. Only restore a file whose origin you
trust.

## Preview, cancel or recover

5. **G5 — Preview.** In **设置**, select **选择备份并恢复** and choose the ZIP.
   Wait for **备份预览**. Check **来源版本**, backup time, **兼容：备份格式 1 ·
   数据库 2**, and all four counts under **备份中** and **本机当前**. A version
   label or filename alone is not a compatibility guarantee. If the file, date or
   counts are unexpected, select **取消恢复**. The picker can also be canceled;
   during reading, **取消读取** is available. Preview alone changes no data.
6. **G6 — Decide explicitly.** Select **恢复此备份** to open **确认完整覆盖学习数据？**.
   Read both sets of counts and the replacement warning. **返回核对** dismisses
   the dialog without restoring; **取消恢复** then closes the preview. An empty
   file displays **空备份将清空全部学习数据。** Proceed only if clearing all four
   categories is intentional. To apply the chosen file, select **确认覆盖并恢复**
   once and wait. If local data changed after preview, review the refreshed counts
   and replacement decision, then confirm again.
7. **G7 — Verify the result.** Wait for **学习数据已完整恢复**. Reopen the library,
   history and annotations to check the intended drafts, answers, scores and notes.
   Check that local appearance is still correct. Older annotation content may be
   under **其他版本** / **查看其他版本**. Do not treat an old open practice page as
   proof of the result: restore invalidates old editing sessions.
8. **G8 — Reopen independently.** Close and reopen the application, then check the
   same records again. Keep the source ZIP and the pre-recovery backup. Reopening
   a draft can legitimately advance its saved timer, revision or scroll position;
   these normal reading updates are different from lost answers or replaced text.

Wait for an active operation to finish. Export and restore are serialized and
repeat taps are ignored. Rotating the device retains the active workflow; it does
not authorize another restore. On small screens or large text, scroll the settings,
preview or confirmation contents to reach the controls.

## Common recovery situations

- **Accidental deletion:** use a verified backup made before deletion. Follow
  G1–G8, first exporting the current state. Restoring the older backup replaces
  newer work too; selective recovery and record merging are unsupported. Without
  an earlier usable backup, this guide cannot recover deleted records.
- **Replacement device or a fresh installation:** install the verified stable
  package, copy the original ZIP to a trusted accessible location, and follow
  G5–G8. Expect empty local counts on a new installation. Appearance is local and
  must be selected on that device. The receiver does not need the source database.
- **Return to the pre-recovery state:** select the verified backup exported before
  the unwanted replacement and follow G5–G8. This is another complete replacement,
  not an automatic undo. Export any newer state you want to retain first.
- **Compatible app update:** retain the installed data and upgrade with the same
  package and authorized signature. Follow the installation instructions; do not
  uninstall or clear app data as an update workaround. File compatibility does
  not authorize installing an older APK over the current app.

## Compatibility and supported limits

| File producer / receiver | Verified boundary |
| --- | --- |
| Original beta.3 / code 4 | Can export; cannot import. Its actual exports are accepted by stable. |
| Original beta.4 / code 5 and beta.5 / code 6 | Their actual exports are accepted by stable. Stable exports were also restored in these unchanged original versions on fresh API 26/37 receivers. |
| Stable 0.2.0 / code 7 | Export, preview and complete replacement; current guide exercises this exact distributed artifact. |
| Other packages, format versions or database versions | Rejected; future versions and desktop exchange are not promised. |

The [independent stable acceptance](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/35)
records the actual forward/reverse file tests. Manifest compatibility requires
this package, `evo-learning-backup`, format **1** and database **2**. The producer's
application version is displayed for provenance; it is not itself the import gate.

Import limits are inclusive: **32 MiB total ZIP bytes**, **64 KiB uncompressed
manifest**, and **32 MiB uncompressed learning-data payload**. The actual bytes
read are bounded. A highly compressed ZIP can still exceed the payload limit.
The exporter can produce a valid backup larger than these import limits, so
successful export alone does not guarantee that this version can restore it.
Keep such a file and the existing app data; do not trim records, split the ZIP or
edit its manifest. There is no supported partial-import workaround in this version.

## Failed or interrupted operations

| What you observe | Data/result and next action |
| --- | --- |
| Picker canceled; **已取消导出**, **已取消恢复** or **已取消读取** | Learning data is unchanged. Start again when ready; canceling confirmation alone returns to preview. |
| **无法打开系统文件选择器** | No file was applied. Retry with a working system document provider. If it persists, retain the current data and report the message. |
| **备份无法准备** | No verified export was created; saved data is unchanged. Resolve any saving problem and retry. If preparation repeatedly fails, preserve the data rather than clearing it. |
| **导出未完成** or interrupted export | Do not rely on the destination file. The app does not resume a partial external write. Preserve older verified copies, remove only the known incomplete output, then export to a new file. A provider unable to read saved bytes back cannot report verified success; try a trusted local location. An interruption notice may depend on Android restoring the previous screen state, so its absence is not proof that a file is complete. |
| **备份无法读取或内容无效**, incompatible format/database or other-package message | The selected file was not applied. Keep the original, check that transfer completed and select the correct trusted backup. Do not repair it by editing the ZIP. Repeated rejection of the known original needs investigation. |
| **备份超过当前恢复大小上限，请保留原文件。** | No data was replaced. Retain the file and current data; this release cannot restore the oversized backup. |
| **本机数据已变化，请核对最新数量并重新确认。** | The stale preview was not applied. Review the refreshed counts and replacement decision. Cancel if unsure. |
| **上次读取备份已中断，原学习数据完整保留。** | Reopen Settings and select the file again. The partial read is not replayed. |
| **恢复未提交，原学习数据完整保留。** or **上次恢复未提交** | The replacement transaction did not commit. Check the original records, retain the source file, then retry selection and confirmation if recovery is still wanted. |
| **上次操作后，学习数据已与备份完整一致。** | The complete current state matches the target backup. Verify G7–G8; do not repeat recovery merely because the previous process ended. |
| Successful recovery followed by **操作标记未能清理** or **临时文件未能清理** | A cleanup warning does not undo committed data. Reopen the app, check its result and G7–G8. If cleanup keeps failing, preserve the data and ZIP and report the message instead of repeatedly overwriting. |
| **当前数据与操作记录不同** or **无法核验上次恢复或清理临时文件** | The app cannot classify the state as the recorded old/target snapshot. Do not assume success or rollback. Preserve current data and backups, inspect visible records and seek investigation if verification still fails after reopening. No automatic restore is replayed. |

If the app cannot open, the database is damaged, the device is inaccessible, or
no valid backup exists, recovery is outside this guide's verified boundary. Do
not uninstall or clear data to troubleshoot. A maintainer may preserve a stopped
raw database for investigation, but raw database copying is not a supported
user import procedure. Report only the version, exact message and non-sensitive
steps; keep personal databases, backups and screenshots private.
