# P2-04 manual tablet acceptance

Use one physical Android tablet (API 26 or later), first in portrait, then in
landscape. These are two configurations of one device. Phone and Android-version
coverage belongs to the separately reported emulator matrix. Portrait does not
necessarily mean single-pane: layout depends on available width and height.
Landscape can also remain single-pane when the content height is below 480 dp.
Follow the actual visible layout: use the Passage/Questions tabs for a single
reading area, and use left/right areas only when both are displayed together.

The operator performs the interactions. `collect_physical_evidence.py` captures
build/device identity, screenshots and performance observations; its successful
exit status means **collection succeeded**, not that usability passed.

## Prepare the exact candidate

1. Download `android-tablet-kit` from the trusted workflow run linked in the report.
   Extract the entire kit, keeping `app-debug.apk`, `build-info.json`, both Python
   files and this guide together.
   A pull-request build has an ephemeral certificate; use the manually dispatched
   branch build with the authorized persistent preview certificate.
2. Install Python 3.12+, JDK 17, Android platform-tools and Build Tools 37.0.0.
   Set `ANDROID_HOME` and put Java on PATH. Enable USB debugging on the tablet,
   authorize this computer, and obtain its serial with `adb devices -l`.
3. Save existing input, then install the supplied app with
   `adb -s DEVICE_SERIAL install -r path/to/app-debug.apk`. Do not install the
   instrumentation APK or run `run_device_checks.py` on the tablet. A signature
   mismatch must be reported; do not uninstall or clear existing data to bypass it.
4. Copy `manual-results.template.json` to the evidence folder. Fill the operator,
   date, source commit, CI URL, APK hash and certificate hash from build-info, then record the actual tablet
   model, Android version, input method, font setting and orientation. Existing
   practice data is retained; create identifiable acceptance practice attempts.
5. Record the original font size, rotation lock, app appearance and connectivity.
   Keep the device's normal resolution and density. Disable floating keyboards
   for the primary docked-keyboard cases; record the actual keyboard used.

PowerShell examples, from the extracted kit folder (replace the paths/values):

```powershell
$tabletSerial = 'DEVICE_SERIAL'
$candidateApk = 'C:\acceptance\app-debug.apk'
$candidateInfo = 'C:\acceptance\build-info.json'
$evidenceRoot = 'C:\acceptance\tablet-evidence'
$collector = '.\collect_physical_evidence.py'
$common = @('--serial', $tabletSerial, '--apk', $candidateApk,
            '--build-info', $candidateInfo, '--output', $evidenceRoot)
python $collector inspect @common --orientation portrait --scenario initial
```

The collector verifies the supplied APK signature and hash, pulls the installed
APK to verify its bytes, then removes only that temporary local copy. It rejects
emulators, unapproved certificates, mismatched builds, disconnected/unauthorized
devices and screenshots of the wrong orientation. Keep each build/tablet in a
separate output folder. Repeated captures have distinct timestamped directories.
`--adb` and `--apksigner` can override executable paths when necessary.

## Perform both orientation passes

Complete every row in portrait and landscape. Capture the state named in the
last column and record `passed` or `failed`, observations and evidence paths in
the copied results file. Leave unperformed rows as `pending`.

In short windows, scroll the practice controls independently of the reading pane
to reach navigation, submission and pane switching. With the keyboard open, the
pane tabs share this scrollable controls area. Annotation Save, Delete (when
editing) and Cancel are in the editor's top toolbar.
To reveal clipped pane tabs, start an upward swipe on the passage title in the
upper controls area, toward the timer, and repeat as needed. Swiping the lower
question text scrolls the questions instead. At 200% fonts, the controls do not
all need to fit simultaneously; each required control must be fully revealable
and usable within its own scroll region.

| ID | Actions and expected result | Capture |
| --- | --- | --- |
| ferret-keyboard | Open **The return of the black-footed ferret** by searching `ferret`. Enter a distinctive answer in the first field (displayed Q14). With the keyboard visible, continue editing; press system Back once and remain in practice. Reopen input and use Done. Jump to the first, middle and last questions, mark the last, return to Q14 and verify the text. | Focused answer above the keyboard; last question and mark |
| plastics-table | Search `Development of Plastics`. The source table appears as labeled cards, one per material. Read the Name, Date, Country of origin, Properties and Common uses on the Polyurethane card, including its intentionally empty Date. Jump to Q7, enter `foam`, dismiss the keyboard and revisit it. Labels must stay attached to their values and the answer must remain. | Polyurethane row card and Q7 |
| space-heading | Search `Should space`. Select a heading for Paragraph A, open the next heading picker and verify the used heading cannot be selected again. Complete one shared two-choice selection, then jump to each question in that group. The relevant card and selections must remain reachable. | Heading picker and shared selection |
| whale-three | Search `Whale Culture`. Select three options in the three-choice bank. A fourth is disabled until one is removed; after removal another can be selected. Jump between the questions in that bank and check the same selections. | Three-choice bank |
| annotations | On Ferret's original passage, long-press a paragraph, drag a native handle and choose **添加批注**. Create a note, locate it from **批注**, edit it, then confirm deletion of a separately created disposable note. The main note remains. | Native selection, saved highlight, list and editor |
| rotation-recovery | Edit a saved answer, mark a question and scroll both passage and questions. Rotate to the other direction and back while entering text. Repeat with an unsaved annotation note. Input survives, each pane retains its position and the current question stays accessible. Save the note, leave practice, reopen and verify. | Before and after rotation; restored note |
| large-font-light | Set the system font scale to **200%**, verify `adb -s DEVICE_SERIAL shell settings get system font_scale` reports `2.0`, and select Light in app settings. Repeat text input, question jumps, heading picker, annotation editing and submit confirmation. All essential actions remain reachable, including with the keyboard open. Cancel the submit confirmation for now. | Keyboard, picker, annotation Save and submit confirmation |
| large-font-dark | At 200% fonts, select Dark in app settings. Repeat reading, text entry and annotation editing. Text, selections, highlights and actions remain readable. | Dark passage/highlight and editor with keyboard |
| submit-history | Restore 100% fonts. Submit an acceptance practice, open its history entry and review answers/explanations. Return to the same passage and verify its saved annotation. Existing history must remain unchanged. | Review and history |
| offline-resume | Save input, turn off network connectivity manually, reopen the app and continue a practice. Read, answer, save/reopen a note, submit and open history offline. Saved work survives an app restart; unsaved note text is only promised across rotation/recreation, not process death. | Offline reopened practice and history |

If the system font UI cannot select exactly 200%, record the original numeric
scale and use `adb -s DEVICE_SERIAL shell settings put system font_scale 2.0`.
Read it back before testing and restore the original numeric value afterward.

Capture each meaningful state while it is visible, for example:

```powershell
python $collector capture @common --orientation portrait --scenario ferret-keyboard
python $collector capture @common --orientation landscape --scenario large-font-dark
```

Use the actual orientation each time. A layout/keyboard transition must have
finished before capturing. Record the exact scenario and steps for every failure;
retain the failing screenshot, even when a subsequent attempt succeeds. Do not
relabel failed or unexecuted observations as passing.

## Record the performance baseline

Use **100% fonts and Light appearance** for each direction. Record battery level,
charging state, refresh-rate setting and any unusual background load in the manual
results. These are observations of an internal debug preview on this one tablet,
not a release-performance or multi-device claim. There are no numeric gates.

Save all input before the startup action. It performs five force-stop/launch
cycles, records each activity-manager `TotalTime`, and captures the display after
each launch. Record separately whether the content becomes usable promptly; the
first-frame timing is not a measurement of full content readiness.

```powershell
python $collector startup @common --orientation portrait --scenario startup `
    --light-confirmed --saved-input-confirmed
```

Open the Ferret practice and start at its original passage. Begin collection,
perform the following journey with a stopwatch, then finish:

| Elapsed time | Operation |
| --- | --- |
| 0–15 seconds | Scroll the original passage down and back up. |
| 15–30 seconds | Scroll questions down and back up. |
| 30–45 seconds | Jump to first, middle and last questions repeatedly. |
| 45–60 seconds | Alternate reading the passage and questions; on a dual-pane window use both panes directly. |

```powershell
python $collector begin @common --orientation portrait --scenario reading-baseline --light-confirmed
# Manually perform the 60-second journey above.
python $collector finish @common --orientation portrait --scenario reading-baseline --light-confirmed
```

Repeat startup and the journey with `--orientation landscape`. `begin` resets only
the preview's graphics counters and saves initial PSS; `finish` collects graphics
frame statistics, final PSS and app-process logs. It rejects an elapsed interval
under 60 seconds, missing measurements, an app restart or a changed APK. Use a
new scenario ID (for example `reading-baseline-repeat-1`) for a repeat; retain the
previous result. The measured interval is recorded, including any command delay.

Methods: [Android startup measurement](https://developer.android.com/topic/performance/issues/launch-time)
and [dumpsys graphics/memory measurements](https://developer.android.com/tools/dumpsys).

## Return results and restore settings

- Restore the recorded font scale, app appearance, rotation lock and connectivity.
  Retain the installed application and its data.
- Return the completed manual-results file, collector output (including failed
  collections), screenshots and any short failure recordings. Review screenshots
  for unrelated notifications before sharing. Only relevant app evidence is
  published in the repository report; retain original captures locally.
- A blocker includes a crash/ANR, lost or corrupted work, incorrect navigation,
  or a key action that cannot be completed. Report reproducible stalls and poor
  responsiveness with the baseline data; measurements alone are not acceptance.
- P2-04 remains In Progress until both directions are actually exercised and all
  blocking findings are resolved. Distributed-preview upgrade acceptance belongs
  to P2-05; installation for this checklist does not replace that acceptance.
