# HONOR tablet observations — 2026-12-20

Physical acceptance remains **pending**. On the candidate below, two portrait
performance rows passed collection and operator observation, the portrait
keyboard row failed, and 21 rows remain pending. Landscape, enlarged fonts,
annotations and the remaining functional checklist are not accepted by this
report. The input-completion fix requires a new trusted candidate and retest.

## Device and exact candidate

| Item | Recorded value |
| --- | --- |
| Device | Physical HONOR ELN-W09, arm64-v8a |
| System | Android 13 / API 33, build `7.1.0.210C00E168R1P8` |
| Display | 1200 × 2000 pixels, 280 dpi; portrait during these observations |
| Font / appearance | 100% / Light; original app appearance was also Light |
| Input method | `com.baidu.input_hihonor/com.baidu.input_honor.ImeService`, docked keyboard |
| Initial conditions | Battery 100%, USB powered, system night mode off; original rotation and connectivity values retained in [settings](original-settings.json) |
| Source | `1e74e2ed8db9b9e26d9294e38f1300c92f74d15d` |
| Trusted CI | [50624453781, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624453781) |
| APK SHA-256 | `6a4ee3e27305ab68d2ae0e86b954179dceb058a987e7e4731d2ba316777947ea` |
| Preview certificate SHA-256 | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |

The collector verified an authorized physical API 33 device, the supplied APK's
signature, and an exact byte match after pulling the installed APK. It did not
run instrumentation, root, install, uninstall, clear application data or change
device settings. The operator performed all touch interactions and separately
confirmed the recorded usability observations.

## P2-04-PHYSICAL-IME-01: Return replaces Done

1. Open Ferret, select displayed Q14, and enter `p204portrait`.
2. Keep the keyboard open: the focused answer is visible, but the keyboard shows
   Return rather than the requested Done action.
3. Dismiss the keyboard with system Back, reopen the field and tap Return.
4. The operator reports that a newline is inserted and the keyboard remains open.
   The second capture shows the answer field expanded to two lines.

[Before Return](keyboard-before-return.png) and
[after Return](keyboard-after-return.png) retain the actual failing state.
The [native editor-information excerpt](input-method-editor-info.txt) records
`inputType=0x20001`, including `TYPE_TEXT_FLAG_MULTI_LINE`, with
`imeOptions=0x2000006`, whose requested action is Done.

Compose documents that a multiline field can cause a keyboard to show Return
instead of the requested action. See the AndroidX
[KeyboardOptions contract](https://android.googlesource.com/platform/frameworks/support/+/e0ecf6d2233244754e505cb53cedc0359e0c87ba/compose/foundation/foundation/src/commonMain/kotlin/androidx/compose/foundation/text/KeyboardOptions.kt)
and Android's [multiline input flag](https://developer.android.com/reference/android/text/InputType#TYPE_TEXT_FLAG_MULTI_LINE).

The fix configures short answer fields as single-line while preserving the
existing Done handler. Annotation notes remain multiline. The adaptation tests
now inspect the native `EditorInfo` and invoke Done through its input connection,
then retain the existing keyboard, persistence and navigation assertions. The
new check rejects the native multiline flag observed in this reproduction;
the earlier semantics-only action did not inspect that contract.

This observation is retained as **failed**. A passing emulator run alone cannot
close the finding: repeat the actual HONOR/Baidu keyboard interaction, both
orientations, enlarged fonts and affected navigation/persistence cases on the
new trusted APK. The measurements below continue to identify the original APK.

## Portrait performance observations

All five activity-manager samples report `LaunchState: COLD` and `Status: ok`:
[2138](cold-start-1.txt), [1355](cold-start-2.txt), [1398](cold-start-3.txt),
[1360](cold-start-4.txt), [1356](cold-start-5.txt) milliseconds.
The median is **1360 ms** and the range is **1355–2138 ms**.
All five post-launch screenshots were visually inspected; the
[first](startup-first.png) and [last](startup-last.png) are retained here.
The operator reported that all launches showed usable content normally without
obvious blank screens or stalls. Content readiness was observed separately, not
numerically timed by `TotalTime`.

The first reading-baseline finish was rejected at approximately **58.84 seconds**
because it did not meet the minimum 60-second interval. Its failed collection
remains in [collection summaries](collection-summaries.json); it produced no
passing performance result.

A fresh baseline used four 15-second prompts for passage scrolling, question
scrolling, first/middle/last jumps, and pane switching. The full recorded window
was **81.35 seconds**, including prompt transitions and collection-command delay.
The operator reported normal completion without obvious stutter or blocking.

| Measurement | Result |
| --- | --- |
| Frames | 3745 |
| Janky frames | 127 / 3.39%, as reported by `dumpsys gfxinfo` |
| Initial PSS | 142224 KiB, approximately 138.9 MiB |
| Final PSS | 147058 KiB, approximately 143.6 MiB |
| Process continuity | Same application process throughout the recorded baseline |

Evidence: [frame statistics](frames-after.txt), [initial memory](memory-before.txt),
[final memory](memory-after.txt), [starting view](reading-start.png) and
[ending view](reading-finish.png). These are observations of one internal debug
preview, with no numeric performance gate.

## Evidence and remaining work

[results.json](results.json) preserves all 24 orientation/scenario rows and their
actual statuses. [collection-summaries.json](collection-summaries.json) records all
eight collection attempts, including the failed short interval. Device serial
and local absolute paths are omitted from this public derivative; SHA-256 values
bind the retained original records. [evidence-inventory.json](evidence-inventory.json)
binds the unmodified copied screenshots and logs to their originals.

The original local collector output is retained. The application and its data
remain installed. Final settings-restoration verification, the remaining
checklist, the corrected candidate's affected scenarios and independent
acceptance remain pending. Issue #9 and draft PR #24 remain In Progress.
