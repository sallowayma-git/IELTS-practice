# Updating to beta.3 and exporting a backup

1. Verify the kit's `SHA256SUMS`, `build-info.json`, version `0.2.0-beta.3` (code 4), package and certificate. Use the exact trusted candidate APK; pull-request APKs use a different ephemeral signer.
2. Update the existing preview with the same authorized certificate using `adb install -r IELTS-EVO-0.2.0-beta.3.apk`. Do not uninstall, clear application data or downgrade.
3. Reopen existing drafts, history and annotations. Keep the installation and original-data comparison evidence separate from fresh UI observations.
4. Open Settings, select **Export backup**, and choose a trusted location. Wait for the saved-and-verified confirmation. Preserve the resulting ZIP outside application-private storage.
5. Cancellation leaves learning data intact. If writing or verification fails, keep the application data, remove any incomplete destination file and export again. A file left by an interrupted operation is not a verified backup.

Backups contain learning data and frozen content, are unencrypted and omit appearance settings. This release does not offer restore. P3-02 will implement preview and restore against the documented version-1 contract.

Automated verification uses disposable API 26/37 emulators and original distributed application/test APK pairs from P1, P2-04, P2-05 and accepted beta.2. Physical acceptance uses the actual installed baseline and preserving tools. Never run clearing instrumentation on a personal device. Raw physical databases and exported learning data stay local; publish only reviewed, sanitized evidence.
