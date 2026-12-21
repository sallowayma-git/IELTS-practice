# Reproduce the P2-05 compatible upgrade

Use Python 3.12+, JDK 17, platform-tools and Build Tools 37.0.0. Set `ANDROID_HOME`
and `JAVA_HOME`. Keep all kit files together. Verify `SHA256SUMS` before use.

## Physical HONOR tablet

The physical runner requires the original P2-04 application bytes, not merely
version code 1. It verifies the selected serial, installed APK hash and certificate.
It preserves existing data and runs no instrumentation. Missing sample categories
must be added through the normal app UI before preparing a fresh session.

1. Save every input, close annotation editors and return to the library. Run
   `adb devices -l` and select the intended tablet explicitly.
2. Run these commands, replacing `SERIAL` and the local output directory:

```sh
python collect_upgrade_evidence.py prepare --serial SERIAL --apk IELTS-EVO-0.2.0-beta.1.apk --build-info build-info.json --output private-upgrade --saved-input-confirmed
python collect_upgrade_evidence.py install --serial SERIAL --apk IELTS-EVO-0.2.0-beta.1.apk --build-info build-info.json --output private-upgrade --saved-input-confirmed
python collect_upgrade_evidence.py verify --serial SERIAL --apk IELTS-EVO-0.2.0-beta.1.apk --build-info build-info.json --output private-upgrade
python verify_physical_upgrade_ui.py --serial SERIAL --session private-upgrade
```

Preparation preserves the stopped application's database, WAL and display settings.
Installation rechecks that data has not changed and uses `adb install -r`. Verification
opens the app twice and compares all stored fields before any UI practice journey.
Android documents `-r` as retaining existing application data in its
[ADB installation reference](https://developer.android.com/tools/adb#pm).
The version code increases from 1 to 2, following the
[Android versioning rules](https://developer.android.com/studio/publish/versioning).
The UI helper uses observed hierarchy bounds, reopens data in both orientations and
restores rotation settings. It stops on missing/ambiguous controls; manual completion
then remains pending rather than counted as passed. A repeat UI attempt needs a new
`--evidence-name ui-retry` directory. Do not rerun completed install stages.

Raw database snapshots and UI logs can contain private content. Keep the output
outside tracked reports (in this repository, use `artifacts/p2-05/`). Publish only
reviewed screenshots and summaries without the device serial or personal data.
This is an evidence snapshot, not a product backup/restore feature. Never downgrade,
uninstall or clear data to recover from a verification failure.

## Disposable emulators and CI

Run Android manually on the trusted task branch with `verify_beta=true`:

```sh
gh workflow run android.yml --ref phase2/beta-upgrade -f verify_beta=true
```

Each API 26/37 and P1/P2-04 combination gets a fresh emulator. The registry
`developer/tests/android/upgrade-baselines.json` pins full source SHAs, run and
artifact IDs, archive hashes and both APK hashes. `download_upgrade_baseline.py`
uses gh to retrieve those exact bytes and verifies their certificates. Expired or
mismatched artifacts fail this opt-in verification; ordinary PR CI remains available.

The runner installs the old application and its matching original test APK, calls
the old persistence seed, captures a complete database snapshot, updates both APKs,
then invokes `UpgradeVerificationTest` twice in separate processes and `UpgradeUiTest`.
It never calls the regular clearing tests on the seeded upgrade state. The first two
comparisons require exact business-table equality; later UI navigation may update
timer and scroll state but must preserve answers, history and annotation records.

`android-upgrade-*` contains machine reports, synthetic database snapshots, logs and
screenshots. `android-beta-kit` is gated on all required build/device/upgrade jobs and
independently validates the downloaded report set. It contains the exact application
APK, without a test APK or private signing material.

Merge requires separate authorization. After merge, run the same opt-in verification
on main and check original-commit publication. Reuse physical evidence only when the
main APK exactly matches the tested bytes; otherwise document and verify the actual
forward upgrade chain. Close issue #10 only after independent acceptance evidence.
