# P2-04 reading interaction and device adaptation

The trusted candidate matrix passed **82/82 required device test executions**,
with no failed or skipped required tests in that run. Physical-tablet acceptance is **pending**.
The [HONOR tablet follow-up](physical/honor-eln-w09-20261220/README.md) records two
completed portrait performance checks and a reproduced input-completion failure;
21 physical rows remain pending. The keyboard fix and strengthened native-input
regression require a new candidate and affected-scenario retest.
[Issue #9](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/9) and
[draft PR #24](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/24) remain
**In Progress** until the physical evidence is returned and blocking findings
are resolved.

Use the [manual tablet guide](MANUAL_TABLET.md),
[pending results template](manual-results.template.json) and the trusted kit below
for one Android tablet in portrait and landscape. A successful collector command
means collection succeeded; manual acceptance is recorded separately.

## Tested source and evidence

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
| Physical tablet, portrait and landscape | Pending |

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

The screenshots establish the captured emulator states. Physical touch behavior,
device-specific keyboards and subjective responsiveness still require the tablet
checklist; the evidence does not claim that every label fits simultaneously in a
short landscape viewport.

## Download and verify the internal tablet kit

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

## Remaining physical acceptance

The [physical results](physical/honor-eln-w09-20261220/results.json) retain all
24 rows: two portrait performance rows passed on the original candidate, the
portrait keyboard row failed, and **21 rows remain pending**. The corrected
candidate also requires affected-scenario retesting. Use Ferret text
input, Plastics table answers, Space headings/two-choice questions and Whale
Culture three-choice questions. Both orientations require 100%/200% fonts,
light/dark appearance, annotation creation/edit/delete, submit/history and an
orientation round trip while entering text.

At 100% fonts and Light appearance, collect five process-cold starts per
orientation, preserving each raw time and reporting its median and range.
Record content readiness as a separate manual observation. Perform the fixed
60-second reading, scrolling and question-jump journey with frame statistics and
memory before/after. Measurements establish a baseline without numeric limits;
crashes, ANRs, data loss and inaccessible key operations remain blockers.

Keep failed collection diagnostics and restore the original font, appearance,
rotation and connectivity settings. Return the completed manual-results file
and original collector output for review. Collection success alone does not
change any manual row to passed.

This internal acceptance build does not complete issue acceptance or authorize
merge. Review and independent acceptance follow the physical results. PR merge
requires separate explicit authorization; P2-05 retains distributed-preview
upgrade acceptance.
