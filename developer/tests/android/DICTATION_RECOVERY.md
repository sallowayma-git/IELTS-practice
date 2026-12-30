# Offline dictation candidate: installation and recovery

This kit contains the internal **0.3.0-beta.4 / versionCode 11** candidate for
P4-04. Its application ID is `org.ielts.evo.android.debug`. Review submission
does not constitute phase acceptance or authorize merging. P4-05 owns learning
statistics, P4-06 owns complete feature integration, and P4-07 owns physical
device acceptance.

## Check and install the candidate

Use `app-debug.apk` from the same kit as `build-info.json`, `verification.json`
and `SHA256SUMS`. Verify the file hashes before installation. The approved
preview signing certificate SHA-256 is
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
The metadata identifies the exact source commit and CI run. Install as an update
over the existing internal preview; do not uninstall it or clear its storage.
The production application ID is a different installation.

Before updating, export a backup from the installed application through
**设置 → 备份与恢复** and retain the successful export. Updating preserves the
existing reading, annotation, set, mistake-review and vocabulary records.
The new database adds dictation drafts and results without rewriting those
eleven existing tables.

## Prepare offline pronunciation

Open **词汇 → 听写 → 新建练习 → 选择离线语音**. The list includes English voices
that their installed system engines report as offline and fully installed.
Use **打开系统语音设置** to prepare an English offline resource if the list is
empty, then return and select **重新检测**. Resource preparation may require a
connection in the system settings; practice uses the installed offline voice.

The product contains no TTS engine or voice data. Each round saves the selected
engine and voice, with speech rate and pitch both fixed at 1.0. A missing saved
voice does not silently select another one: re-detect and explicitly choose a
replacement. A restored backup can be reviewed without its original voice,
but continuing an unanswered word requires an available offline voice.

## Practice and resume

Choose individual saved meanings using search, **全选当前筛选结果** or **清空选择**,
or choose a random 10 or 20 different word forms. Fewer available words produce
a smaller round. Matching word forms share a question and retain every selected
meaning and context. Check a changed selection again if the app reports that
the vocabulary collection changed before the round started.

Play the current word to completion before **提交本词** or **不知道** becomes
available. Replay as needed. Submitting commits that word's input and feedback;
the answer then becomes visible and cannot be edited. **下一词** continues the
fixed saved order. The last submission creates the complete result. Empty input
and **不知道** are incorrect answers. Comparison ignores case and Unicode
whitespace differences, but preserves punctuation, hyphens and word forms.

**保存并返回听写** waits for the current save. Each unfinished round appears
separately and can be resumed or deleted after confirmation. Editing or deleting
the original vocabulary does not change an existing round or result. Background
time, manual pause and feedback reading time are excluded from practice time.
Leaving the foreground, losing audio focus or disconnecting headphones stops
playback; return and press Play explicitly.

Only **已保存** confirms the latest input is committed. If a save or submission
fails, keep the screen open and retry. The input stays available in the screen;
after process termination the app can recover only the most recent successful
save. No failed submission displays committed feedback or creates a duplicate
result.

## Backup compatibility and replacement

The candidate exports **backup format 5 / database 6**, containing all thirteen
learning categories, including every unfinished dictation round and result.
The system TTS engine and its installed resources remain local to the device.

| Backup source | What importing into this candidate does |
| --- | --- |
| Format 5 / database 6 | Replaces all thirteen categories with the saved snapshots |
| Format 4 / database 5 | Restores the eleven original categories and clears all local dictation |
| Format 3 / database 4 | Restores the ten original categories and clears vocabulary and dictation |
| Formats 1–2 | Applies the established set/mistake normalization and clears categories absent from that format |
| Empty supported backup | Clears all learning data after the same preview and confirmation |

Review both the source counts and current local counts, then confirm the complete
replacement. Both preview and final confirmation warn when an old backup will
clear dictation. Appearance preferences remain local. If local learning data
changes while a preview is open, review the refreshed preview and confirm again.
Older application versions reject format 5; keep their original backups if an
older installation must remain usable. No lossy old-format export is offered.

A failed read or validation leaves learning data unchanged. A failed database
replacement rolls back all categories together. After an interruption, reopen
the app and read **上次恢复结果**: it compares the complete committed database
with the operation journal and never replays a restore automatically. Successful
restoration closes the old dictation session and rejects its queued writes and
late audio callbacks. Open a restored round explicitly to continue.

## Verification evidence in this kit

`verification.json` binds the candidate to the source commit, both APK hashes
and signatures, raw test logs, exact database columns and original JSON, backup
archives and screenshots. The workflow retains artifacts for at least 90 days.
The gate requires the 350 existing device executions in 13 configurations,
additional dictation tests on API 26 and 37, 22 original APK upgrade paths,
14 legacy backup imports and 12 original-app format-5 rejection paths. Real
speech tests use the hash-pinned official eSpeak NG 1.52.0 dependency on disposable
emulators; it is not included in the product APK.
