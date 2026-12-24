# IELTS EVO 0.2.0-beta.5

Internal migration and backup compatibility candidate for P3-03, version code 6.
Package: `org.ielts.evo.android.debug`. The authorized preview signing identity,
Room schema 2, backup format 1 and twelve-passage / 160-question catalog remain.

This candidate expands automated verification to twelve original-APK upgrades,
upgrade/export/replace/restore/restart journeys, and actual beta.3/beta.4 backups
restored in beta.5. Reverse compatibility restores an unchanged beta.5 export in
the original accepted beta.4 on fresh API 26 and API 37 emulators. Historical
applications and their instrumentation APKs are downloaded and verified, never
rebuilt. Empty and populated schema 1-to-2 migration cases increase the existing
215 device executions to 219. Six observed restore process interruptions retain
their independent restart checks and are not counted as JUnit passes.

Compatibility depends on package, backup format and database schema, not the
source application's version order. Beta.3 supports export only. Downgrade
installation is not supported or exercised. Appearance preferences remain local.

The beta kit contains the exact APK tested by its identified workflow, plus
integrity and validation metadata. It is packaged only after all required checks
pass. This is an internal candidate; stable distribution, physical-device
verification of that stable artifact, the final recovery guide and independent
integrated acceptance remain separate deliveries.
