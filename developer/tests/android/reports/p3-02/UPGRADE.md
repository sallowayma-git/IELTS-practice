# Updating to beta.4 and restoring learning data

1. Save current input. Export and retain a verified backup of the current data. Keep this file outside the application's private storage.
2. Verify `SHA256SUMS`, `build-info.json`, version `0.2.0-beta.4` (5), package and authorized preview certificate. Use the exact trusted candidate; pull-request builds use an ephemeral signer.
3. Preserve the existing installation with `adb install -r IELTS-EVO-0.2.0-beta.4.apk`. Do not uninstall or clear data. Reopen the app and check existing drafts, history and annotations.
4. Open Settings and choose **选择备份并恢复**. Select an `evo-learning-backup` format-1/database-2 ZIP for this package. Maximum sizes: ZIP 32 MiB, manifest 64 KiB, decompressed payload 32 MiB.
5. Review the time, source version, compatibility and all four backup/local counts. **取消恢复** keeps the existing data. To proceed, select **恢复此备份**, review the complete-replacement warning, then select **确认覆盖并恢复**. An empty backup clears all learning records. Appearance settings stay local.
6. Wait for the committed success message. Reopen drafts, history and annotations. Restart the app and check again. Restoring again replaces the same data; it does not merge or duplicate records.
7. A failed read, validation or transaction preserves original learning data; retry with the complete original file. A changed local fingerprint requires a refreshed preview and new confirmation. After process interruption, read the startup result; select the file again only if restoration is still needed. The app never automatically repeats a restore. A post-commit cleanup warning means data is restored and temporary cleanup needs another startup.

Automated verification uses disposable API 26/37 emulators, ten original-APK upgrade paths, original beta.3 document export/restore, and observed reading/transaction/post-commit process termination. Clearing instrumentation must never run on a personal device.

The authorized HONOR journey separately retains a stopped raw database/preferences snapshot and an independently verified export before upgrading. It exercises preview/cancel and a same-source restore, compares every column before/after/restart, and checks real drafts, history, annotations and orientation. Real databases and ZIPs stay local; only reviewed aggregate evidence is public.
