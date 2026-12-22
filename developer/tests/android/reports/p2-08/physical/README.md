# HONOR ELN-W09 preserving upgrade and history deletion

The physical tablet passed the beta.2 upgrade and deletion journey on
2026-12-22. The device runs Android 13 / API 33 at its native 1200 x 2000 pixels,
280 dpi. Portrait, landscape and system font scales 1.0 / 2.0 were exercised.
[verification.json](verification.json) records aggregate comparisons, build
identity, restored settings and hashes of the 15 inspected screenshots.

## Installed builds

The installed baseline was the integrated P2-07 build from
[run 50820321372](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50820321372),
source `c7cea4ac09aea6f9649b038284f4f8d283463ecb`, version `0.2.0-beta.1` (2).
Its APK SHA-256 was
`01fbdef8b98ad05172f358d265493eb2d7b078d06c408b75851ae6e2dbeb1abc`.
The collector verified this exact installed package and accepted its trusted
baseline metadata; it was not recorded as a P2-04 or P2-05 installation.

The tablet received the beta.2 APK from
[run 51052502976](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51052502976),
source `b1b20e58dc6af5d38b9e6c2b149fbc2ceb5746f5`, using an in-place `install -r`.
The later candidate at `4cb50c1c44efa1e652d127cf6ed3be5961a3d2c0`
([run 51055913878](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51055913878))
contains a physical-verifier improvement and produces byte-identical application
and test APKs. The application SHA-256 is
`f61782fa33745a2769aeea2a4462a5d1caf67be9395dbc09cb78cb084d64ff39`.
Both baseline and candidate use preview certificate
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.

## Preserved data and executed journey

Stopped-app comparisons before installation, after installation and after restart
matched every business row and display preference. The existing four drafts,
five attempts, two annotations and one annotation-version snapshot survived.
The UI reopened an existing draft, history and its matching annotations in both
orientations. Opening a draft can advance its timer/position; the original draft
identity, content snapshot, answers and marked questions were separately checked.
That completed UI journey became the baseline for the deletion comparisons.

Three dedicated attempts were then created through the application UI on
previously unused passages: Rubber, Early Approaches to Organisational Design
and Conformity. Only their new IDs were deleted. No database writes, app-data
clearing, uninstall or instrumentation were used on the tablet.

| Stage | History count | Result |
| --- | ---: | --- |
| Before dedicated samples | 5 | Original records retained |
| After three UI submissions | 8 | New IDs identified against the private snapshot |
| Select all, confirm, then cancel | 8 | All rows and preferences unchanged; offscreen records included |
| Single dedicated deletion | 7 | Conformity removed; actual count shown |
| Two-record dedicated batch | 5 | Rubber and Organisational Design removed together |
| Process restart | 5 | Deleted samples remain absent |

All five original attempts and full answer/content snapshots remained identical.
The four drafts, two annotations, their version association and display
preferences remained identical throughout the deletion journey. The complete
final business snapshot equals the pre-deletion baseline.

Single-record cancellation, clear selection with disabled deletion, confirmation
and selection across rotation, and the two-level Back behavior were exercised.
The confirmation target stayed fixed while rotating and changing font size.
Default and 200% text controls were visible and usable; successful writes exited
management and reported the actual deletion count. Original system font and
rotation settings were restored and read back, and the application was stopped
after verification.

## Inspected screenshots

| Evidence | Screenshot |
| --- | --- |
| Preserved draft and native landscape panes | [Portrait](portrait-draft.png), [landscape](landscape-draft.png) |
| Preserved history | [Portrait](portrait-history.png), [landscape](landscape-history.png) |
| Preserved annotations | [Portrait](portrait-annotations.png), [landscape](landscape-annotations.png) |
| Select all followed by cancellation | [Landscape](select-all-confirm-landscape.png), [portrait at 200%](select-all-confirm-portrait-large-font.png) |
| Empty selection disables deletion | [Portrait at 200%](history-controls-portrait-large-font.png) |
| Fixed single-record confirmation | [Portrait at 200%](single-confirm-portrait-rotated.png), [landscape at 200%](single-confirm-landscape-large-font.png) |
| Exactly two dedicated records selected | [Portrait](batch-selection-portrait.png) |
| Batch confirmation and committed result | [Confirmation at 200%](batch-confirm-landscape-large-font.png), [actual count](batch-deleted-landscape-large-font.png) |
| Original five records after restart | [Restart](history-after-restart.png) |

Raw databases, backups, UI dumps and detailed device logs remain in the ignored
local evidence directory. This report publishes only inspected screenshots,
aggregate results and build provenance. It supports candidate review; integrated
main acceptance follows a separately authorized merge.
