# P3-05: exercised stable recovery guide

The [formal guide](../../../../../apps/android/RECOVERY.md) documents the
independently accepted original stable **0.2.0 / code 7**, source
`98b4527526d850d61867a22e5509ae286bc94513`, from
[run 51619978853](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853).
The application and original instrumentation APKs are reused without rebuilding.

## Review preparation

Fresh API 26/37 exercises and preserving HONOR evidence are being collected for
this draft. This report does not yet claim completion or delivery acceptance.
The final report will map guide steps to raw evidence, distinguish controlled
failures from user-interface actions and reference prior cross-version acceptance.

## Reproduction

Use Python 3.12+, JDK 17, Android build-tools 37.0.0, an authenticated `gh`, and
an explicitly selected disposable API 26 or 37 emulator. The emulator must not
already contain the preview app. Never use the clearing/seeding runner on a
physical device.

```sh
python developer/tests/android/reports/p3-04/download_evidence.py --run 51619978853 --name android-stable-kit --output artifacts/recovery-originals
python developer/tests/android/reports/p3-04/download_evidence.py --run 51619978853 --name android-build --output artifacts/recovery-originals
python developer/tests/android/verify_recovery_guide_evidence.py originals --root artifacts/recovery-originals
python developer/tests/android/run_recovery_guide_checks.py --serial emulator-5554 --apk artifacts/recovery-originals/android-stable-kit/IELTS-EVO-0.2.0.apk --test-apk artifacts/recovery-originals/android-build/outputs/apk/androidTest/debug/app-debug-androidTest.apk --build-info artifacts/recovery-originals/android-stable-kit/build-info.json --output artifacts/recovery-exercise
python developer/tests/android/verify_recovery_guide_evidence.py exercise --root artifacts/recovery-exercise
```

Use a new output directory per attempt. The dedicated **Stable recovery guide**
workflow performs these checks and retains synthetic raw evidence for 90 days.
Physical-device data, backups, identities and screenshots remain private.
Submission stops at review; merge and independent integrated acceptance require
separate authorization. P3-06 retains phase acceptance.
