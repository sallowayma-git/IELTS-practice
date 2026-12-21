# HONOR ELN-W09 compatible upgrade

The physical tablet upgrade and UI verification passed on 2026-12-21 (Android
13, API 33). The installed P2-04 APK matched the original distribution from
[run 50650915448](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50650915448).
It was updated with `adb install -r` to the authorized preview-signed Beta APK
from [run 50758243174](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50758243174),
source `9bb73a4ff02b43f8b1fe2b4e45b2e69df5b4d3f2`.
That run's build succeeded; its complete CI matrix did not pass and is recorded
separately. This physical result does not change the failed CI result.

The target is `org.ielts.evo.android.debug`, `0.2.0-beta.1`, version code 2,
APK SHA-256 `1f7e84646539458346690b875380488d28a7c441f61b0c585a9000eca843de23`.
The certificate SHA-256 is
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
The installed target APK was read back and verified against those bytes and
the actual package/version manifest. No uninstall, data clear, downgrade,
root command or instrumentation test was used on the tablet.

## Data preservation

The application was stopped before collecting its database, WAL, SHM and
display DataStore through `run-as`. The pre-install recheck, first launch and
second launch comparisons passed. Every business column, serialized content
and score snapshot, answer, mark, location, timer, annotation anchor and
content-version association was retained. Room remained at schema 2.

| Data | Before | After upgrade and restart | After UI checks |
| --- | ---: | ---: | ---: |
| Drafts | 3 | 3, exact fields | 3, saved answers/marks/content retained |
| Attempts | 4 | 4, exact fields | 4, exact fields |
| Annotations | 2 | 2, exact fields | 2, exact fields |
| Annotation versions | 1 | 1, exact fields | 1, exact fields |

No additional sample data was needed. UI navigation updated only one draft's
timer, save revision and update timestamp; these changes are separate from the
exact upgrade comparison. Immutable history,
notes and content-version rows remained unchanged after UI navigation. Display
DataStore stayed unchanged. Original device rotation settings were restored
and read back (`user_rotation=1`, `accelerometer_rotation=0`).

## UI evidence

ADB navigation used the observed UI hierarchy to reopen an existing draft,
an existing history entry and its annotations in both orientations, with a
process restart between orientations. All six checks passed. Screenshots were
visually reviewed before publication; they show existing P2-04 acceptance
content and no device serial or account information.

| Orientation | Draft | History | Annotations |
| --- | --- | --- | --- |
| Portrait | [Screenshot](portrait-draft.png) | [Screenshot](portrait-history.png) | [Screenshot](portrait-annotations.png) |
| Landscape | [Screenshot](landscape-draft.png) | [Screenshot](landscape-history.png) | [Screenshot](landscape-annotations.png) |

[verification.json](verification.json) records sanitized provenance, row counts,
aggregate checksums, exact comparisons, UI results and screenshot hashes.
Raw databases, WAL files, UI hierarchy dumps and detailed device logs remain
in the local ignored `artifacts/p2-05/physical-honor-9bb73a4/` directory.

This evidence applies to the exact APK hash above. Reuse for a later candidate
or main build requires byte equality; a different APK requires a separately
recorded upgrade chain from the actual installed version. Main integration,
Source-to-Base publication and issue acceptance remain separate checkpoints.

The corrected candidate from
[run 50760575263](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50760575263),
source `a72c32589c63c4d1f9b5de53a9b1fc983a9b58c6`, was downloaded and verified to
have the identical application APK SHA-256. `candidate_byte_identity` in the
JSON records that binding. The tablet was not unnecessarily reinstalled; the
original physical source and run attribution above are retained.
