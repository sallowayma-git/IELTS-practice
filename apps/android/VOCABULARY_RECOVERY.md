# Offline dictionary and vocabulary — P4-03 candidate

This guide applies to **0.3.0-beta.3 / 10**, Room **5**, backup format **4**,
package `org.ielts.evo.android.debug`. Install the exact trusted-workflow APK
with the existing authorized preview certificate. Preserve the installed app
and its data with `adb install -r`; do not uninstall or downgrade. Export a
verified backup before updating. Pull-request APKs use an ephemeral signature
and are not preserving updates for the authorized internal installation.

The dictionary is bundled: the first lookup works without Internet access.
Open **词汇 → 查词与收藏**, or long-press a word in a reading passage and choose
**查词**. Initial preparation streams and verifies the bundled database. If it
is interrupted, missing or corrupt, use **重新准备词典**. Saved vocabulary remains
available while the dictionary is unavailable; it does not depend on that file.
The application requests no Internet permission. Source attribution, coverage
and the complete MIT notice are available under **词典来源与许可**.

Choose a definition line, adjust **收藏释义**, optionally add a note, then save.
The dictionary retains original comma-separated text within each line. Chinese
and English definitions are independent choices. A missing word shows **未收录**
and permits a custom definition. Matching normalized word/definition collections
add distinct paragraph contexts and keep existing notes; different definitions
remain separate entries. Saved details highlight the original quote in its
frozen paragraph, even after history deletion or a content update.

**词汇本** lists first collection times newest first. Search word, definition or
notes; open a record to edit its definition and notes. Custom words also permit
headword edits. A duplicate edit retains current input and offers the existing
record for inspection. Deleting requires confirmation. Save/delete failures keep
the previous record and allow retry. Rotation retains editing input; only saved
entries survive a process restart.

## Export, preview and restore

1. Save any pending practice, annotation or vocabulary edits. In **设置 → 学习
   数据备份**, export to a trusted location through the system picker and wait
   for **备份已保存并验证**. Keep the ZIP outside the device when appropriate.
   Backups are readable, unencrypted user data; preserve their original bytes.
2. Format 4 retains all eleven categories, including complete vocabulary rows,
   dictionary-definition snapshots and paragraph contexts. The bundled dictionary
   is rebuildable and excluded, as are appearance settings and unsaved edits.
3. Select **选择备份并恢复**. Check source version, time, **备份中**, **将恢复** and
   **本机当前** counts. Formats 1, 2 and 3 contain no vocabulary: restoring them
   clears the current vocabulary and contexts. Both preview and final confirmation
   explain this. Older mistake/set normalization rules remain unchanged.
4. **恢复此备份** opens the final confirmation. **确认覆盖并恢复** replaces all
   eleven categories together; an empty backup clears them all. **取消恢复**
   preserves current data. A changed local database requires a fresh confirmation.
5. Wait for **学习数据已完整恢复**, then reopen records from their lists. Previous
   editors are closed and their delayed writes rejected. Verify vocabulary count,
   meanings, notes and paragraph highlights, plus practice, history, mistakes and
   annotations. Format 4 never re-queries the dictionary to rewrite saved text.

Failed reads and transactions leave current learning data intact. After process
interruption, the app classifies the committed state using a complete version-4
fingerprint without replaying the operation. Old journals remain eligible only
with empty vocabulary and their original data conditions. If a result cannot be
determined, inspect records and retain both backups before retrying. A cleanup
warning after a successful commit does not mean the restored data was lost.

The original P3, P4-01 and P4-02 applications reject format 4. Keep older verified
backups for older installations. Do not edit archive versions or remove categories
to bypass compatibility. Limits remain 32 MiB ZIP, 64 KiB manifest and 32 MiB
uncompressed payload. An oversized export must be retained; partial import is
unsupported.

This is an internal review candidate. Merge, verification on new main,
Source-to-Base publication checks and independent acceptance remain separate;
integrated physical acceptance belongs to P4-06/P4-07. The candidate evidence
includes exact APK hashes and signatures, twenty upgrade paths, twelve legacy
imports, ten legacy rejections and the complete emulator matrix.
