# Retained candidate CI observations

These are failed-run diagnostics from implementation candidates. They must not be
counted as passing or silently overwritten by a subsequent attempt. The main
report identifies the final candidate and its separately collected results.

PR run [50614237340, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50614237340/attempts/1)
at `26cb63ae7efc74b2e5edaad3fa8252e8cb6c4bdc` timed out in the API 37 baseline
instrumentation command after 1,200 seconds. The last started test in the retained
log was `AnnotationUiTest.nativeSelectionEditingRecreationAndHistoryShareOneAnnotation`.
It had captured the landscape editor, then recreated the activity in portrait at
10:44:38 UTC. No further test completion was recorded before the timeout.

Evidence:

- [Command timeout](pr-api37-baseline-attempt-1-timeout.txt),
  [failed device report](pr-api37-baseline-attempt-1-device-report.json) and
  [first-attempt CI status](pr-ci-attempt-1.json).
- [Original retained logcat](pr-api37-baseline-attempt-1-logcat.txt) and
  [emulator output](pr-api37-baseline-attempt-1-emulator.log).
- [Last landscape editor capture](pr-api37-baseline-before-timeout.png): the note
  and Save/Cancel actions are present. This was taken before the portrait
  transition, not at the timeout; it does not establish usability afterward.

The available logcat contains no application fatal exception or ANR report.
The new portrait activity reached RESUMED and produced its dialog surface;
subsequent output includes garbage collection until the runner stopped waiting.
This does not establish a root cause or prove that the application was usable.
The same job's separate large-font and tablet suites subsequently passed, and
the trusted manual run completed the full baseline on its first attempt.

Only the failed PR baseline was rerun with the unchanged source, APKs,
assertions and timeout. [Attempt 2](pr-ci-attempt-2.json) also timed out in the
same annotation test, this time after requesting landscape. Its
[timeout](pr-api37-baseline-attempt-2-timeout.txt),
[device report](pr-api37-baseline-attempt-2-device-report.json),
[logcat](pr-api37-baseline-attempt-2-logcat.txt) and
[last portrait editor capture](pr-api37-baseline-attempt-2-before-timeout.png)
remain separate from attempt 1. The new landscape activity reached RESUMED;
no landscape test screenshot was completed before the timeout.

A [payload comparison](apk-payload-comparison.json) found identical non-META-INF
ZIP entries in the trusted and PR application APKs (70 entries) and test APKs
(57 entries). The different signing certificates do not explain a code/resource
payload difference. Those two attempts alone did not establish a root cause.

Diagnostic commit `93849b8263e2b6a95a6b85cb437732b68d285dbb` captures Java thread
stacks and a screenshot from a separate timer after an annotation test remains
active for 90 seconds. It also preserves partial instrumentation output on
command timeout. It changes neither the interaction assertions nor the failure
timeout. Subsequent diagnosis and verification must identify their tested source.

Both original attempts remain failed observations. The physical checklist
includes the unsaved annotation's orientation round trip and save/reopen behavior.

## Keyboard transition preconditions

At diagnostic source `93849b8263e2b6a95a6b85cb437732b68d285dbb`,
[trusted run 50619098367](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50619098367)
also recorded an API 26 phone failure after a search action: the
[screenshot](api26-search-transition.png) still shows the library, and the
[instrumentation log](api26-search-transition.txt) times out waiting for practice.
[PR run 50619101217](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50619101217)
recorded an API 37 phone failure while reopening the keyboard after Done; the
[screenshot](api37-ime-reopen.png) shows the focused answer with no keyboard, and
the [log](api37-ime-reopen.txt) identifies the failed visibility wait.

The test previously invoked the IME action immediately after requesting focus,
without first confirming that the keyboard was shown. Visibility alone also did
not establish completion of window/inset resizing before the next tap. The
follow-up verifies the visible keyboard before Search/Done, then waits for stable
measured insets/window dimensions and checks that Search/Done cleared focus.
The visibility, persistence, navigation and enablement assertions remain required.
Final verification of the follow-up is recorded in the main report.

## Watchdog observation during rotation

The [diagnostic trusted run](diagnostic-trusted-ci.json) at `93849b8` reproduced
the baseline timeout. Its [partial instrumentation output](annotation-rotation-partial-instrumentation.txt)
and [device report](annotation-rotation-device-report.json) remain failed.
The independent timer captured a [thread dump](annotation-rotation-watchdog-threads.txt)
at 11:36:33 UTC and a [screenshot](annotation-rotation-watchdog.png) after 90
seconds. The landscape editor displays the exact note and Save/Cancel actions.
The instrumentation thread waits in `Espresso.onIdle`, reached through
`fetchSemanticsNodes` inside `rotateEditor`; the main thread is in Espresso's
`Interrogator.loopAndInterrogate` / `UiControllerImpl.loopMainThreadUntilIdle`.
The capture establishes a test-framework idle wait, not successful interaction
with the editor after the stall.

[Android test issue #2541](https://github.com/android/android-test/issues/2541)
reports a similar API 37 configuration-change hang, including this busy-main-loop
variant. This is supporting context, not proof that every upstream occurrence
shares the same cause. The test now checks the resumed replacement Activity and
stable measured window dimensions before querying Compose semantics. Activity
lookup during rotation avoids `ActivityScenario.onActivity`'s global idle wait.
The dialog orientation, exact unsaved note, Save visibility, persistence and
history assertions are retained. The Android 17 message queue remains enabled;
no compatibility override, shortened suite or retry-to-pass policy is used.

## API 26 focus contract

[PR run 50620857964](synchronization-pr-ci.json) at
`ecd53feb7ad14c97c704e781c19610a9fa2dc856` passed the baseline and every API 37
adaptation profile, but both API 26 reading journeys failed a newly added
no-focus assertion after Search. The [log](api26-focus-precondition.txt) and
[screenshot](api26-focus-precondition.png) show the query preserved with the
keyboard hidden and the field focused.

Android versions before 9 can implicitly assign initial focus in touch mode;
the [Android 9 focus change](https://developer.android.com/about/versions/pie/android-9.0-changes-28#focus)
removed that behavior. The touchscreen tests explicitly establish touch mode,
then require hidden IME, preserved editable content and reachable subsequent
actions on every API. No-focus assertions additionally apply on API 28 and later.
API 26 must still reopen the keyboard, dismiss it with Back/Done, navigate to the
first/last/shared questions, preserve answers/marks and complete submit/history.
This corrects an over-specific test expectation; it does not change application
focus behavior or exempt any mandatory interaction.

The following `9223693` [trusted run](api26-jump-trusted-ci.json) and
[PR run](api26-jump-pr-ci.json) both passed their complete API 37 baseline and
all API 37 adaptation profiles. Their API 26 reading journey then exposed the
separate [input-reveal versus question-jump regression](../reproduction/README.md#api-26-question-jump-while-closing-the-keyboard).
That product fix cancels obsolete input reveal requests; the final report
identifies the candidate that actually retested it.

## Touch input and system-window interference

At `3922651fbb1c08176bc7beb9997f43dbbd1e313e`,
[trusted run 50623176083](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50623176083)
completed the API 26 keyboard/rotation/submit/history journey after the input
reveal fix. Its [log](api26-touch-mode.txt) still fails the other reading journey
at the first-test `setInTouchMode` precondition, before opening a passage.
The following test revision enters search with a system-injected UI Automator
tap on the visible field. It checks actual keyboard and navigation behavior
instead of requiring the instrumentation touch-mode setter to take effect.

The same trusted run's compact-large-font profile failed while a
[Quickstep not responding dialog](quickstep-overlay.png) covered the app.
The [instrumentation log](quickstep-overlay-instrumentation.txt) and
[device logcat](quickstep-overlay-logcat.txt) are retained. The companion
[PR run](touch-entry-pr-ci.json) passed that profile with the same source,
then was superseded while its baseline was still running. The
[trusted baseline](touch-entry-trusted-ci.json) completed successfully. Neither
observation converts the failed profiles into passes. No system-dialog dismissal or test retry is built into the
journey. The final candidate has its own complete matrix and provenance.

## Final-candidate emulator preparation

At `1e74e2ed8db9b9e26d9294e38f1300c92f74d15d`, the trusted manual run
[50624453781](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624453781)
passed all ten jobs on its first attempt. The corresponding PR run
[50624274992, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624274992/attempts/1)
tested temporary merge commit `69c4f97a1c27d51a1944627a78dc0a375dc21a92`,
whose Git tree exactly matches the branch candidate. It passed nine jobs, but
its API 26 baseline stopped while reading the original
`animator_duration_scale` setting. The command returned a nonzero result with
empty output. No instrumentation had started in that job, so its executed test
count is zero. The available evidence does not establish the cause of the
settings command failure.

The [attempt-one CI snapshot](candidate-pr-attempt1-ci.json),
[device report](candidate-api26-preparation-device-report.json),
[job log](candidate-api26-preparation-job.txt),
[logcat](candidate-api26-preparation-logcat.txt) and
[emulator output](candidate-api26-preparation-emulator.log) retain this failure.
Only job `156209486777` was selected for rerun, without changing source, APKs,
assertions or timeouts. The main report records the final attempt separately;
the failed preparation is not included in the trusted run's 82 passing executions.

[Attempt 2](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624274992/attempts/2)
completed successfully. Its API 26 baseline executed all 28 required tests:
[26 repository/UI tests](candidate-api26-retry-repository-and-ui.txt),
[persistence seed](candidate-api26-retry-persist-seed.txt) and
[persistence verification](candidate-api26-retry-persist-verify.txt).
The [retry device report](candidate-api26-retry-device-report.json) verifies the
source and successful cleanup, and records the same APK hashes as the failed
preparation. The rerun evidence came from
[artifact 17365553143](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50624274992/artifacts/17365553143);
the run also retains a same-name artifact from attempt 1. The
[final CI snapshot](../logs/pull-request-ci.json)
records the complete PR matrix. These passing executions remain separate from
the zero-test preparation failure and from the trusted matrix's count.
