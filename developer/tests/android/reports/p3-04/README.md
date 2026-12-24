# P3-04: internal stable reading release

This report accompanies [PR #42](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/42)
for [P3-04 / #35](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/35).
The internal stable distribution is **0.2.0 (version code 7)**, package
`org.ielts.evo.android.debug`, Room schema 2 and backup format 1. It retains the
Debug channel, authorized preview certificate, reading content and application
behavior. Store distribution, a release tag and GitHub Release are outside this
delivery.

All **31 trusted workflow jobs passed** in the [stable workflow](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51607706986).
The [android-stable-kit artifact 17777723664](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51607706986/artifacts/17777723664) was downloaded again and
independently checked against original Actions ZIP digests, every manifest entry,
actual APK signatures, versions, assets, source and raw test evidence.
The machine-readable [verification.json](verification.json) records those checks.
Submission stops at review: merge and fresh-main / Source-to-Base verification
require separate authorization and independent delivery acceptance.

## Exact artifact and provenance

- Independently accepted starting main: `e0ee89f414da7f997df31be815f1035c7d4277ea`.
- Stable build source: `b9fb2717384a9f80f1ffdec8c07105a471481506`.
- [Lifecycle checks](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51607657520): 44 tests passed.
- Physical candidate source: `2f21e9653c2661da967667d10ac6bc9ca5c4afa9`, [run 51603537899](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51603537899).
- Application APK SHA-256: `26ab6a00fa412a757309daa152bf59125a77330c7769b4d9ca86810420d7ad29`.
- Instrumentation APK SHA-256: `59e5e6f883621358b245a1d8799557bf64878ce3d6e1b6859e48b05952724f3a`.
- Certificate SHA-256, both APKs: `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
- Reading pack SHA-256: `81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef`.
- Stable archive SHA-256: `5a5828b0e60dca17d1c3234e4924286d13150836f8b9d6fe1bd8126536719c9a`.

The application and test APK bytes match the physical candidate exactly. The
stable source adds evidence and packaging validation; packaging copies the tested
APK directly. A changed application digest invalidates the physical gate and
requires physical checks again. PR builds use an ephemeral signer and are not
the preserving-upgrade distribution. The final report follow-up changes only
documentation and independent evidence-download/checking helpers.

## Required verification

| Check | Passing evidence |
| --- | --- |
| Reading conversion | 12 passages / 160 questions |
| Android Python | 88 tests, including stable packaging rejection cases |
| Project lifecycle | 44 tests |
| JVM | 39 tests, zero failures/errors/skips |
| Lint | 0 errors; 14 existing warnings |
| Devices | 219 JUnit executions across 13 report profiles / 11 jobs |
| Restore interruptions | Six observed process terminations and six independent restart checks |
| Original upgrades | Seven original baselines × API 26/37 = 14 paths |
| Upgraded-data roundtrips | All 14 export / empty replacement / restore / restart paths |
| Forward backup files | Original beta.3, beta.4 and beta.5 → stable on API 26/37: six paths |
| Reverse backup files | Stable → original beta.4 and beta.5 on fresh API 26/37 emulators: four paths |
| HONOR ELN-W09 | API 33; 16 passing checks bound to this exact application APK |
| Stable kit | 14 checksummed entries plus SHA256SUMS |

The retained 219 executions cover layout, keyboard, rotation, dark appearance,
200% font, failure/cancellation, empty backups, idempotence, rollback and stale
save isolation. Intentional process terminations are counted separately from
JUnit passes. The candidate's first API 37 beta.5 upgrade attempt was obstructed
by a system Quickstep ANR; rerunning the unchanged original and candidate APKs on
a fresh emulator passed. That original failed archive remains available in the
Actions run and the local verification archive; it is not counted as a pass.
The stable run's first API 26 beta.2 attempt stopped when ADB returned 255 with
empty output while checking for a WAL file, after the repository test passed.
Its entire path was rerun on a fresh emulator with unchanged strict checks;
the failed snapshot was not accepted as evidence of data preservation.

The [original baseline registry](../../upgrade-baselines.json) fixes beta.5 to
source `e0ee89f414da7f997df31be815f1035c7d4277ea`, run `51591224040`, build artifact
`17768914389`, archive SHA-256
`f2dd98248334d3114dd48ccca2c51eb17bb0710c57368c32ab48d5e0889dbc0b`.
All historical application and instrumentation APKs are original downloaded
artifacts. Each upgrade compares SQLite columns, raw JSON, version relationships
and local preferences before UI navigation; exported files are compared with
their actual source, restored and restarted databases. Reverse compatibility
uses fresh receivers, never APK downgrades or replacement historical test APKs.

## Preserving HONOR verification

[Sanitized physical evidence](physical/verification.json) binds the installed
original beta.4 to the exact stable APK and authorized certificate. The stopped
database, WAL/SHM and preferences were retained before installation; its exported
backup was independently checked against the actual four-table snapshot.

| Data category | Preserved records |
| --- | ---: |
| Drafts | 4 |
| Practice history | 5 |
| Annotations | 2 |
| Retained article versions | 1 |

Six exact comparisons passed: export, preserving update, update restart, cancel
after confirmation, confirmed same-source restore and restore restart. Every
stored column and the local preference digest matched the stopped baseline.
The preview showed original beta.4 (5), format 1, database 2 and all four backup
and local counts in both orientations. After those complete comparisons, drafts,
history and annotations were reopened in portrait and landscape. These UI
journeys preserve immutable records, draft identity, answers, marks and appearance;
opening a draft can naturally advance its timer and scroll state.

Raw real databases, preferences, backup ZIP, device identity, UI trees and
screenshots remain in ignored local storage. The committed report contains only
provenance, aggregate counts, digests and results. P3-05 retains the formal exercised
recovery-guide scope; P3-06 retains phase acceptance.

## Independent reproduction and retention

Read the [release notes](RELEASE_NOTES.md) and [installation instructions](UPGRADE.md).
Use Python 3.12, authenticated local `gh`, JDK 17 and Android build-tools 37.0.0;
set `JAVA_HOME` and `ANDROID_HOME`. From the repository root:

```sh
python developer/tests/android/reports/p3-04/download_evidence.py --run 51607706986 --output artifacts/p3-04/recheck
python developer/tests/android/reports/p3-04/verify_evidence.py --artifacts artifacts/p3-04/recheck --run 51607706986 --lifecycle-run 51607657520 --source b9fb2717384a9f80f1ffdec8c07105a471481506 --channel stable --output artifacts/p3-04/recheck-verification.json
```

The downloader retains original ZIPs in `.downloads`, checks GitHub digests and
refuses conflicting existing files. Earlier rerun artifacts are retained under
`.downloads/history`; only the latest artifact of each name supplies the passing
matrix. The verifier independently reads raw SQLite, JSON payloads, instrumentation
logs, interruption evidence, archive bytes, kit checksums, signer and run identities.
It does not install anything or touch a connected device.

The [candidate verification](candidate-verification.json) records the earlier
complete matrix. `verify_beta=true` retains this candidate entry; `verify_stable=true`
additionally requires the committed physical report. Stable packaging rejects
missing/failed reports, wrong originals, mismatched APK identities and incomplete
physical comparisons before creating its output directory. Actions artifacts retain
at least **90 days** from their workflow creation; original ZIPs and validated
extracted evidence also have a local verification copy.
