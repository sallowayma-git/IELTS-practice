# P3-05: exercised stable recovery guide

[PR #43](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/43) delivers the
[formal English recovery guide](../../../../../apps/android/RECOVERY.md) for
[P3-05 / #36](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/36).
Fresh API 26/37 exercises use the unchanged, independently accepted original
stable **0.2.0 / version code 7** application and its original instrumentation
APK. A separate preserving exercise uses the already installed same stable APK
on HONOR ELN-W09. Submission stops at review; this report does not accept or
close the delivery or P3 phase.

The [machine-readable verification](verification.json) and
[step-to-evidence map](EVIDENCE.md) identify the source of each conclusion:
production UI, controlled fault injection, or prior independent acceptance.
Repository, Android and testing READMEs link to the guide. Application code,
public interfaces, package, signing, version, Room schema 2 and backup format 1
are unchanged. No stable distribution package is regenerated.

## Fixed original distribution

- Source main: `98b4527526d850d61867a22e5509ae286bc94513`.
- [Accepted stable run 51619978853](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853), [stable kit 17783675980](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853/artifacts/17783675980).
- Original test APK: [android-build 17781967836 from the same run](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853/artifacts/17781967836).
- Application SHA-256: `26ab6a00fa412a757309daa152bf59125a77330c7769b4d9ca86810420d7ad29`.
- Test APK SHA-256: `59e5e6f883621358b245a1d8799557bf64878ce3d6e1b6859e48b05952724f3a`.
- Both APK certificates: `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
- Guide SHA-256 during all exercises: `82001e892bb8e8f3f78a08341a1be36e213d235934da005554d3e56bc152212d`.

[Original-artifact verification](original-artifact.json) retains the raw archive
identities/digests, actual package/version/signature checks and all **14** stable
kit checksum entries. The dedicated workflow downloads these originals and
never invokes an application build.

## Fresh verification results

[Original-APK exercise run 51732131192](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51732131192) uses exercise source `6c3e44f03cc6e6955a93d2ad64c3fe2c22b4eb4d`.

| Device | Result | Scenario records | Passing JUnit executions | Observed terminations | Raw artifact |
| --- | --- | ---: | ---: | ---: | --- |
| API 26 | Passed and independently rechecked | 33 | 30 | 3 | [android-recovery-guide-26](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51732131192/artifacts/17827089976) |
| API 37 | Passed and independently rechecked | 33 | 30 | 3 | [android-recovery-guide-37.0](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51732131192/artifacts/17828805695) |

Each API contributes **33 scenario records**, including **30 completed passing
JUnit executions** and **3 separately observed process terminations**. Thus the
fresh emulator evidence contains **66 scenario records, 60 JUnit passes and 6
intentional terminations**. Terminated calls are not successful JUnit tests; each
has a separate passing restart verification. These totals describe different
units and must not be added together as a single test count.

Both receivers perform a real Downloads export, verify preview provenance and
both sets of four counts, cancel at both levels, replace different local data,
repeat the same restore and restore into a fresh installation. Stopped SQLite
comparisons check every column, raw JSON and relationship against the actual
export after replacement and independent restart. Receiving appearance remains
unchanged. Eight distinct invalid inputs are rejected with the expected message
and unchanged learning data/preferences, including actual archive, manifest and
decompressed payload byte limits.

Original tests exercise provider failures, explicit empty-backup confirmation,
stale previews, transaction rollback/retry, operation coordination and marker
cleanup warnings. Reading, uncommitted replacement and committed replacement are
terminated at observed checkpoints and independently classified after restart.
Additional synthetic operation records verify uncertain-state messages without
data replay. A test-owned staging permission denial produces the actual
post-commit temporary-file cleanup warning; restoring permissions and restarting
cleans the file while preserving the committed data.

Dark appearance and font scale **2.0** cover export controls, picker rotation,
preview and confirmation in portrait/landscape. At large text in landscape, the
confirmation body scrolls while both decision controls remain available. The
published [API 26](screenshots/api-26/) and [API 37](screenshots/api-37/)
screenshots contain synthetic fixtures only; their raw paths and SHA-256 values
are recorded in verification.json.

The API 26 raw `backup-controls-landscape.png` captures a rotation transition.
It remains in the original archive and is excluded from the published visual
examples. The original test's visible/enabled-control assertions passed; the
published stable confirmation images show both decision controls in each
orientation. No image is edited to change the observed result.

[HONOR evidence](physical/README.md) independently verifies **4 drafts, 5
attempts, 2 annotations and 1 retained article version**. A newly exported ZIP
matches the stopped database. Exact comparisons after export, cancellation,
same-source restoration and independent restart all preserve four tables and
appearance. Only afterwards are draft/history/annotation screens reopened and
inspected in both orientations. The real device receives no test APK, data
clearing, downgrade or fault injection. Raw databases, backups, identity and
screenshots remain local; only sanitized aggregates are published.

The source's [Android build job](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51732130909/job/159923782584) passes the existing build
gate. It reports **98 Python tests, 39 JVM tests without failure/skip**,
lint (**0 errors, 14 warnings**), and **12 passages / 160 questions**.
The same [Android regression run](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51732130909)
passes **219 JUnit executions across 13 device profiles**, with **6 observed
process terminations** counted separately. Downloaded archive digests, every
extracted file, raw instrumentation logs and JVM/lint XML were independently
rechecked; `verification.json` retains the per-profile totals and archive IDs.
[Project lifecycle checks](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51730468651)
pass **44 tests**; the read-only Project audit has no findings. Guide link/control
checks cover 31 existing relative links and 15 key UI labels, followed by a
final check of all 44 relative links including the completed report. The final documentation/evidence follow-up is
also subject to the [PR checks](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/43/checks).
PR-built APKs are regression outputs; they do not replace the accepted originals
used for the recovery claims above.

## Failed and superseded attempts

No failed or superseded run contributes a pass to the totals above.

- [Run 51727474644](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51727474644): API 26 stopped when a read-only snapshot file check returned ADB status 255 with empty output; API 37 stopped when a fresh picker hierarchy was unavailable. Earlier coordinates were not reused. Raw failed archives are retained. Emulator readiness and fresh observation handling were strengthened before full new runs.
- [Run 51729051419](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51729051419): API 26 completed its then-current 30-scenario exercise. API 37 rejected the receiver precondition before restore because the harness stopped immediately after a theme tap, before its asynchronous write persisted. The harness now waits for durable preference bytes without repeating the action. The final run repeats both APIs and adds three warning scenarios.
- [Run 51730301854](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51730301854): both APIs completed recovery, rejection, interruption and uncertain-state checks, then stopped before staging fault injection because the permission guard rejected Android's directory mode (`2700` on API 26). The harness now preserves four-digit modes, including setgid, and reads back their restoration.
- Other runs superseded by implementation commits remain excluded. Stable application and test APK bytes never change between attempts; the changes above affect the verification harness.

## Compatibility retained from independent acceptance

The guide's beta.3/4/5 file compatibility statements cite
[P3-04 acceptance](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/35)
and the accepted stable run: **six original-export forward paths** and **four
stable-export reverse paths** on API 26/37. They are prior evidence, not newly
executed P3-05 paths. Reverse paths use fresh original beta.4/5 receivers and do
not authorize APK downgrade. beta.3 exports but has no restore UI.

The guide explicitly limits recovery to valid supported backups. It cannot
recover deleted/overwritten data without one, repair a damaged database, access
an inaccessible device or import an oversized file. Raw maintenance snapshots
are not a user import method. A successful export can exceed current import
limits; preserve the original rather than edit, split or reconstruct its ZIP.

## Reproduction and retention

Use Python 3.12+, JDK 17, Android build-tools 37.0.0, authenticated `gh`, and an
explicitly selected disposable, rootable AOSP x86_64 API 26 or 37 emulator. Set `JAVA_HOME` and
`ANDROID_HOME`. The emulator must not already contain the preview app. The
entry point verifies qemu identity and API before installation, seeding or
uninstallation; it refuses a physical device even if its supplied serial looks
like an emulator. Never use this runner for preserving a user's installation.
The [workflow](../../../../../.github/workflows/recovery-guide.yml) retains the
exact SDK installation, AVD creation and emulator launch commands used here.

```sh
python developer/tests/android/reports/p3-04/download_evidence.py --run 51619978853 --name android-stable-kit --output artifacts/recovery-originals
python developer/tests/android/reports/p3-04/download_evidence.py --run 51619978853 --name android-build --output artifacts/recovery-originals
python developer/tests/android/verify_recovery_guide_evidence.py originals --root artifacts/recovery-originals
python developer/tests/android/run_recovery_guide_checks.py --serial emulator-5554 --apk artifacts/recovery-originals/android-stable-kit/IELTS-EVO-0.2.0.apk --test-apk artifacts/recovery-originals/android-build/outputs/apk/androidTest/debug/app-debug-androidTest.apk --build-info artifacts/recovery-originals/android-stable-kit/build-info.json --output artifacts/recovery-exercise
python developer/tests/android/verify_recovery_guide_evidence.py exercise --root artifacts/recovery-exercise
```

Use a new output directory and fresh emulator for each attempt. The original
APKs and build information are explicit inputs; changed APK bytes/signature,
missing provenance, failed/skipped tests, missing raw evidence or a changed guide
prevent a pass. The fault fixtures and private operation records are test inputs,
not instructions to modify a user's backup.

To recheck the retained synthetic output without touching a device:

```sh
python developer/tests/android/reports/p3-04/download_evidence.py --run 51732131192 --name android-recovery-guide-26 --output artifacts/recovery-recheck
python developer/tests/android/reports/p3-04/download_evidence.py --run 51732131192 --name android-recovery-guide-37.0 --output artifacts/recovery-recheck
python developer/tests/android/verify_recovery_guide_evidence.py exercise --root artifacts/recovery-recheck/android-recovery-guide-26/recovery-evidence
python developer/tests/android/verify_recovery_guide_evidence.py exercise --root artifacts/recovery-recheck/android-recovery-guide-37.0/recovery-evidence
```

The downloader retains original ZIPs and verifies GitHub's archive digest before
extraction. The dedicated **Stable recovery guide** workflow retains synthetic
raw evidence for **90 days**; original archives and extracted evidence also have
a local verification copy. Failed artifacts remain separate. Follow the
[physical preserving procedure](physical/README.md) for an authorized real
device. Merge, integrated-source checks, independent delivery acceptance and
P3-06 phase acceptance remain separate actions.
