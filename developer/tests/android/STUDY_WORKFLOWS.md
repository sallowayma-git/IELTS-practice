# P4-07 study workflow and accessibility verification

P4-07 / #52 verifies the integrated P4 study experience after independent P4-06
acceptance. It retains version **0.3.0-beta.6 / 13**, package
`org.ielts.evo.android.debug`, the authorized preview certificate, Room **7** and
backup format **6**. Source commit and both APK digests distinguish each candidate.
P4-08 owns the subsequent distribution version and installation kit.

Completed pre-review results, exact binary identities, independent artifact replay
and separate physical/TalkBack coverage are recorded in the
[P4-07 verification report](reports/p4-07/README.md).

## Integrated emulator journey

`StudyWorkflowTest` performs four separately invoked stages. The host runner
stops the process and retains its database/WAL/preferences between stages. Only
the first stage starts an empty disposable dataset. Later stages must reuse the
actual previous stage's records, with no fixture injection or simulated speech.

1. Open a complete three-passage/40-position set. Enter answers across all three
   passages, pause, recreate the Activity, inspect retained input and leave a
   saved draft for the next process.
2. Resume, fill all 40 positions through the actual question controls and submit
   the whole set with one deliberately wrong Q14 (39/40). Open that mistake, submit a correct
   independent retry and compare the immutable original set result. Return to
   the original passage, use native text selection to open lookup, and save an
   offline dictionary entry with its selected source context. Create a dictation
   round and retain unfinished input for another process.
3. Resume that dictation round, play the installed offline English voice and
   complete the answer. Inspect statistics across all four modules. Export the
   actual records through Android's document picker, preview/cancel without
   mutation, create a distinguishable extra draft, and confirm restoration of
   the actual archive. Compare the complete snapshot and derived totals.
4. Start another process, require exact restored data, and reopen statistics in
   both orientations without changing learning records.

`StudyAccessibilityTest` additionally exercises actual hardware Tab/Enter key
events, named lookup panes, unmatched-word announcements, scrollable voice
choices, radio-button roles/selection and dialog retention across rotation.
Automated checks assert that the mistake timer has no live region and that saved
state is separate. Dictation result/error announcements exclude the running
clock and playback progress, so they do not speak over the dictated word.

| API | Profile | Dimensions / density | Font | Appearance |
| --- | --- | --- | --- | --- |
| 26 | phone | 1080 × 2400 / 420 | 100% | Light |
| 26 | phone-large-dark | 1080 × 2400 / 480 | 200% | Dark |
| 37 | phone | 1080 × 2400 / 420 | 100% | Light |
| 37 | phone-large-dark | 1080 × 2400 / 480 | 200% | Dark |
| 37 | tablet | 1200 × 2000 / 280 | 100% | Light |
| 37 | tablet-large-dark | 1200 × 2000 / 280 | 200% | Dark |

Each profile includes both orientations and six executed tests. Existing P4
regression, statistics, dictation, original-APK upgrade, backup compatibility and
interruption gates remain required; the new matrix does not replace them.
Automated semantics and accessibility trees are **not TalkBack acceptance**.

The study and retained compatibility aggregators use `download_ci_evidence.py`
to select each artifact by creation time, with ID only as a timestamp tie-breaker.
Artifact IDs alone do not establish rerun order. The downloader checks the run,
source and archive digest before extraction and retains an artifact-selection
report. Superseded artifacts remain in Actions for the full retention period.
The latest failed artifact must still fail verification; selection never depends
on a test result, and an expired latest artifact cannot fall back to an older one.

When the official store is unavailable on the selected device, dispatch the same
workflow with `build_talkback_only=true` to build the official Google TalkBack
source at `229212fdf5842191d0a93fc95d9ca1423b346866` using JDK 17 and Gradle 8.13.
This separate run builds a verification tool only and does not validate EVO. Its
90-day artifact records the build log, source, package/version, SHA-256 and signer.
Identify it explicitly as an official-source open-source build, not a Google
Play release. Install and observe it separately; building the APK is not a
successful TalkBack navigation or announcement check.

## Reproduce and independently verify

Dispatch `.github/workflows/android.yml` on the reviewed branch with
`verify_study_workflows=true`. It builds one APK pair, executes the complete
retained compatibility gate and six new profiles, then independently verifies
the raw study evidence. All artifacts retain the exact source/build provenance
and have at least 90-day retention.

For one disposable rooted emulator, use a fresh output directory:

```sh
python developer/tests/android/run_study_workflow_checks.py \
  --serial emulator-5554 --profile phone \
  --apk build-artifacts/outputs/apk/debug/app-debug.apk \
  --test-apk build-artifacts/outputs/apk/androidTest/debug/app-debug-androidTest.apk \
  --build-info build-artifacts/reports/build-info.json \
  --engine-apk dependencies/espeak-1.52.0-signed.apk --output study-evidence
```

The runner refuses physical devices before mutation. It verifies APK signatures
and hashes, installs the previously approved original eSpeak dependency, removes
network routes and checks that no route returns. Raw output includes executed
instrumentation logs, stopped databases/WAL, actual archives, PNG screenshots,
accessibility hierarchies and app-written checkpoint snapshots.

```sh
python developer/tests/android/verify_study_workflows.py \
  --build-root build-artifacts --device-reports study-artifacts \
  --expected-source EXACT_SOURCE_COMMIT --output study-verification.json
```

The verifier rejects missing/duplicate profiles, failed or skipped tests,
substituted method logs, wrong source/APKs, altered exports or snapshots and
inconsistent totals. It independently reads SQLite/WAL and compares the actual
export with all fourteen categories. Physical evidence remains a separate gate.

## Physical-device procedure

Use the explicitly selected device and exact trusted APK. Preserve the user's
installed package and authorized signer. Save all current edits before stopping
the app. Retain a local stopped database/WAL/preferences snapshot and an actual
export before upgrading. Verify the export against every original stored field.
Update in place without clearing data, installing the instrumentation APK,
downgrading, rooting, seeding fixtures or injecting faults.

Record the installed APK digest, source, device model/API, screen-reader package
and version, offline speech engine/voice and starting appearance/font/rotation
settings. Keep real data, device identifiers, UI trees and unreviewed screenshots
in ignored local storage. Publish only reviewed, sanitized observations and
aggregate comparison results tied to the candidate.

Exercise the same complete journey using distinct, recognizable test records
alongside the retained user data. Compare original history, score snapshots,
annotations and context/version relationships before and after. Save and resume
unfinished study, export/preview/cancel, and only restore a newly verified archive
that contains both retained user records and the new test records. Reopen data
after an independent restart. Restore temporary device settings and read them
back at completion.

With actual **TalkBack**, verify linear focus navigation, named controls and
selected states, activation, text input, dialog entry/exit, reading/context access,
save/failure/result announcements, and absence of timer announcement spam.
Repeat key controls in portrait/landscape, dark appearance and 200% fonts. Verify
dictation answers are absent from the accessibility tree until submission and
speech interruptions do not produce a completed exercise. Record other vendors'
screen readers by their real name; do not relabel them as Google TalkBack.

Unobserved physical or TalkBack checks remain pending. Passing emulator checks
does not accept P4-07. Review submission, separately authorized PR merge, fresh
main/Source-to-Base verification and independent delivery acceptance remain
distinct lifecycle steps.
