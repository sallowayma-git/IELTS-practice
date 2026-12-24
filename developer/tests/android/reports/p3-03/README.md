# P3-03: migration and bidirectional backup verification

This report accompanies [PR #41](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/41)
for [P3-03 / #34](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/34).
The internal candidate is **0.2.0-beta.5 (version code 6)**, package
`org.ielts.evo.android.debug`, Room schema 2 and backup format 1.
The delivery ends at review submission. Merge, fresh-main verification,
Source-to-Base publication verification and independent acceptance remain separate.
Physical HONOR validation belongs to stable-artifact delivery; no physical-device
acceptance is claimed here.

## Exact candidate and provenance

- Accepted starting main: `1a73ea4e3dcfa30a7e9ecee82c191f644eb5a01b`.
- Tested candidate source: `5d59f837da4dd171476ef72d476745aa86f656d1`.
- Trusted workflow: [run 51582186956](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51582186956), attempt 1.
- Lifecycle checks: [run 51582118681](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51582118681).
- Application APK SHA-256: `25eba406599fe3398050a88d55046bf86e1961c4ddbcf7046a824ec3a23d1e6f`.
- Instrumentation APK SHA-256: `3d9d9d138873623219722a178d4fce48b02322517a860fa77a11d3832c11a0c7`.
- Authorized preview certificate SHA-256, both APKs: `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
- Reading pack SHA-256: `81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef`.

The kit reuses the tested application APK without rebuilding it. PR workflows
use an ephemeral signer and do not supply the preserving-upgrade distribution.
The final evidence follow-up changes reports only; the candidate application's
source, instrumented tests, executors and workflow remain fixed.

All **27 trusted workflow jobs passed**. The [verified beta kit, artifact
17767443543](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51582186956/artifacts/17767443543)
contains that exact APK and its validation manifest. The candidate's ordinary
[PR workflow](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51582118531)
also passed. Independent checks of the downloaded raw artifacts passed all
requirements below; the result is recorded in `verification.json`.

## Required verification matrix

| Check | Required coverage |
| --- | --- |
| Reading conversion | 12 passages / 160 questions |
| Android Python | 80 tests |
| Project lifecycle | 44 tests |
| JVM | 39 tests, zero failures/errors/skips |
| Lint | Zero errors; 14 existing warnings |
| Devices | 219 passing JUnit executions across 13 report profiles / 11 jobs |
| Restore interruptions | Six observed process terminations, each followed by an independent restart check |
| Original APK upgrades | Six original baselines × API 26/37 = 12 paths |
| Upgraded-data backup roundtrips | 12 export / empty replacement / production import / restore / restart paths |
| Forward backup files | Original beta.3 and beta.4 → beta.5, each on API 26/37 |
| Reverse backup files | beta.5 → unchanged original beta.4, each on API 26/37 |

The two new migration tests run on both APIs, increasing the previous device
gate from 215 to 219. They validate empty schema-1 databases and multiple records
with preserved raw JSON whitespace, Unicode answers, nondefault revisions and
timestamps. Room validates the exported schema, and migrated annotation tables
must enforce unique anchors and version references. The six intentional
interruptions are recorded separately and are never counted as JUnit passes.

## Original applications and actual data

The [baseline registry](../../upgrade-baselines.json) retains P1, P2-04, P2-05,
beta.2 and beta.3 and adds independently accepted beta.4 from source
`1a73ea4e3dcfa30a7e9ecee82c191f644eb5a01b`, run `51561434956`, artifact
`17756199757`. Original archive, application and test APK hashes are pinned;
historical APKs are downloaded and verified, never rebuilt.

Original applications and their original test APKs create the upgrade data.
Before opening the reading UI, the candidate is checked against stopped-app
SQLite snapshots, including WAL, then checked again in a separate process.
Each actual upgraded dataset is exported and compared against its database,
replaced with an observed empty state through production restore, imported and
restored through production code, and compared after another process restart.
Every existing business column and the local appearance preferences are checked.

The forward paths export actual files in original beta.3/beta.4 before upgrading.
The reverse paths export in beta.5, start a separate fresh emulator, and install
only the pinned original beta.4 application and test APK. An external UI driver
uses that original test provider and the system picker to select the unchanged
file, verify source metadata and all four counts, cancel without changing data,
confirm replacement, and restart. No receiver APK downgrade or replacement
instrumentation APK is used. Receiver appearance preferences remain local.

Cross-version files use the frozen synthetic fixture, including score snapshots,
Unicode anchors, original JSON strings, revisions, timestamps and a retained
article version without annotations. The independent checker rereads SQLite,
compares export payloads to source/restored/restarted databases, checks raw
transferred bytes, reparses instrumentation logs, verifies kit manifests and
checks exact build/run/signing identities. The machine-readable result is
[verification.json](verification.json); [verify_evidence.py](verify_evidence.py)
contains the reproducible checks.

## Harness corrections and evidence preservation

The first complete matrix, [run 51578462635](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51578462635),
passed 219 device executions and all twelve upgrades, but reverse-file readback
detected that the `exec-in` transfer had returned without creating the receiver
file. Commit `41adab3` uses a no-PTY shell session with remote completion and exit
status while retaining exact byte readback. The next run passed API 26 reverse
compatibility and exposed two same-name provider headings when API 37 reopened
DocumentsUI. Commit `5d59f83` selects the navigation drawer entry by resource ID
and adds a regression test for that hierarchy. These are test-executor fixes;
the application and instrumentation APK bytes remain identical across them.
The superseded run was cancelled when the final full validation started.

Missing, duplicate, failed, skipped or mismatched reports prevent beta packaging.
The archives retain logs, synthetic backup ZIPs, original baseline archives and
stopped-app databases. Retention is configured for 90 days; GitHub's exact
creation/expiry timestamps are recorded in the verification result. Preserve a
local verified copy for longer-term reproducibility.

## Reproduction

Use this report's revision with Python 3.12+, authenticated local `gh`, JDK 17,
and Android Build Tools 37.0.0. Set `ANDROID_HOME` and `JAVA_HOME` to those tools.
Download to a fresh directory so evidence from different runs cannot mix:

```sh
gh run download 51582186956 --repo k-undurkhaan-2/EVO-in-Android --dir artifacts/p3-03/reproduction
python developer/tests/android/reports/p3-03/verify_evidence.py --artifacts artifacts/p3-03/reproduction --run 51582186956 --lifecycle-run 51582118681 --source 5d59f837da4dd171476ef72d476745aa86f656d1 --output artifacts/p3-03/reproduction-check.json
```

To rerun the emulator acceptance itself, dispatch `android.yml` on the candidate
source with `verify_beta=true`. The workflow provisions fresh disposable AVDs,
validates the original artifact identities, runs the complete matrix, and only
then packages the tested APK. All seeding, clearing and replacement executors
are restricted to explicitly selected emulators. See [RELEASE_NOTES.md](RELEASE_NOTES.md)
and [UPGRADE.md](UPGRADE.md) for the internal candidate's instructions; the formal
stable recovery guide remains P3-05 scope.
