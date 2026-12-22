# IELTS EVO 0.2.0-beta.2 — internal reading beta

Version code: **3**. Package: `org.ielts.evo.android.debug`.
The accompanying `build-info.json` identifies the exact tested source, CI run,
APK hashes and authorized preview certificate. `validation.json` records the
executed device and original-APK upgrade matrix.

## Included

- Single-record deletion and a history management mode with multi-selection,
  select all / clear selection, irreversible-deletion confirmation and retry.
- History totals and per-passage practice counts update after successful storage.
  Failed or canceled deletion preserves records; completed deletion survives restart.
- Independent drafts, answers, other history and versioned passage annotations
  remain available, including an older passage whose only attempt was deleted.
- The existing twelve passages / 160 scored positions, annotations and P2-07
  native-density tablet landscape adaptation remain included.
- Compatible updates from the original distributed P1, P2-04 and accepted P2-05
  packages are verified on API 26 and API 37.

## Boundaries

History stays newest-first. Filtering, custom sorting, archiving and recovery of
intentionally deleted attempts are not included. The delete dialog names the
selected record or record count and explicitly explains the irreversible action.
Unsubmitted answers and passage annotations are not deleted with history.

This is an internal Debug-signed build, not a store release. The existing package,
preview certificate and Room schema 2 remain unchanged; the explicit schema 1-to-2
migration remains supported. No Internet permission is added and formal release
signing authority is unchanged. Follow UPGRADE.md without uninstalling or clearing
data. PR APKs use an ephemeral signer and cannot update the authorized preview.

The internal beta kit is packaged only after 131 required device executions and
six original-APK upgrade paths pass. Physical-device evidence and independent
main acceptance are recorded separately in issue #27. A kit is not phase acceptance.
Actions artifacts expire after 90 days; retain the complete kit for later verification.
