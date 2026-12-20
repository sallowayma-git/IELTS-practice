# P2-04 reading interaction and device adaptation

The [tested application candidate, `2596d8f`](candidates/2596d8f/README.md), passed
**82/82 required device test executions** in both its trusted manual CI and PR CI
runs, with zero failed, skipped or missing required tests. The separate
[HONOR tablet checklist](physical/honor-eln-w09-2596d8f-20261220/README.md) passed
**24/24 portrait and landscape rows**, including keyboard completion, rotations,
annotations, 200% fonts, Light/Dark appearance, offline continuation, submission,
history and performance baselines. Original device settings were restored and
read back. Use the [trusted tablet kit](candidates/2596d8f/README.md#physical-tablet-kit)
for this tested application build.

The [original HONOR observations](physical/honor-eln-w09-20261220/README.md)
retain the reproduced input-completion failure and original measurements against
the `1e74e2e` APK. The single-line native-editor fix and its regression are in
the current candidate; all affected physical keyboard scenarios passed on that
candidate. Historical rows are not carried forward as new-candidate passes.

The evidence is ready for formal review of
[issue #9](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/9) and
[PR #24](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/24).
This report-only follow-up preserves the exact tested application source and APK;
it changes neither runtime code nor the automated test/collector implementation.
Independent issue acceptance requires separately authorized merge and main
integration checks. P2 remains in progress.

Use the [manual tablet guide](MANUAL_TABLET.md),
[pending results template](manual-results.template.json) and the
[current trusted kit](candidates/2596d8f/README.md#physical-tablet-kit)
for one Android tablet in portrait and landscape. A successful collector command
means collection succeeded; manual acceptance is recorded separately.

## Original candidate evidence

[Trusted manual CI run 50624453781](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624453781)
tested source
[`1e74e2ed8db9b9e26d9294e38f1300c92f74d15d`](https://github.com/k-undurkhaan-2/EVO-in-Android/commit/1e74e2ed8db9b9e26d9294e38f1300c92f74d15d).
The [corresponding PR run](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624274992)
exercises the same source using the PR build's separate, ephemeral certificate.
The original report-only follow-up recorded these results without changing the
application, tests, collector or CI matrix. The subsequent physical finding and
keyboard fix are tracked separately in the follow-up report; the 82 passing
executions below apply to the named original candidate.

The PR workflow tested GitHub's temporary merge commit `69c4f97a1c27d51a1944627a78dc0a375dc21a92`. Its Git file tree is identical to the trusted branch candidate; the two commit IDs differ. The [candidate commit record](logs/candidate-commit.json), [PR merge record](logs/pr-tested-merge-commit.json) and [PR build metadata](logs/pr-build-info.json) preserve this distinction. The targeted rerun reused the original PR APKs.

The [build record](build-info.json) binds the source, CI run, application ID,
application APK, instrumentation APK and signing certificate. The
[machine-readable report](verification.json) records the actual profile results,
device parameters, screenshot inventory and hashes. [Raw logs](logs/) retain the
instrumentation results, device settings, restoration checks, JVM XML reports,
build output, toolchain, certificate output and tablet-kit checksum manifest.

Earlier candidates exposed an annotation-rotation idle wait and keyboard-test
transition issues. The [retained diagnostics](diagnostics/README.md) include
failed runs, a thread snapshot and screenshots. The test now waits for the
replacement Activity and stable window before querying Compose, and for the
visible keyboard before Search/Done followed by settled insets. Android 8's
implicit focus reassignment is accounted for while preserving every mandatory
keyboard and navigation action. The trusted candidate passed the full matrix on its first attempt. The PR run passed on attempt 2; its initial API 26 baseline stopped during emulator preparation before instrumentation, and only that job was rerun with unchanged source and assertions. Earlier failures remain separate observations in
`verification.json`; none are counted as final-candidate passes.

| Validation | Actual result |
| --- | --- |
| Content conversion and validation | 12 passages, 160 scoring positions |
| Python | 39 passed |
| JVM | 14 passed |
| Lint | No errors; nine existing warnings, retained in [XML](lint-results-debug.xml) |
| Application and instrumentation APK build | Passed |
| API 26 baseline | 28/28 passed |
| API 26 phone adaptation | 3/3 passed |
| API 37 baseline phone | 28/28 passed |
| API 37 existing large-font and tablet checks | 4/4 passed |
| API 37 phone, compact and compact-large-font adaptation | 9/9 passed |
| API 37 tablet and tablet-large-font adaptation | 6/6 passed |
| API 37 boundary adaptation | 4/4 passed |
| Original physical tablet observations | 2 passed, 1 failed, 21 pending; superseded by the separately tested corrected candidate |

These are test executions across configurations, not 82 unique test methods.
The matrix retains the existing API 26/37 phone regressions, including saving,
scoring, migration, annotations and process restoration. Adaptation profiles
cover both orientations on the existing phone configuration, a 360 dp compact
display at 100% and 200% fonts, and the 1600 x 1200 / 160 dpi tablet at 100% and
200% fonts. The 800 x 1280 dp boundary profile crosses the 840 dp width condition
through rotation and the 480 dp content-height condition through IME resizing.

Each adaptation profile executes keyboard, question navigation, rotation and
annotation-editor journeys. Assertions check action visibility, positions,
focused input visibility, answer/mark persistence and independent reading/question scroll
positions. The runners verify exact mandatory execution counts and terminal
instrumentation results, reject failed or skipped required tests, retain failure
diagnostics and restore emulator settings. These runners remain emulator-only.

## Reproductions, fixes and visual checks

The [pre-fix evidence](reproduction/README.md) records hidden answer inputs,
shared-question jumps landing on instructions, focus loss across the responsive
pane boundary, hidden annotation actions and a clipped submission explanation.
The implementation:

- Preserves the questions composition across single/dual-pane changes and brings
  focused answers into view after keyboard resizing. Reveal requests apply only
  to the current question while the IME is shown and no transition is busy, so
  Android 8 focus retention cannot pull the list back after an explicit jump.
- Keeps the current questions pane when input compresses the available height;
  shared-question navigation targets the answer card.
- Gives constrained practice controls their own scroll region and lets the
  submission explanation scroll while its actions remain reachable.
- Keeps annotation Save, Delete and Cancel in a top toolbar, reducing redundant
  title/padding and minimum editor height in short windows.

The adaptation tests also wait for the persisted pane transition before
refocusing input and reveal pane tabs with gestures inside the visible controls
viewport before clicking. Keyboard, state and position assertions remain
required on every API. Search/Done additionally assert cleared focus on API 28+
because older Android can immediately reassign initial focus. API 26 still
requires hidden and reopened IME, retained editable content and reachable actions. Reading, timing, scoring, annotation storage and the Room schema keep
their existing contracts.

Fourteen unaltered screenshots from the passing candidate were visually
inspected. Their observations and SHA-256 values are recorded in
`verification.json`; the complete screenshot inventory remains in the CI artifacts.

| Scenario | Retained evidence and observation |
| --- | --- |
| API 26 input | [Portrait](screenshots/api26-portrait-input.png) and [landscape](screenshots/api26-landscape-input.png): answer and caret visible above the keyboard. |
| Compact input, 200% fonts | [Portrait](screenshots/compact-portrait-input.png) and [landscape](screenshots/compact-landscape-input.png): input remains visible; the lower toolbar or input label can be partly clipped at the captured scroll position. The controls and question region scroll separately to reach their actions. |
| Annotation editor, compact landscape, 200% fonts | [Light](screenshots/compact-landscape-note.png) and [dark](screenshots/compact-landscape-note-dark.png): Save and Cancel remain visible. Only part of the long note fits; editor content scrolls. |
| Heading picker and submit confirmation | [Heading option](screenshots/compact-landscape-heading.png) and [submission explanation](screenshots/compact-landscape-submit.png): the scrolled content and relevant actions remain visible. |
| Table and shared selections after rotation | [Plastics Q7](screenshots/compact-landscape-table-answer.png) retains `foam`; [Whale Culture](screenshots/compact-shared-selection.png) retains the selected shared option. |
| Tablet input, 200% fonts | [Portrait](screenshots/tablet-portrait-input.png) has room for both columns above the keyboard; [landscape](screenshots/tablet-landscape-input.png) keeps the focused answer in the single questions pane after height compression. |
| Layout boundary | [Wide layout](screenshots/boundary-wide.png) retains independent passage/question positions; [keyboard-compressed layout](screenshots/boundary-keyboard.png) retains the entered answer and caret. |

These historical screenshots establish the captured original-candidate emulator
states. Physical touch behavior, device-specific keyboards and responsiveness
are evaluated separately in the current tablet report. No claim is made that
every label fits simultaneously in a short landscape viewport.

## Historical tablet kit for the original candidate

For new acceptance work, use the [current candidate kit](candidates/2596d8f/README.md#physical-tablet-kit).
The download and checksums below identify the APK used by the retained original
physical failure and performance measurements.

[Download android-tablet-kit](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624453781/artifacts/17365251876)
from the trusted manual run. GitHub sign-in may be required. Alternatively:

```powershell
gh run download 50624453781 --repo k-undurkhaan-2/EVO-in-Android `
    --name android-tablet-kit --dir p2-04-tablet-kit
```

The kit contains the application APK, build metadata, collector, manual checklist,
pending result template and checksum manifest. Its full checksum manifest and
application signing certificate were verified. The package is
`org.ielts.evo.android.debug`.

| Identity | SHA-256 |
| --- | --- |
| Application APK | `6a4ee3e27305ab68d2ae0e86b954179dceb058a987e7e4731d2ba316777947ea` |
| Instrumentation APK (emulators only) | `0480229b5a50b28ee0f4788125b23c714cc111168c4745c8ea4e8487197a9cb0` |
| Existing internal preview certificate | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |

Follow the guide to authorize the tablet and install only `app-debug.apk` with
`adb -s DEVICE_SERIAL install -r path/to/app-debug.apk`. The collector verifies
the installed APK bytes against this candidate. Do not run the emulator
instrumentation suite on the tablet; the physical collector does not root,
clear data, uninstall applications or change device settings.

## Physical validation and review boundary

The [current physical report](physical/honor-eln-w09-2596d8f-20261220/README.md)
records all 24 passed rows and links unmodified screenshots and raw measurements.
The tablet is a HONOR ELN-W09 running Android 13, with a native 1200 × 2000 / 280 dpi
display. It uses a single reading area with Passage/Questions tabs in both native
orientations; the emulator tablet and boundary profiles separately validate
dual-pane behavior and width/height transitions.

At 100% fonts and Light appearance, each orientation completed five process-cold
starts and four timed 15-second reading/scrolling/jump segments. Portrait cold
launches had a 1379 ms median (1373–1646 ms), and landscape launches a 1373 ms
median (1342–1742 ms). Initial-display times are distinct from the operator's
confirmation that each launch was usable. Actual frame/memory windows include
prompt and collection delays; the physical report records those durations,
frame counts, memory and operating conditions without numeric pass thresholds.

The operator confirmed the completed scenarios without a remaining blocking
crash, ANR, data loss or inaccessible key operation. The OEM Return key now
completes input; device rotation may dismiss the keyboard, after which tapping
the retained field resumes editing. At 200% fonts, the upper controls scroll
separately to reveal the pane tabs. These observations and limitations are
explicit in the report rather than inferred from screenshots alone.

The original failed candidate and rejected short performance collection remain
preserved. Successful collection commands are separate from manual acceptance.
Settings restoration, evidence hashes and relative links were checked before
submitting the report. This internal acceptance build does not close issue #9,
authorize merge or replace P2-05's distributed-preview upgrade acceptance.
