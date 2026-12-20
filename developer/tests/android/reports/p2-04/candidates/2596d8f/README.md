# P2-04 candidate 2596d8f: native keyboard completion retest

Both the trusted branch build and the corresponding pull-request build passed
**82/82 required device executions** on attempt 1, with zero failed, skipped or
missing required tests. The separate [physical tablet checklist](../../physical/honor-eln-w09-2596d8f-20261220/README.md)
passed all 24 portrait/landscape rows on this trusted APK, with original settings
restored. These results support formal review; independent issue acceptance
still follows separately authorized merge and integration checks.

This candidate includes the fix for
[P2-04-PHYSICAL-IME-01](../../physical/honor-eln-w09-20261220/README.md): reading
short answers request a single-line native editor, retaining the existing Done
handler. The regression inspects `EditorInfo`, rejects multiline and
`IME_FLAG_NO_ENTER_ACTION`, invokes Done through the actual input connection,
and verifies dismissal, editable retained input and subsequent navigation.
Annotation notes retain their multiline behavior.

## Provenance and checks

| Item | Verified result |
| --- | --- |
| Candidate | `2596d8f000164184b81ac940ac9042f31f1ea4b6`, verified signed commit |
| Trusted manual CI | [50633823661, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50633823661), all 10 jobs passed |
| PR CI | [50633707780, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50633707780), all 10 jobs passed |
| PR tested commit | `b8f9d65749174b20b69d213c339c2fd1324c43e9`, temporary merge with the same Git tree as the candidate |
| Content | 12 passages, 160 scoring positions |
| Python / JVM | 39 / 14 passed, no failed or skipped JVM tests |
| Lint | 0 errors, 9 warnings retained in [XML](lint-results-debug.xml) |
| Application and instrumentation APKs | Built; downloaded byte hashes match build metadata |
| Device matrix | 82/82 executed and passed across 11 configurations in each run |
| Emulator cleanup | Every recorded restore check passed |

[verification.json](verification.json) binds the trusted source, APKs,
certificate, artifact IDs, executed counts, restoration results and screenshot
hashes. [pull-request-verification.json](pull-request-verification.json) preserves
the separate PR APK identities and ephemeral signing certificate. The two
builds' Git trees were compared; their APK hashes are not interchangeable.

The original matrix remains unchanged: API 26/37 full baseline suites (28 each),
the four existing API 37 enlarged-font/tablet executions, API 26 phone adaptation
(3), and API 37 phone, 360 dp compact, compact at 200% fonts, tablet, tablet at
200% fonts (3 each), plus the responsive-boundary profile (4). Each adaptation
journey exercises both orientations. Raw instrumentation results and exact
completion counts were read from the downloaded artifacts, independently of
the workflow's green status. Missing and skipped required executions are not
counted as passes.

Twenty-one unaltered screenshots were visually inspected and retained under
[screenshots](screenshots/). They cover both orientations of focused answer
input for every adaptation profile, wide-to-short layout behavior, the 200%
heading picker and submission confirmation, native selection, and annotation
editing in enlarged light/dark configurations. The exact observations are in
`visually_inspected_screenshots` in the verification record. In the shortest
200% layouts, labels and toolbar content can extend outside their scroll
viewport; the focused answer, caret and required actions remain reachable.
The complete inventory of 141 screenshots is retained in each CI run's
profile-specific artifacts. This report does not claim that every one of the
141 images was individually inspected.

## Physical tablet kit

Download the trusted
[android-tablet-kit artifact](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50633823661/artifacts/17368974028).
GitHub sign-in may be required. The kit's seven-file checksum manifest and
application signing certificate were verified. The initial package verification
is retained in [kit-verification.json](kit-verification.json); the completed
matrix is recorded in `verification.json`.

```powershell
gh run download 50633823661 --repo k-undurkhaan-2/EVO-in-Android `
    --name android-tablet-kit --dir p2-04-tablet-kit-2596d8f
Get-FileHash .\p2-04-tablet-kit-2596d8f\app-debug.apk -Algorithm SHA256
adb -s DEVICE_SERIAL install -r .\p2-04-tablet-kit-2596d8f\app-debug.apk
```

Save current input before update installation. Use only the application APK on
the physical tablet and follow the [manual checklist](../../MANUAL_TABLET.md).
The physical collector verifies the installed APK and never roots, uninstalls,
clears data or runs the emulator instrumentation suite.

| Identity | SHA-256 |
| --- | --- |
| Application APK | `f33e0a8de44364231fd630a324d1e3dfa125ba0a2a5a100ac9c81f32ed3c2d4f` |
| Instrumentation APK, emulators only | `63843dae9326024092b7dacfd5b9e275ecd92c2952b92984b5dd2f77dce77f9a` |
| Approved internal preview certificate | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |

The [current physical retest](../../physical/honor-eln-w09-2596d8f-20261220/README.md)
records operator confirmations and captured states separately. The original
physical failure and baseline measurements remain tied to source
`1e74e2e`; they are not new-candidate passes. The HONOR/Baidu keyboard may retain
its Return label even with a single-line Done editor. On this APK, completion
dismissed the keyboard without adding a newline; retained answers, both
orientations and enlarged-font cases passed. All performance observations remain
bound to this exact APK. Later report-only commits do not change the application,
instrumentation, collector or CI matrix. PR merge requires separate authorization.
