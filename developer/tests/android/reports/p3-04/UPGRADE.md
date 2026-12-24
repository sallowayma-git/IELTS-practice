# Install and verify internal stable 0.2.0

Download the `android-stable-kit` from the successful trusted Actions run linked
in the P3-04 report. Keep a verified local copy: Actions evidence is retained for
at least 90 days. Verify every `SHA256SUMS` entry and the downloaded archive digest
reported by GitHub before installation.

Check `build-info.json` and `validation.json`: version **0.2.0 / 7**, package
`org.ielts.evo.android.debug`, and certificate SHA-256
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
The application APK must match `build-info.json`; `physical-verification.json`
must identify the same APK bytes. Its tested source may precede a documentation-
only commit; the exact APK digest must still match. PR builds use an ephemeral
signer and are not compatible distributed updates.

Save current input and, on beta.3 or later, export a backup through Settings and
retain the verified file. Earlier versions cannot export: preserve their stopped
local data before updating. Update with the same package and authorized signer:

```sh
adb -s YOUR_DEVICE install -r IELTS-EVO-0.2.0.apk
```

Do not uninstall, clear personal data or use downgrade installation. Tested
direct upgrade sources are original P1, P2-04, P2-05/beta.1, beta.2, beta.3,
beta.4 and beta.5 on API 26/37. P1 migrates schema 1 to 2; all other sources
retain schema 2. Reopen the application and check drafts, history, annotations
and appearance. On the authorized HONOR, physical evidence additionally covers
preserving upgrade, preview/cancel, same-source replacement and independent
restart, followed by both-orientation UI checks.

Backups contain drafts, attempts, annotations and retained article versions.
They exclude appearance preferences. Select a backup in Settings, inspect its
source and four backup/local counts, then separately confirm complete replacement.
Cancel leaves data unchanged. An empty backup clears all four categories after
confirmation; restoration merges no records and provides no automatic undo.

The supported file contract remains this package, format 1 and database 2.
Actual beta.3/4/5 exports are tested in stable; stable exports are tested in
unchanged original beta.4/5 applications on fresh emulators. Beta.3 cannot import.
These are file-compatibility checks, not permission to downgrade an installed app.
The limits remain 32 MiB archive, 64 KiB manifest and 32 MiB decompressed payload.
Corrupt, incompatible or invalid records are rejected without applying them.

After interruption, reopen the app and inspect the restore result. It classifies
complete before/after data without replaying the operation. Keep the original
backup when an operation fails; wait for the operation to finish before retrying.
A cleanup warning after commit does not mean that committed data rolled back.

For reproduction, use the source named in `build-info.json`. Dispatch Android
with `verify_beta=true` to build and validate a candidate before physical testing.
After collecting and committing sanitized exact-APK physical evidence, dispatch
with `verify_stable=true` to require that evidence and package the stable kit.
The clearing, seeding and failure-injection test runners are for disposable
emulators only. Private tablet databases, archives and screenshots stay local.
This installation note does not replace P3-05's formal tested recovery guide.
