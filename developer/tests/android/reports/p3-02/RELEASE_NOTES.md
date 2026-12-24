# IELTS EVO Android 0.2.0-beta.4

Internal preview, version code 5. The package `org.ielts.evo.android.debug`, authorized preview certificate and Room schema 2 remain unchanged.

Settings adds **选择备份并恢复** (Select backup and restore). Choose an exported ZIP using Android's document picker. The app privately stages and validates it, then shows its timestamp, source application version, compatibility and four backup/local counts. A separate confirmation completely replaces drafts, practice history, annotations and frozen article versions. Empty backups explicitly clear those four categories. Appearance preferences are retained.

Format 1/database 2 backups for the current package are supported, including original beta.3 exports. Import limits are 32 MiB for the ZIP, 64 KiB for its manifest, and 32 MiB for its decompressed payload. Unsupported, damaged, oversized or unreadable documents fail before changing learning data. If local data changes after preview, review the refreshed counts and confirm again.

Restoration preserves original JSON, IDs, revisions, timestamps, grading snapshots and content relationships in one transaction. Pending writes drain before replacement, and old editing sessions reset after commit. Export and restore are mutually exclusive. Rotation retains the current flow. Repeated taps do not start duplicate operations.

On process restart, the app checks its operation marker and complete data fingerprint, reports the observed result and removes staging without automatically replaying the restore. A cleanup warning after a successful commit does not mean the restored data failed. Backups are unencrypted; retain them in trusted storage.

This delivery is submitted for review with exact-build evidence. It is not the P3 stable release or final phase acceptance; P3-03 through P3-06 retain their reviewed scope.
