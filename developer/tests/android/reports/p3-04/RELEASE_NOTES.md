# IELTS EVO 0.2.0 — internal stable reading release

Version code **7**, package `org.ielts.evo.android.debug`, minimum Android API 26.
This internal stable release retains the existing Debug build channel and the
authorized preview certificate. It does not introduce store distribution or a
new release-signing identity.

The reading product includes the offline twelve-passage / 160-question catalog,
saved practice, immutable history and history management, versioned passage
annotations, responsive phone/tablet layouts, dark appearance and enlarged text.
Learning-data backup export, preview and confirmed complete replacement retain
Room schema 2 and backup format 1. Appearance preferences remain local. Backup
files are unencrypted and should be kept in a trusted location.

This delivery preserves application behavior and extends exact-artifact
verification: fourteen original-APK upgrade paths, six original beta.3/4/5 backup
imports, four exports restored in original beta.4/5, and 219 device executions
on API 26/37. Six observed process interruptions have separate restart evidence.
Historical applications are verified original artifacts, never rebuilt.

The Actions `android-stable-kit` contains the exact tested application APK,
provenance, checksums, validation results and sanitized HONOR evidence. Packaging
requires the complete automated matrix and physical evidence bound to the APK's
digest, package, version and signer. The `verify_beta` compatibility entry produces
an internal validation candidate; it does not satisfy stable physical acceptance.

Read `UPGRADE.md` and verify `SHA256SUMS` before installation. The formal exercised
recovery guide is P3-05; independent phase acceptance is P3-06. PR review and
distribution evidence do not themselves constitute integrated delivery acceptance.
