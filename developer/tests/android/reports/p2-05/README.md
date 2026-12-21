# P2-05 beta build and compatible upgrade

**Status: implementation and verification in progress.** No acceptance is claimed
until the executed evidence below is recorded.

The approved target is `0.2.0-beta.1` (version code 2), retaining the existing preview
package and authorized persistent certificate. [Release notes](RELEASE_NOTES.md)
and [reproduction instructions](UPGRADE.md) define the delivery and test procedure.

The exact original baselines are P1 run 50356874513 (`d823249abd136231cc89224feebe14288b76cb97`)
and P2-04 run 50650915448 (`2616880948f0fdefb30b83a4bdf5c9c4e5b30e06`).
Their hashes and artifact IDs are pinned in `../../upgrade-baselines.json`.
The required matrix is API 26 and API 37 for each baseline, plus a separately
recorded physical-tablet update. Existing 82-execution device coverage is retained.

Build provenance, actual results, inspected screenshots and any failed attempts
will be recorded here after execution. Physical raw databases remain local.
Merge, original-commit publication and independent delivery acceptance are later
checkpoints; no merge authorization is inferred from implementation dispatch.
