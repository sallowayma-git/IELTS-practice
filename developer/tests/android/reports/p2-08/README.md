# P2-08 history management and beta.2 candidate

This candidate delivers single-record deletion, multi-select deletion, select all
and clear selection for [P2-08 / #27](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/27).
It retains newest-first history, existing reading behavior and the integrated
P2-07 landscape improvements. The internal version is **0.2.0-beta.2 (3)**.
[PR #30](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/30) is the independent
implementation review; merging and accepting the delivery remain separate steps.

## Tested source and artifacts

Implementation started from remote main
`c7cea4ac09aea6f9649b038284f4f8d283463ecb` on the issue-linked branch
`phase2/history-management`. The signed application/test implementation is
`b1b20e58dc6af5d38b9e6c2b149fbc2ceb5746f5`; the signed physical-verifier refinement is
`4cb50c1c44efa1e652d127cf6ed3be5961a3d2c0`.

The final trusted candidate is
[Android run 51055913878, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51055913878)
at `4cb50c1c44efa1e652d127cf6ed3be5961a3d2c0`. The earlier complete run
[51052502976](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51052502976)
also passed, and its application/test APK bytes match the final candidate. The
physical tablet exercised those exact application bytes.

| Artifact | SHA-256 |
| --- | --- |
| Application APK / `IELTS-EVO-0.2.0-beta.2.apk` | `f61782fa33745a2769aeea2a4462a5d1caf67be9395dbc09cb78cb084d64ff39` |
| Instrumentation APK | `cee93d61db103a11712c74512fc1ce7901f6071978e307b4cc3be86c844f2926` |
| Authorized preview certificate, both APKs | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |
| Packaged reading content | `81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef` |

[Build provenance](ci/build-info.json), [independently checked results](ci/verification.json)
and [artifact registry](ci/artifacts.json) bind the evidence to that source/run.
The `android-beta-kit` artifact contains the tested APK, checksums, provenance,
release notes and standalone upgrade helpers. Packaging passed only after all
131 required device executions and six upgrade paths succeeded. Its APK was
compared with the build artifact and every kit checksum was checked.

## Behavior and persistence

Each history card has a separate delete action; management exposes checkboxes,
selection count, select/clear all and delete selected. Single confirmation names
the title/time; batch confirmation names the record count. Both explain that
deletion is irreversible and that drafts, other history and annotations remain.
Confirmation holds a fixed ID set. Selection includes offscreen records but does
not grow when another record appears.

ViewModel state preserves selection and confirmation across rotation/Activity
recreation. Back dismisses confirmation before leaving management. Leaving
history clears selection; process restart reloads history without a pending
deletion. Duplicate confirmation and application navigation are blocked during
the write. Failed writes retain selection and confirmation for retry, cancellation
does not write, and success reports the actual affected count. Lists and practice
counts update only from committed Room flows.

The repository deletes at most 900 IDs per SQL statement inside one transaction.
Empty and missing IDs are idempotent; a later-batch failure rolls back earlier
batches. Only attempt rows are deleted, including their embedded answers/review
snapshots. Room schema **2**, existing migrations, draft rows and annotation
tables remain unchanged. Old draft saves/submissions cannot resurrect deleted
attempts or replace a newer draft. An annotation's independently retained older
snapshot remains accessible through other versions after its last attempt is
deleted. The settings version now comes from generated build information.

## Executed checks

| Check | Result |
| --- | --- |
| Content conversion | 12 passages / 160 scored positions; packaged-content hash unchanged |
| Python support/content suite | 66 passed |
| Project lifecycle suite | 44 passed |
| JVM suite | 14 executed, zero skipped/failing |
| Android Lint | Zero errors; nine warnings |
| Debug app and instrumentation assembly | Passed |
| API 26 baseline and phone adaptation | 43 + 4 executions passed |
| API 37 baseline, enlarged text and wide window | 43 + 3 + 3 executions passed |
| API 37 phone/compact/tablet adaptations | 20 executions passed across five profiles |
| API 37 boundary transitions | 5 executions passed |
| API 37 native tablet at 100% / 200% | 5 + 5 executions passed |
| Original-APK upgrades | Six paths passed; 24 additional instrumentation executions |
| HONOR ELN-W09 | Same-certificate upgrade, preserved data, dedicated sample deletion and restart passed |

The 15 new history test methods ran on **both API 26 and API 37**: four repository,
four ViewModel, four UI, and three ordered separate-process stages. The additional
profiles also execute the dark history journey. Raw instrumentation logs were
checked for exact completion counts, every new method, failure/skip markers and
matching source/APK metadata. The existing practice, annotation and P2-07 native
window checks remain required. Relevant original logs, device/upgrade reports,
JVM XML and Lint output are retained under [ci](ci).

Coverage includes single/multiple/empty/missing IDs, 901-record deletion and
cross-batch rollback, reopened databases, old/new content versions, stale saves
and submissions, cancellation, retry, duplicate clicks, delayed flow publication,
selection and confirmation across recreation/rotation, Back/navigation, counts,
deleting the last record and access to retained archived annotations.

## Compatible upgrades and physical evidence

The upgrade matrix uses the original application and instrumentation APKs from
P1, P2-04 and accepted P2-05 on API 26 and API 37. The P2-05 registry pins
[run 50784896286](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50784896286),
original `android-build` artifact `17430703530`, source
`eeda35c0574ee512f41b8cf54359744b708375a2`, the archive digest and both APK digests.
No historical app is rebuilt. Each old APK seeds its own original data; comparison
checks every business field after upgrade and restart, then the UI reopens the
draft, history and annotations. Downloaded snapshots and raw instrumentation
were independently rechecked for all six paths.

The [physical report](physical/README.md) records the actual installed P2-07
baseline and 15 inspected screenshots. Its history counts were
**5 → 8 → 8 after cancel → 7 after single delete → 5 after batch delete → 5 after restart**.
Only three new UI-created samples were deleted. Four existing drafts, five
attempts, two annotations and their version association remained intact.
Private databases and raw device dumps remain local; only inspected screenshots
and aggregate comparisons are published.

## Delivery boundary

This report supports candidate review. Filtering, custom sorting, archiving and
undo are outside the approved scope. Package identity, preview signing and formal
release-signing authority remain unchanged. See [release notes](RELEASE_NOTES.md)
and the [upgrade procedure](UPGRADE.md).

After a separately authorized merge, verify integrated main, original signed
commit publication through Source-to-Base and applicable device evidence before
recording independent issue acceptance. P2-06 and phase closure remain separate.
Historical P1/P2-04/P2-05/P2-07 reports are retained unchanged. Actions artifacts
expire after 90 days; retain the complete beta kit locally for later verification.
