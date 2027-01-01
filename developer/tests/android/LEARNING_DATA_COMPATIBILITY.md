# P4-06 learning-data compatibility contract

The approved candidate is **0.3.0-beta.6 / 13**, Room **7**, backup format **6**.
It retains `org.ielts.evo.android.debug` and the authorized preview certificate
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
This delivery verifies integrated compatibility; physical workflow acceptance is P4-07.

## Inventory and boundaries

`learning-data-compatibility.json` inventories every persisted column of all
fourteen learning tables against exported Room schema 7. The inventory maps each
table to its archive category, introduction version and required evidence families.
Single-passage and whole-set drafts/results, annotation versions/anchors, independent
mistake sources/entries/retries, vocabulary snapshots, dictation drafts/results and
vocabulary viewing records all participate in one consistent export and replacement.
Original JSON strings, scores, identifiers, revisions, times and content relationships
are preserved verbatim. Statistics have no stored aggregate cache; verification
recomputes them at the contract's fixed instant and UTC zone from retained records.

`files/datastore/display.preferences_pb` remains local and must survive upgrade,
cancelled/failed restore, successful replacement and restart unchanged. The packaged
reading catalog and dictionary, rebuildable dictionary database, installed TTS voices
and UI-only transient state are not learning backup categories. The local
`files/restore-operation.json` journal and owned export/import staging directories
are recovery machinery: classify an observed interruption, clean owned temporary
files and never replay a completed or interrupted restoration automatically.

## Original binaries and compatibility

All originals remain pinned in `upgrade-baselines.json`, including their source,
Actions run/artifact, archive digest and application/instrumentation APK digests.
P3 stable is run **51619978853**, artifact **17781967836**; accepted P4 beta.5 is
run **52966418958**, artifact **18330905892**. Download originals; never rebuild them.
Both APK signatures must match the authorized certificate before installation.

The accepted backup/database pairs are **1/2, 2/3, 3/4, 4/5, 5/6, 6/7**.
Application version is provenance, not a compatibility boundary. Room schemas 1–6
upgrade through the explicit migration chain to 7; schema 7 retains all fourteen
categories. Earlier formats retain their documented normalization and replacement
warnings. Import validates the original archive before normalization and mutation.
Future versions, invalid pairs, corrupt archives and invalid references are rejected.

The explicit matrix is run on **API 26 and API 37** using disposable emulators:

| Path | Required executions |
| --- | ---: |
| Thirteen original APKs upgraded to the candidate | 26 |
| Nine original export-capable APKs' actual archives imported by the candidate | 18 |
| Candidate format 6 rejected by seven original older receivers | 14 |
| Candidate format 6 successfully restored by original beta.5 | 2 |

Each upgrade compares all original columns and preferences before UI navigation,
after restart, after actual export/empty replacement/restore and after another restart.
Original beta.5 seeds its own fourteen-category data; the candidate reads its saved
archive rather than reconstructing the historical expectation from a current fixture.
Compatible reverse receivers start with different records and preferences. Preview
and cancellation are read-only; confirmation replaces all learning categories and
retains receiver preferences. Older receivers reject before mutation and after restart.

## Integrated evidence

The new gate retains 350 established executions in thirteen configurations, 58
dictation executions, 39 statistics layout executions, 34 statistics storage/recovery
executions and their observed interruption paths. New integrated scenarios separately
exercise fourteen populated, distinguishable before/target categories, stale previews,
provider failures, invalid/future input, empty replacement, late insertion failure,
old-generation writes and actual reading/transaction/post-commit interruptions.
Killed executions are observed interruptions, never passing JUnit tests.

Dispatch `verify_learning_data=true`. The independent verifier requires every named
path and raw passing execution, exact source/APK/signature metadata, archive bytes,
stopped-process database/WAL snapshots, and checkpoint/cleanup evidence. Missing,
duplicate, mismatched, changed or skipped evidence fails the gate. The exact tested
APK is copied into `android-learning-data-kit` with provenance, verification JSON,
raw evidence index, this contract, recovery instructions and checksums. Raw artifacts
and original binaries are retained at least 90 days and independently downloaded
and verified before review. This delivery stops at In Review; merge and integrated
independent acceptance are separately authorized lifecycle steps.
