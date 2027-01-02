# P4-07 verification attempts

The passing report retains the actual candidate source and APK identities.
Earlier failures are not counted as successful execution or silently replaced
with another method. The workflow retains raw artifacts for 90 days; downloaded
failure records and rerun records are also preserved locally.

| Workflow run | Source | Observed outcome and disposition |
| --- | --- | --- |
| [53254583895](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53254583895) | `f9c8c8c` | The initial journey encountered controls outside the current scroll viewport. The runner was corrected to scroll reachable ancestors before activating controls. Superseded after failure evidence was retained. |
| [53255790726](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53255790726) | `60774e0` | Superseded before completing the matrix. Not counted as successful evidence. |
| [53256030484](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53256030484) | Tool build | Passed: pinned unmodified official TalkBack source. This validates the tool build only; actual reader observations are recorded separately. |
| [53256098137](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53256098137) | `09bd6d2` | The mistake-card matcher did not account for merged semantics. Corrected the matcher and retained the failed run. |
| [53257160290](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53257160290) | `405e80d` | Exposed a real retry-result accessibility problem: a result inside lazy question content was not composed while offscreen. Moved the result to the eager header. Also corrected statistics revisiting to respect retained scroll state. |
| [53258791343](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53258791343) | `4b7e381` | Superseded by the statistics navigation correction. Not counted as a complete matrix. |
| [53258972345](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53258972345) | `626fa32` | Phone and tablet profiles passed; API 26 large-font input exposed an IME resize/pane transition timing problem in the test. Some API 37 starts also failed at ADB initialization before tests. Added an observed keyboard-hidden wait before switching panes. |
| [53260859756](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53260859756) | `840fbb6` | Found stale system-document objects and history records outside the lazy viewport. Reacquire the system control before clicking, and scroll history before fetching its node. Retained separate emulator/ADB startup failures. |
| [53263006517](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53263006517) | `79933f5` | All six study profiles and the retained gate passed. The final study verifier incorrectly required an override even when native display size/density already matched. Corrected only the parser and added native/override rejection cases. Independent replay of this complete downloaded dataset passed. |
| [53267290902, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53267290902/attempts/1) | `51d74cd` | All six study profiles passed. Two retained jobs failed: API 26 / P4 beta 4 compatibility timed out waiting for the emulator; API 26 / P3 beta 3 upgrade encountered an ADB exit during preference snapshot reading. Both failure artifacts and logs were downloaded before rerun. |
| [53267290902, attempt 2](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53267290902/attempts/2) | `51d74cd` | Failed jobs and dependent verification completed successfully. Final result: 66 successful verification jobs; exact-commit study replay passed all 36 executions. |
| [53276005982](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53276005982) | `2dc058c` | The default main run was superseded by the explicitly dispatched complete study verification. Not counted as successful evidence. |
| [53276061542, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53276061542/attempts/1) | `2dc058c` | 62 jobs passed. API 26 dictation encountered an ADB root disconnect; API 26 phone study encountered ADB exit 255 while reading the speech resource version. Both failures preceded business tests. Original failure archives and logs were retained before rerunning failed jobs. |
| [53276061542, attempt 2](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53276061542/attempts/2) | `2dc058c` | Both device retries and retained compatibility verification passed (65 jobs). Study aggregation selected the older failed phone artifact: ID `18456872552`, created `09:11:39Z`, instead of retry ID `18456864778`, created `09:36:19Z`. The download component deduplicated names by descending ID. This exposed an evidence-collection defect; the run remains failed. The follow-up selects by creation time, downloads the exact ID and verifies the archive digest without deleting either attempt. |
| [53285353669, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53285353669/attempts/1) | `d10330b` | API 26 large-font dark study completed reading and mistake review, then failed when the test fetched the dictation back button after input scrolled its lazy header out of composition. API 37 phone timed out after a native lookup-menu click; its failure screenshot still shows the floating toolbar, and the system log records an accessibility-window timeout. Both screenshots, hierarchies, instrumented failures and archives were retained. Scroll to the dictation header before fetching the return control. Tap freshly observed stable toolbar coordinates and verify activation, reacquiring the still-visible menu within a bounded deadline when necessary. Keep every business assertion and stage unchanged. This run is not complete acceptance evidence. |

The reviewed application and instrumentation APK hashes equal those in the complete
`79933f5` dataset. The source difference between `79933f5` and `51d74cd` is confined
to the display evidence parser and its Python tests. No test skipping, fixture
substitution between stages, alternate speech implementation, version bump or
data-format change was used to obtain the passing result.

The post-merge dictation scroll correction changes the instrumentation APK only.
Its complete replacement matrix must bind to that new test APK and the unchanged
application APK; earlier physical observations remain bound to the application
binary that was actually installed.
