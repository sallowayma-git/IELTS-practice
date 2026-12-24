# Internal beta.5 upgrade and compatibility verification

Keep the downloaded kit and verify every entry in `SHA256SUMS` before installing.
Check `build-info.json` and `validation.json` for the exact tested source, workflow,
APK, version code 6, package `org.ielts.evo.android.debug` and certificate SHA-256
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
Actions evidence is retained for at least 90 days; retain a verified local copy.

Use the same package and certificate for an update. Do not uninstall or clear
personal application data. Save current work and export a verified backup before
updating an export-capable version. Backups are unencrypted and must be stored in
a trusted location. This P3-03 delivery does not perform a personal-tablet update.

The tested direct upgrade sources are original P1, P2-04, P2-05/beta.1, beta.2,
beta.3 and independently accepted beta.4, on API 26 and API 37. P1's schema 1
migrates to schema 2; the other sources retain schema 2. Every path compares all
persisted columns before reopening practice, then exports and restores the
upgraded data after an independently observed empty replacement and restart.

For restoration, open Settings, select a backup, check its source version and all
four counts, then use the separate complete-replacement confirmation. Cancel
leaves current data unchanged. Restore replaces drafts, history, annotations and
article versions; it does not merge records or restore appearance settings.
An empty backup clears all four learning categories after confirmation. Keep
your previous backup because restoration provides no automatic undo.

The file compatibility matrix is beta.3 to beta.5, beta.4 to beta.5, and beta.5
to original beta.4, with package/format 1/schema 2 validation and unchanged archive
bytes. Reverse file compatibility is tested on separate fresh emulators, never
by downgrading an installed application. Beta.3 cannot import. Unsupported
formats, corrupt files or invalid records are rejected without applying them.
Limits remain 32 MiB archive, 64 KiB manifest and 32 MiB decompressed payload.

After an interruption, reopen the app and inspect the reported restore result.
Recovery classifies complete before/after data without replaying the operation.
If verification fails, retain the original archive and retry selection only after
the reported operation finishes. A cleanup warning after commit does not mean
the committed replacement rolled back.

Reproduce acceptance from the source commit named in the kit by dispatching
the Android workflow with `verify_beta=true`. It pins original artifacts, builds
with the authorized internal signer, executes 219 device tests, twelve upgrades
and two reverse compatibility jobs, then packages the tested application.
All clearing/seed/replacement automation requires disposable emulators. These
internal instructions do not replace P3-05's stable-artifact recovery guide.
