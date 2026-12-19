# Android verification

Content checks require only Python's standard library. Kotlin unit and Android instrumented sources live here and are attached to the app module through Gradle source sets.

```sh
python developer/tests/android/convert_reading.py --check
python -m unittest discover -s developer/tests/android -p 'test_*.py' -v
cd apps/android
./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug :app:assembleDebugAndroidTest
```

`run_device_checks.py` requires an explicitly selected, disposable emulator. It installs the two Debug APKs, disables device networking, runs the main UI journey and Room tests, then seeds a draft and an immutable attempt in one instrumentation process and verifies both after force-stop and an `install -r` upgrade. It disables window/transition animations so screenshots capture settled layouts. UI tests clear the preview database. Never run these checks against personal data.

```sh
python developer/tests/android/run_device_checks.py --serial emulator-5554 --apk apps/android/app/build/outputs/apk/debug/app-debug.apk --test-apk apps/android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk --output artifacts/api-26
```

Run the same command on API 37. Use an AOSP `default;x86_64` image with a Pixel 6 hardware profile, a 1080 x 2400 screen and 420 dpi. The runner requires root on this disposable emulator to disable all non-loopback network interfaces, and checks that no default route remains. For enlarged text, add `--large-font-only` (200% font scale). For a wide window, configure a 1600 x 1200 screen at 160 dpi and use `--tablet-only`. Outputs include individual logs, a machine-readable device report and screenshots. Do not run the persistence `seed` and `verify` tests as an unordered class suite: the runner deliberately invokes them in separate processes in the required order.

The GitHub Actions Android workflow runs content checks, JVM tests, Lint and both APK builds, then runs API 26/API 37 device jobs, a 200% font case and a wide-window case. Build-report verification rejects absent JUnit reports and skipped or failed unit tests. APKs, test reports and screenshots are uploaded as artifacts. Acceptance results and artifact hashes are recorded after the corresponding checks finish.

The main device suite executes eighteen tests per API: four Room cases, one simulated persistence failure/retry case, six deterministic ViewModel clock cases, and seven UI flows. The clock cases suspend a save across foreground changes and verify pane switches, question jumps, save failures, manual pauses, completion in the background, and terminal navigation/submission. They assert exact saved/submitted durations using an injected monotonic time source. The UI flows include all 160 scored slots, history detail reopening, exact question jumps, screen rotation and scroll restoration, dark appearance, real soft-keyboard entry, stable catalog totals, table row context, reusable choices, paragraph headings and three-choice limits. Two additional invocations verify process/reinstall persistence per API; the font and tablet cases each execute one test on API 37, including native table cards (42 instrumentation executions in total).

The frozen `fixtures/phase1-pack.json` is included only in the test APK and JVM resources. Content replacement tests verify that old drafts retain their saved text and answer key, history is not regraded, and new drafts use revised content. Separate-process tests seed this old fixture before reinstall and verify it with the twelve-passage catalog. The [coverage matrix](COVERAGE.md) records the agreed scope; `p2-scoring-cases.json` provides independent expected scoring results for every addition.

Emulator preparation waits for ADB before and after requesting root, then verifies shell UID 0. Only preparation transport disconnects and timeouts are retried, at most three attempts with a 30-second command timeout. Each attempt retains its own log and outcome in the device report. Root permission failures stop immediately; application tests are never retried. Python regression tests cover the observed root-connection closure, reconnection after restart, exhausted retries, timeouts and insufficient privileges.

The accepted Phase 1 build and its complete evidence are recorded in [the acceptance report](reports/phase-1/README.md).
