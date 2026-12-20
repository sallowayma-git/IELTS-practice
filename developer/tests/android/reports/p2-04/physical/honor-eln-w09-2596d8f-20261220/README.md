# HONOR tablet retest — candidate 2596d8f

The physical tablet checklist **passed in portrait and landscape**, with all
24 scenario rows completed on the corrected trusted candidate. Operator
confirmations, captured states and performance observations are recorded in
[results.json](results.json). The previous candidate's
[failure and performance measurements](../honor-eln-w09-20261220/README.md)
remain separate; their passing rows are not carried into this candidate.

## Scenario progress

<!-- physical-scenario-progress -->
24 of 24 rows passed; 0 failed and 0 remain pending.
Incomplete rows are not accepted. Exact observations and evidence paths are
retained in [results.json](results.json).

| Scenario | Portrait | Landscape |
| --- | --- | --- |
| Ferret keyboard and navigation | Passed | Passed |
| Plastics row cards and Q7 | Passed | Passed |
| Space headings and shared two-choice bank | Passed | Passed |
| Whale Culture three-choice bank | Passed | Passed |
| Native annotations | Passed | Passed |
| Rotation and reopening | Passed | Passed |
| 200% fonts, Light | Passed | Passed |
| 200% fonts, Dark | Passed | Passed |
| Submission and history | Passed | Passed |
| Offline continuation | Passed | Passed |
| Five cold launches | Passed | Passed |
| Reading/frame/memory baseline | Passed | Passed |
<!-- /physical-scenario-progress -->

## Device and installed build

| Item | Recorded value |
| --- | --- |
| Device | Physical HONOR ELN-W09, Android 13 / API 33, arm64-v8a |
| Native display | 1200 × 2000 pixels, 280 dpi |
| Input method | Docked `com.baidu.input_hihonor/com.baidu.input_honor.ImeService` |
| Candidate source | `2596d8f000164184b81ac940ac9042f31f1ea4b6` |
| Trusted CI | [50633823661, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50633823661) |
| Application APK SHA-256 | `f33e0a8de44364231fd630a324d1e3dfa125ba0a2a5a100ac9c81f32ed3c2d4f` |
| Preview certificate SHA-256 | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |
| Original settings | Font scale 1.0, app appearance Light; full restoration baseline in [original-settings.json](original-settings.json) |

The operator confirmed saved input before update installation. `adb install -r`
succeeded, and the collector pulled the installed APK to verify its exact bytes
and approved certificate. The operator then confirmed the prior `p204portrait`
answer remained. This observation supports the test setup; it does not replace
P2-05's distributed-preview upgrade acceptance.

## Native keyboard completion

The portrait keyboard row passed at 100% fonts with Light appearance. The
operator edited Q14 to `p204fixed`, completed input, reopened the keyboard and
used system Back without leaving practice. First/middle/last navigation, a mark
on Q26 and return to the retained Q14 answer were confirmed.

The [native editor excerpt](input-method-editor-info.txt) now reports
`inputType=0x1` and `imeOptions=0x2000006`: single-line text with Done. The
HONOR/Baidu keyboard still labels its key Return. Pressing that key now dismisses
the keyboard without inserting a newline or changing the answer. Acceptance
therefore records the actual behavior and the OEM label separately.

The original `P2-04-PHYSICAL-IME-01` failure remains preserved against its old
APK. Completion and persistence/navigation retests passed in both orientations
at 100% and 200% fonts, including enlarged Dark appearance. The original Return
behavior no longer reproduced on the installed candidate. The finding is
resolved for this candidate; the original failed observation remains unchanged.

## Rotation and evidence

The operator rotated the focused Q14 answer to landscape, appended `x` to
`p204rotate`, and returned to portrait. Input remained visible and editable;
`p204rotatex` and the Q26 mark survived. A separate rotation round trip retained
the passage near paragraph B and the questions near Q26. Native selection
handles could be adjusted. An unsaved note survived a rotation round trip with
its Save action visible. The note was saved, edited to
`p204 note portrait edited`, and retained after leaving to the library and
reopening Ferret. The operator also confirmed the Q14 answer and Q26 mark
remained after reopening. A separate disposable note was created and deleted;
the final annotation list contained only the edited main note. The portrait
annotation and rotation/recovery rows passed. Landscape acceptance remains
separate from these portrait-starting rotation checks.

The Plastics source table appears as labeled material cards. The Polyurethane
card retained its empty Date and the other column labels; Q7 retained `foam`
after navigation. Space retained a used heading restriction and a shared A/B
selection when jumping between Q20 and Q21. Whale Culture enforced the
three-choice limit and retained A/B/D across Q35, Q36 and Q37 jumps.

At 200% fonts in Light appearance, the operator completed short input, question
jumps, note editing, the heading picker and submission cancellation. Pane tabs
initially lay partly outside the controls viewport. Two upward swipes starting
on the passage title fully revealed both labels with the keyboard still open;
the before/after captures are retained. The upper controls and lower questions
scroll independently. The manual guide now identifies that gesture location.

At 200% fonts in Dark appearance, passage text, the saved highlight, short input
and the annotation editor remained readable and usable. The operator saved the
note and restored Light appearance; font scale was restored to 1.0 and read
back. Submission preserved the Q14 answer and readable explanation. The first
history entry reopened with the saved annotation intact.

For offline continuation, the operator enabled airplane mode and disabled Wi-Fi.
ADB confirmed that no default network was active. A cold application restart
preserved the saved Q14 answer. The operator continued reading, saved Q15 and an
annotation edit, reopened the note, submitted offline and reopened both history
entries. The final capture retains the new 22:50 attempt beside the unchanged
22:42 attempt. These portrait interaction rows passed; the current candidate's
performance rows are recorded separately below.

## Landscape interaction observations

At 100% fonts and Light appearance, Q14 retained `p204landscape`, system Back
and the OEM action key dismissed the keyboard, and first/middle/last navigation
and the Q26 mark worked. During a portrait/landscape input round trip, the
device dismissed the keyboard automatically. The answer field remained visible,
and tapping it reopened normal input; the final `p204landscapex` was retained.
A separate round trip retained the passage near paragraph B and questions near
Q26 independently.

Native handles and the Add annotation menu were captured before activating the
menu. The unsaved note survived rotation and was saved, edited to
`p204 note landscape edited`, and retained after library navigation and reopening.
A separate disposable annotation was created and deleted with confirmation.
The final list retained both the portrait and landscape main notes.

The Plastics Polyurethane card displayed all labels with the empty Date, and
Q7 retained `foaml` after keyboard completion and navigation. Changing Space
Q14 to heading i disabled i in Q15; the shared Q20/Q21 bank retained A/C after
both jumps. Whale Culture enforced the three-choice limit, allowed replacing
C with D and retained A/B/D across all three question-number jumps.

At 200% fonts, the focused answer remained above the keyboard. An upward swipe
within the upper controls revealed both pane tabs fully, and switching to the
passage worked. The note editor displayed Save/Delete/Cancel above the keyboard
in both Light and Dark appearance. The heading picker scrolled to the first and
last options, with Cancel accessible. Submission confirmation displayed its
complete explanation and both actions after dismissing the keyboard; Continue
returned to practice. The dark passage and both saved highlights remained
readable. The operator saved `p204 note landscape edited 200l dark`, restored
Light appearance, and font scale was restored to 1.0 with readback.

The submitted result retained `p204darkl` and its readable explanation. Reopening
history and View passage preserved both main annotations. The new 23:37 attempt
(0/13, 30:16) appeared beside the unchanged 22:50 and 22:42 portrait attempts.
For landscape offline continuation, ADB verified airplane mode, disabled Wi-Fi
and no default network before a successful cold restart with a changed process
ID. Q14 retained `p204offlinel`; the passage remained readable. The operator
saved Q15 as `offlinel`, saved and reopened the main note with `offlinel` appended,
submitted offline, and reopened both the new result and the earlier 23:37 result.
The final offline history capture shows a total count of four attempts, with
the latest three visible; the operator confirmed that all earlier records remain.
Exact record times, scores, durations and evidence paths are in `results.json`.

## Current-candidate performance observations

Both directions used 100% fonts, Light appearance, the installed trusted debug
APK, USB power and 100% battery. Refresh settings remained at their original
automatic values; the before/after active-mode snapshots were approximately
60 Hz. These snapshots do not establish a fixed refresh rate throughout a run.
No additional background-load details were supplied by the operator.

| Observation | Portrait | Landscape |
| --- | --- | --- |
| Five cold-launch TotalTime samples, ms | 1646, 1379, 1378, 1373, 1436 | 1742, 1366, 1373, 1414, 1342 |
| Median / range, ms | 1379 / 1373–1646 | 1373 / 1342–1742 |
| Content readiness | Operator confirmed all five normal and usable | Operator confirmed all five normal and usable |
| Actual frame/memory collection window, seconds | 83.80 | 102.59 |
| Total / janky frames | 4266 / 185 (4.34%) | 4403 / 175 (3.97%) |
| Total PSS before → after, KiB | 128768 → 236070 | 144747 → 248847 |

Each reading run included four separately timed 15-second operations. The full
recorded windows include prompt and collection delays. The landscape prompts
incorrectly described left/right areas; the screenshots show tabbed single-pane
reading. A specific operator follow-up confirmed passage scrolling, question
scrolling, first/middle/last jumps and alternating reading through the tabs were
all completed. Both runs retained the same app PID and APK, and the operator
reported normal operation. The PID-filtered application logs returned no lines;
they are not offered as diagnostic proof that no crash or ANR occurred.

TotalTime records initial display, separately from the operator's qualitative
readiness observation. No numeric full-readiness measurement or performance
threshold is claimed. These measurements describe an internal debug preview on
one tablet. Raw launch records, frame statistics, memory snapshots and conditions
are linked from [results.json](results.json), following the methods in the
[manual guide](../../MANUAL_TABLET.md#record-the-performance-baseline).

[Collection summaries](collection-summaries.json) bind each original collector
record by relative path and SHA-256. [The evidence inventory](evidence-inventory.json)
binds the unmodified copied screenshots and logs. The serial number and local
absolute paths are omitted from this public derivative. A successful collection
is separate from a manual pass; all 24 orientation/scenario rows remain present.

The collector did not root, clear data, uninstall or run instrumentation on this
tablet. The application, four acceptance attempts and two main annotations
remain installed. The operator restored Light appearance, portrait orientation
and connectivity. [Restoration readback](restored-settings.json) verifies all
11 recorded system/display values against the original baseline, including
font scale 1.0, rotation settings, network settings and native display size/density.
The final portrait screenshot is linked from `settings_restoration` in the
results record.

This completed checklist supports formal review of issue #9 and PR #24. It is
physical-device validation of the named APK, not independent issue acceptance
or P2-05 distributed-preview upgrade acceptance. Merge still requires separate
explicit authorization; main integration and issue closure follow that merge.
