# Candidate CI evidence

These files come from [Android run 51055913878](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51055913878),
attempt 1, source `4cb50c1c44efa1e652d127cf6ed3be5961a3d2c0`.
The trusted application and test APK hashes are in [build-info.json](build-info.json).
The archive IDs and GitHub digests are recorded in [artifacts.json](artifacts.json).

[verification.json](verification.json) records an independent check of downloaded
raw instrumentation completion/skip/failure markers, all 15 new method names on
each baseline API, report provenance, the six before/after/restart database
comparisons, the immutable records after UI reopening, JVM execution counts,
Lint errors and every beta-kit checksum. This agrees with the runner's
[beta-validation.json](beta-validation.json): 131 device executions plus six
original-APK upgrades with four instrumented stages each.

The directories retain all executed instrumentation logs and their device/upgrade
reports, the JVM XML and Lint output. Diagnostic/preparation logs and synthetic
emulator database snapshots remain in the downloaded complete Actions artifacts;
the report's command-log references identify those files. Physical database
snapshots are never included here. SHA256SUMS covers every retained file.

Four screenshots from this run were visually inspected:

- [Dark compact phone at 200%](screenshots/compact-large-font-confirmation.png).
- [Dark native-density tablet at 200%](screenshots/native-tablet-large-font-confirmation.png).
- [API 26 failed deletion and retry](screenshots/api-26-failure-retry.png).
- [Retained annotation after the only old-version attempt was deleted](screenshots/retained-archived-annotation.png).

Their source paths and hashes are in [the screenshot manifest](screenshots/manifest.json).
See the [candidate report](../README.md) for behavior and the independent
[HONOR report](../physical/README.md) for physical results.
