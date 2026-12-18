# Phase 1 acceptance report

**Result: PASS.** The offline reading MVP completed automated acceptance on API 26 and API 37, including the wide-window and 200% font profiles. Screenshots were inspected after the checks completed.

- Tested source commit: `d823249abd136231cc89224feebe14288b76cb97` on `codex/android-phase-1`.
- Successful workflow: [Android run 50356874513](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50356874513).
- Acceptance date: 2026-12-19 Asia/Shanghai (2026-12-18 UTC in CI logs).
- Upstream baseline: `ca4f15bd497aa5deb17316b5e580ffe456582a87` from `sallowayma-git/IELTS-practice`.
- Documentation and evidence are committed after the tested implementation; the APK remains tied to the source commit above.

## Delivered application

The app uses Kotlin, Jetpack Compose/Material 3, Room and DataStore. It includes title search and P1/P2/P3 filters, all native question controls for the curated pack, saved drafts, question jumps and marks, a pauseable foreground timer, submission confirmation, grading, answer explanations and immutable local history. Phones switch between passage and questions; sufficiently wide and tall windows display both panes. All content is bundled and the manifest declares no Internet permission.

| Property | Accepted value |
| --- | --- |
| Version | `0.1.0-preview` (version code 1) |
| Application ID | `org.ielts.evo.android.debug` |
| Minimum / compile / target API | 26 / 37 / 37 |
| APK filename | `IELTS-EVO-0.1.0-preview.apk` |
| APK size | 12,740,693 bytes |
| APK SHA-256 | `df444981a30241eaeffd2ae134d31526816fae4e945cd61605c1545dfa6ef4db` |
| Certificate SHA-256 | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |
| Reading pack SHA-256 | `b78fbb13af1512baeb655dae52213c8bd41e9b5da40d7878e70a67966bf36255` |
| Room schema | 1, exported and checked into source control |

The APK signature was verified with Build Tools 37.0.0 `apksigner`; `aapt2` confirmed the application ID, SDK levels and absence of an Internet permission. The reading pack inside the APK was compared byte-for-byte with the checked-in conversion output. The authorized persistent internal Debug key is restored from the repository Actions secret `ANDROID_PREVIEW_KEYSTORE` for trusted branch/manual builds. PR builds use a separate ephemeral Debug key. This preview is not a store release.

The APK and complete CI reports can be downloaded from the workflow's `android-build` artifact; device artifacts are `android-device-26` and `android-device-37.0`. The local delivery bundle also includes the named APK, `SHA256SUMS`, public build metadata, this report and screenshots. No private signing material is part of the delivery bundle or source tree.

## Executed checks

| Check | Result | Evidence |
| --- | --- | --- |
| Pinned content conversion and integrity | 5 tests passed; 6 passages, 80 scored slots, 80 explanations | [Build check log](logs/build-checks.txt), [content/source hashes](content-summary.json) |
| Kotlin scoring and practice clock | 9 tests passed; 0 failed, errored or skipped | [Scoring JUnit XML](junit/TEST-org.ielts.evo.android.ReadingScorerTest.xml), [clock JUnit XML](junit/TEST-org.ielts.evo.android.PracticeClockTest.xml) |
| Android Lint | 0 errors; 9 version-update warnings | [Lint XML](lint-results-debug.xml) |
| Debug app and instrumented APK build | Passed | Successful workflow and `android-build` artifact |
| API 26 phone | 8 main tests + 1 persistence seed + 1 persistence verification passed | [Device evidence](device-checks.json), [main log](logs/api-26-phone-repository-and-ui.txt) |
| API 37 phone | 8 main tests + 1 persistence seed + 1 persistence verification passed | [Device evidence](device-checks.json), [main log](logs/api-37-phone-repository-and-ui.txt) |
| API 37, 200% font | 1 test passed | [Font log](logs/api-37-large-font-large-font-flow.txt) |
| API 37, tablet-sized window | 1 test passed; both panes visible | [Tablet log](logs/api-37-tablet-tablet-flow.txt) |

There are 22 instrumented test executions across the four device profiles, in addition to 5 Python and 9 JVM tests. CI explicitly rejects missing or skipped unit-test reports and checks expected instrumentation counts. The remaining Lint warnings only recommend newer dependency/plugin versions; pinned versions are retained for this accepted baseline.

## Acceptance coverage

**Content and grading.** Both phone environments answer all 80 slots through native text, radio, dialog and shared-selection controls and submit each of the six passages for full marks. Content checks verify source ordering, IDs, display numbers, answers, explanation mappings, completion gaps and valid emphasis spans. Unknown markup fails conversion. Literal scoring fixtures cover normalization and judgment aliases; Kotlin cases cover all-correct, all-blank, partial credit, selection order, duplicate selections, alternatives and weighted answers. The shared-choice comparison preserves upstream slot alignment and partial credit. Single-passage scores are not converted to IELTS Bands.

**Persistence and review.** UI acceptance verifies the saved indicator, marks, exact question jumps, scroll restoration through activity recreation, landscape/portrait orientation changes, leaving/reopening a draft, submission and opening history detail. Room checks cover stale writes, database reopening, simultaneous/repeated submission, rollback on invalid answers and immutable content snapshots. A simulated save failure keeps current input, does not claim a completed save, blocks leaving and succeeds after retry. Separate instrumentation processes seed a draft and an attempt, force-stop the app, perform `adb install -r` and verify both the draft fields and the entire original attempt snapshot. Repeated repository initialization preserves those records.

**Offline and layout.** Each profile runs with airplane mode enabled, all non-loopback interfaces disabled and no default route. The initial offline app launch, native answering, scoring and history flow complete under those conditions. Device tests cover light/dark appearance, system-bar contrast, visible input and submit controls above the real soft keyboard, dismissed keyboard after choice selection, 200% fonts and passage/question dual panes. Screenshots are unedited emulator captures.

## Actual environment

| Component | Version / configuration |
| --- | --- |
| CI host | Linux amd64, Ubuntu hosted runner |
| JDK | Temurin 17.0.21.1+2 |
| Python | 3.12.16 |
| Gradle Wrapper | 9.6.0 with distribution SHA-256 verification |
| Android Gradle Plugin | 9.5.3 |
| Compose compiler / serialization plugin | Kotlin 2.2.10 |
| KSP | 2.3.16 |
| Compose BOM | 2025.10.01 |
| Lifecycle / Room / DataStore | 2.11.1 / 2.8.5 / 1.1.7 |
| Compile SDK package / Build Tools | `platforms;android-37.0` revision 2 / 37.0.0 |
| Command-line tools / platform tools | 24.0 (build 17093898) / 37.0.3 |
| Android emulator | 37.3.10.0, build 16970787, AOSP x86_64 images |
| Phones | Pixel 6 hardware profile; Android 8.0.0/API 26 and Android 17/API 37; 1080 x 2400, 420 dpi |
| Enlarged font | API 37 phone, system font scale 2.0 |
| Tablet window | API 37, 1600 x 1200 at 160 dpi |

[Raw toolchain output](toolchain.txt) records the installed environment. Gradle's embedded Kotlin version in that output is 2.3.21; it is distinct from the app's pinned Kotlin compiler-plugin version. Window, transition and animator scales are set to zero in the disposable test emulators for deterministic automation and settled screenshots. This report verifies emulator behavior, not physical-device performance or store certification.

## Screenshots

| Scene | Original screenshot |
| --- | --- |
| Phone library | [Library](screenshots/phone-library.png) |
| Phone practice and saved mark | [Practice](screenshots/phone-practice.png) |
| Answer review | [Review](screenshots/phone-review.png) |
| History | [History](screenshots/phone-history.png) |
| Dark mode | [Dark library](screenshots/phone-dark.png) |
| Soft keyboard | [Visible input and submit action](screenshots/phone-keyboard.png) |
| 200% font | [Library](screenshots/phone-large-font-library.png), [practice](screenshots/phone-large-font-practice.png) |
| Tablet dual pane | [Passage and questions](screenshots/tablet-practice.png) |
| Android 8 phone | [API 26 practice](screenshots/api-26-practice.png) |

## Reproduction and phase boundary

Use the repository's [build guide](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/codex/android-phase-1/apps/android/README.md), [verification instructions](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/codex/android-phase-1/developer/tests/android/README.md), [conversion/scoring notes](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/codex/android-phase-1/developer/tests/android/COMPATIBILITY.md) and [upstream contribution notes](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/codex/android-phase-1/developer/tests/android/CONTRIBUTING_UPSTREAM.md).

This is an internal development-signed offline reading preview. Uninstalling removes local records; compatible updates must use the same certificate. Desktop SQLite interchange, synchronization, AI, writing, listening, vocabulary, import/export, full-exam simulation, annotations, dictionary lookup and store release signing remain outside Phase 1. A later contribution may target the requested upstream branch name `EVO-in-Andriod`; no upstream contribution or merge is performed by this delivery.
