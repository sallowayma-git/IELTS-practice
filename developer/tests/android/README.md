# Android verification

P4-05 targets **0.3.0-beta.5 / 12**, Room **7**, backup format **6**. Dispatch
`verify_statistics=true` on the exact candidate branch. The gate retains **350
existing executions in 13 configurations** and **58 dictation executions**, adds
**39 statistics layout executions** and **34 storage/recovery executions**, and
requires **24 original-APK upgrades**, **16 legacy imports** and **14 original-app
format-6 rejections** on API 26/37. The build gate requires at least **101 executed
JVM tests** with no failures or skips. P4-04's original binaries are pinned to run
`52799699705`, artifact `18261016933`; they are never rebuilt as historical inputs.
The independent `android-statistics-kit` binds the exact source, APKs, signing
identity, raw logs, database snapshots, archives and screenshots, with at least
90 days of retention. See the [metric contract](STATISTICS.md) and
[candidate and recovery guide](STATISTICS_RECOVERY.md). Physical integration
remains P4-07 scope; this delivery stops at review before separate merge and
acceptance authorization.

The following P4-04 description records its independently accepted baseline.

P4-04 targets **0.3.0-beta.4 / 11**, Room **6**, backup format **5**. Dispatch
`verify_dictation=true` to retain all **350 existing executions in 13
configurations** and add **58 dictation executions** on API 26/37. The additional
gate covers real offline eSpeak speech and replay, focus/noisy/background
interruptions, normal and 200% dark layouts, multi-round persistence, thirteen
categories, eight dictation process checkpoints and six additional restore
interruptions. Interrupted tests are observed and killed, never counted as
passing JUnit tests. The matrix requires **22 original-APK upgrades**, **14
legacy imports**, and **12 original-app format-5 rejections**. The
`android-dictation-kit` artifact contains the exact verified APK, provenance,
independent verification, recovery guide and checksums, retained for 90 days.
See [DICTATION.md](DICTATION.md) and [DICTATION_RECOVERY.md](DICTATION_RECOVERY.md).

The following P4-03 description records its independently accepted baseline.

P4-03 targets **0.3.0-beta.3 / 10**, Room **5**, backup format **4**. Dispatch
`verify_vocabulary=true` for **350 device executions over the existing 13
configurations**, retaining the 309 established executions and adding offline
dictionary, vocabulary, eleven-category recovery and UI coverage. The gate
requires six observed restore interruptions with raw database snapshots, two
vocabulary process restarts, **20 original-APK upgrades**, **12 legacy imports**
and **10 original-app format-4 rejections**. The independent
`android-vocabulary-evidence` artifact binds the exact source, APKs, signatures,
dictionary inventory, raw logs, screenshots, databases and archives. Retention
is 90 days. See [VOCABULARY.md](VOCABULARY.md) and the
[upgrade and recovery guide](../../../apps/android/VOCABULARY_RECOVERY.md).

The following P4-02 description records its independently accepted baseline.

P4-02 targets **0.3.0-beta.2 / 9**, Room **4**, backup format **3**. Dispatch
`verify_mistakes=true` for the complete persistent-review gate: **309 device
executions over 13 configurations**, six observed restore interruptions, two
review process restarts, **18 original-APK upgrades**, ten actual legacy file
imports and eight original-app format-3 rejections. Raw evidence and the
independent `android-mistake-review-evidence` report are retained for 90 days.
See [MISTAKE_REVIEW.md](MISTAKE_REVIEW.md) for behavior, persistence and evidence
requirements. Physical integration remains P4-07 scope.

The following P4-01 description records its independently accepted baseline.

P4-01 targets **0.3.0-beta.1 / 8**, Room **3**, backup format **2**. Dispatch
`verify_sets=true` for the complete reading-set candidate gate: **260 device
executions**, the six existing observed restore interruptions, two additional
set process restarts, **sixteen original-APK upgrades**, eight actual format-1
export/import paths and six actual format-2 rejection paths in original apps.
The gate retains every previous device profile and adds set-specific keyboard,
rotation, dark-theme and 200% font checks. No real device is operated for P4-01.
See [READING_SETS.md](READING_SETS.md) for the fixed inventory and invariants.

The following release descriptions are historical accepted baselines.

The [stable recovery guide](../../../apps/android/RECOVERY.md) and
[P3-05 exercise report](reports/p3-05/README.md) document recovery against the
accepted original stable artifact, with fresh emulator and preserving device evidence.

P3-04 delivers internal stable **0.2.0 / 7**. That gate retained **219
device executions** and six observed process interruptions, expands to **fourteen
original-APK upgrades**, and requires **six forward and four reverse backup file
paths** on API 26/37. Accepted original beta.5 is pinned to main
`e0ee89f414da7f997df31be815f1035c7d4277ea`, run `51591224040`, artifact `17768914389`.
The reverse runner accepts `--receiver-baseline p3-beta4|p3-beta5` and uses fresh
original installations. All original archive and database comparisons remain.

Dispatch `verify_beta=true` for the complete candidate matrix. Dispatch
`verify_stable=true` after committing sanitized physical evidence to additionally
require the exact-APK HONOR gate and produce `android-stable-kit`. The packager's
`--channel stable --physical-report PATH` rejects missing, failed or mismatched
upgrade, cancel, restore, restart and both-orientation evidence. Its candidate
mode remains available without claiming stable acceptance. Packaging copies the
tested APK and checksums every distributed entry; all evidence is retained for
at least 90 days. See the [P3-04 report](reports/p3-04/README.md).

The following P3-03/P3-02 descriptions record the preceding delivery baselines.

P3-03 adds internal beta.5 (code 6), the accepted original beta.4 baseline and
two additional migration tests per API. The current gate requires **219 device
executions**, six separately observed process interruptions, **twelve original-APK
upgrades**, and **two reverse file-compatibility paths**. Every upgrade exports its
actual migrated data, observes an empty replacement, imports the original bytes,
and compares all columns again after restart. Original beta.3/beta.4 applications
export real documents restored in beta.5. Separate fresh emulators run original
beta.4 and its original test provider to restore an actual beta.5 export through
the UI; archive bytes and source/restored/restarted databases are independently
compared. The current required baseline suite has 65 tests / 76 executions per
API. Historical counts below describe P3-02 and earlier deliveries.

The opt-in `verify_beta` workflow pins originals in `upgrade-baselines.json` and
runs `run_upgrade_checks.py` plus the two-stage
`run_backup_compatibility_checks.py export|restore` runner. Both require an
explicit disposable emulator and reject contaminated installations. The reverse
receiver starts with a fresh AVD and original beta.4, never an APK downgrade or a
replacement test APK. `create_beta_kit.py --compatibility-reports` requires both
API reports in addition to every exact-build upgrade and device report. Synthetic
archives and original artifacts are retained with the evidence for 90 days.
Physical HONOR testing is outside P3-03 and belongs to stable-artifact delivery.

P3-02 implements the [version-1 backup contract](BACKUP_FORMAT.md) for preview and
complete restoration. The JVM gate requires 39 tests, including bounded import,
fixed P3-01 fixtures and write coordination. Device coverage adds five restore
repository tests, seven restore-state tests and three real picker/confirmation UI tests.
The test-only DocumentsProvider exercises provider failures and is packaged only
in the instrumentation APK. Every profile checks export and restore controls with
rotation, dark appearance and enlarged text. The complete matrix requires **215
device executions** plus six intentionally interrupted processes (not JUnit passes).
Trusted beta.4 verification retains the four earlier original-APK baselines and adds
accepted beta.3, for **ten API/baseline paths**. Its original distributed APK/test APK
exports a real document before upgrade; the candidate selects, previews, restores
and verifies that document after restart. Historical APKs are never rebuilt.
`verify_backup.py FILE.zip` independently verifies a saved archive and prints only
aggregate metadata, never learning-data contents. P3-02 results belong in its own
report directory; older reports retain their original version and test counts.

Content checks require only Python's standard library. Kotlin unit and Android instrumented sources live here and are attached to the app module through Gradle source sets.

```sh
python developer/tests/android/convert_reading.py --check
python -m unittest discover -s developer/tests/android -p 'test_*.py' -v
cd apps/android
./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug :app:assembleDebugAndroidTest
```

`run_device_checks.py` requires an explicitly selected, disposable emulator. It installs the two Debug APKs, disables device networking, runs the main UI journey and Room tests, then seeds a draft, an immutable attempt and versioned annotations in one instrumentation process and verifies them after force-stop and a same-certificate `install -r` reinstall. It disables window/transition animations; annotation evidence also waits for the requested panel and actual editor orientation before capture. UI tests clear the preview database. Never run these checks against personal data.

```sh
python developer/tests/android/run_device_checks.py --serial emulator-5554 --apk apps/android/app/build/outputs/apk/debug/app-debug.apk --test-apk apps/android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk --output artifacts/api-26
```

Run the same command on API 37. Use an AOSP `default;x86_64` image with a Pixel 6 hardware profile, a 1080 x 2400 screen and 420 dpi. The runner requires root on this disposable emulator to disable all non-loopback network interfaces, and checks that no default route remains. For enlarged text, add `--large-font-only` (200% font scale). For a wide window, configure a 1600 x 1200 screen at 160 dpi and use `--tablet-only`. Outputs include individual logs, a machine-readable device report and screenshots. Do not run the persistence `seed` and `verify` tests as an unordered class suite: the runner deliberately invokes them in separate processes in the required order.

The GitHub Actions Android workflow runs content checks, JVM tests, Lint and both APK builds, then runs API 26/API 37 device jobs, a 200% font case and a wide-window case. Build-report verification requires at least 39 executed JVM tests and rejects absent reports or skipped/failed unit tests. APKs, test reports and screenshots are uploaded as artifacts. Acceptance results and artifact hashes are recorded after the corresponding checks finish.

The main device suite requires 63 tests per API: the previous 48 plus 15 restore tests. Five separate invocations verify existing persistence journeys. Six more seed/restart invocations surround the three observed restore interruptions per API. The runner verifies a checkpoint, force-stops the live app, records the terminated instrumentation separately and requires a fresh process to compare every column and classify the operation marker. The transaction checkpoint nests the production replacement inside an uncommitted Room transaction; post-commit termination retains the journal. Each API baseline totals 74 passing tests. API 37 font and tablet profiles each run five tests: **158 baseline executions in total**. Disposal checks hold a cancelled read/export in cleanup and prove that a different ViewModel cannot release its ownership or start another operation before cleanup completes.

P2-04 adds a `phone` adaptation profile on API 26 and six API 37 profiles: `phone`, `compact`,
`compact-large-font`, `tablet`, `tablet-large-font`, and `boundary`. Each executes
two reading journeys, one annotation-editor journey and the history-management journey; `boundary` also exercises
actual single/dual-pane transitions. P2-07 adds `physical-tablet` and
`physical-tablet-large-font` at the HONOR tablet's native 1200 x 2000 pixels and
280 dpi, using a Pixel C AVD to avoid a phone cutout reducing the landscape width.
Both run the four adaptation journeys plus the pane-transition case,
asserting the effective landscape window, simultaneous panes despite less than
480 dp of remaining reading height, retained scroll positions and focused input.
The complete matrix executes **215 tests** (158 baseline plus 57 adaptation
executions). Each adaptation profile also checks export and restore controls. Font scale, physical rotation,
keyboard visibility, retained input and question targets are asserted; native
annotation editors run in both orientations and light/dark appearance.

```sh
python developer/tests/android/run_device_checks.py --serial emulator-5554 --apk apps/android/app/build/outputs/apk/debug/app-debug.apk --test-apk apps/android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk --output artifacts/adaptation-compact --adaptation-profile compact-large-font
```

Use a fresh output directory for each invocation. The runner rejects missing,
failed, ignored or assumption-skipped tests and requires the exact completion
count. It restores the original font, rotation, keyboard, animation, screen,
density and networking configuration in cleanup, even after a test timeout.
The report records cleanup failures. CI supplies `--build-info` and checks both
APK hashes against the build's source commit, workflow URL and certificate
metadata. The build artifact includes `reports/build-info.json`.
Trusted manual branch runs also upload `android-tablet-kit`, containing only the
application APK, provenance, standalone collector, instructions and pending
manual-results template, plus a `SHA256SUMS` manifest.

Physical tablets use the independent, non-instrumented
[P2-04 manual acceptance kit](reports/p2-04/MANUAL_TABLET.md) and
`collect_physical_evidence.py`. That tool verifies the installed APK before
collecting evidence and retains separate collection/manual-acceptance statuses.
It never clears application data, changes device settings or invokes root. Only
the explicitly selected startup measurement stops/restarts the preview; the
operator must save input first. Simulator results do not populate manual results.

The clock cases suspend a save across foreground changes and verify pane switches, question jumps, save failures, manual pauses, completion in the background, and terminal navigation/submission. They assert exact saved/submitted durations using an injected monotonic time source. Practice UI flows include all 160 scored slots, history detail reopening, exact question jumps, rotation and scroll restoration, dark appearance, real soft-keyboard entry, stable catalog totals, table row context, reusable choices, paragraph headings and three-choice limits.

Annotation checks cover real native long presses, selection-handle drags and system menu actions, list location, history/practice sharing, editing, confirmed deletion, retained unsaved input across recreation and completed rotation, archived snapshots, failed writes and deduplicated retries. The migration test creates a database from exported schema 1, compares every original draft and attempt column after the real 1-to-2 migration, then exercises annotations. The test APK includes both exported schemas; neither schema fixture is shipped in the application APK. The [P2-03 verification report](reports/p2-03/README.md) records source, CI logs, inspected screenshots and artifact hashes.

The frozen `fixtures/phase1-pack.json` is included only in the test APK and JVM resources. Content replacement tests verify that old drafts retain their saved text and answer key, history is not regraded, and new drafts use revised content. Separate-process tests seed this old fixture before reinstall and verify it with the twelve-passage catalog. The [coverage matrix](COVERAGE.md) records the agreed scope; `p2-scoring-cases.json` provides independent expected scoring results for every addition.

Emulator preparation waits for ADB before and after requesting root, then verifies shell UID 0. Only preparation transport disconnects and timeouts are retried, at most three attempts with a 30-second command timeout. Each attempt retains its own log and outcome in the device report. Root permission failures stop immediately; application tests are never retried. Python regression tests cover the observed root-connection closure, reconnection after restart, exhausted retries, timeouts and insufficient privileges.

After applying screen and font settings, a window preflight opens the application
and requires eight seconds of continuous foreground focus within a 30-second
observation window. It records each focus dump. If a system error dialog names
the resolved AOSP launcher, it records the launcher ANR and may stop that launcher
once before restarting the focus check. Application, instrumentation, System UI,
unknown-process and repeated launcher errors fail preparation. The guard verifies
that the target is an emulator. After readiness succeeds, the runner stops the
warm-up Activity before instrumentation, so its production ViewModels cannot
race tests that replace `Dispatchers.Main`. The preflight never
retries tests or changes their assertions and required counts. This addresses the
Quickstep dialogs captured in the P2-07 integrated runs
[50807682093](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50807682093)
and [50809652745](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50809652745).

The accepted Phase 1 build and its complete evidence are recorded in [the acceptance report](reports/phase-1/README.md).

P2-08 extends opt-in `verify_beta` manual CI to six upgrades of original distributed
P1/P2-04/P2-05 APKs on API 26/37. `run_upgrade_checks.py` uses fresh emulators and the old
APK's own seed, compares all business fields before UI navigation, and reopens data
with dedicated non-clearing instrumentation. `create_beta_kit.py` requires all
the original six upgrade reports and the then-required 131 device executions before packaging.
Build provenance now includes actual manifest versions/SDKs, both APK certificates
and exact packaged assets. Physical-tablet upgrades use separate preserving ADB
tools with local-only raw snapshots. See [P2-08 instructions](reports/p2-08/UPGRADE.md).
The [P2-08 candidate report](reports/p2-08/README.md) binds the executed matrix,
original-APK upgrade evidence and preserving physical checks to tested artifacts.

History tests cover atomic multi-batch rollback, idempotent deletion, unchanged
drafts/other attempts/versioned annotations, failure/retry and deferred Flow updates.
UI checks exercise single and multi-selection, all off-screen records, cancel,
recreation/rotation, counts, empty state and access to notes on a deleted attempt's
older passage. The baseline runs four repository, four ViewModel and four UI tests,
plus three separately invoked deletion-persistence stages. All non-baseline
profiles also execute the dark history-management journey at their configured size
and font scale. The required count includes each execution, never a skipped test.
