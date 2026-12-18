# Android verification

Content checks require only Python's standard library. Kotlin unit and Android instrumented sources live here and are attached to the app module through Gradle source sets.

```sh
python developer/tests/android/convert_reading.py --check
python -m unittest discover -s developer/tests/android -p 'test_*.py' -v
cd apps/android
./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug :app:assembleDebugAndroidTest
```

`run_device_checks.py` requires an explicitly selected, disposable emulator. It installs the two Debug APKs, disables device networking, runs the main UI journey and Room tests, then seeds a draft in one instrumentation process and verifies it after force-stop and an `install -r` upgrade. UI tests clear the preview database. Never run these checks against personal data.

```sh
python developer/tests/android/run_device_checks.py --serial emulator-5554 --apk apps/android/app/build/outputs/apk/debug/app-debug.apk --test-apk apps/android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk --output artifacts/api-26
```

Run the same command on API 37. For a wide window, configure a 1600 x 1200 screen at 160 dpi and use `--tablet-only`. Outputs include individual logs, a machine-readable device report and screenshots. Do not run the persistence `seed` and `verify` tests as an unordered class suite: the runner deliberately invokes them in separate processes in the required order.

The GitHub Actions Android workflow runs content checks, JVM tests, Lint and both APK builds, then runs API 26/API 37 device jobs and a wide-window case. APKs, test reports and screenshots are uploaded as artifacts. Acceptance results and artifact hashes are recorded after the corresponding checks finish.
