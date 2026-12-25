# Recovery guide evidence map

This map is interpreted with the run identities and results in
[verification.json](verification.json) and the [report](README.md). A scenario
name identifies an entry in `recovery-evidence/recovery-report.json` inside each
API artifact. Each entry retains its original command log or exact database
comparison. The independent verifier rereads raw SQLite, exported ZIP bytes,
checksums and instrumentation output; a status flag alone is insufficient.

Evidence kinds:

- **UI**: this delivery's production UI and system document picker journey.
- **Fault injection**: this delivery's synthetic fixtures, provider/transaction
  failures, controlled operation records, or deliberately interrupted processes.
  These do not describe a fault experienced by the physical tablet.
- **Prior acceptance**: independently accepted P3-02/P3-04 evidence, explicitly
  identified below; it is not counted as a fresh P3-05 execution.

## Guide steps and replacement behavior

| Guide step / conclusion | Kind | Evidence and interpretation |
| --- | --- | --- |
| G1: export persisted state | UI | `source-before-export/` and `source/` contain the stopped database and display preference bytes. `downloads-export` compares all columns before/after export and independently compares `stable-export.zip` with the database. The emulator fixture is already saved; the physical procedure starts from the saved library. |
| G2–G3: use Save and wait for verification | UI | `downloads-export` uses the actual stable exporter and standard Downloads provider, observes **备份已保存并验证**, reads back the actual destination and verifies its package, version, counts, payload checksum and all four tables. `commands/downloads-export-verified.png` retains the result. |
| G4: retain/transfer the original ZIP | UI | Each `preview` pushes the complete exported ZIP, rereads destination bytes and requires identical SHA-256 before selection. The original exported ZIP remains in the artifact. Access controls and an off-device copy are user responsibilities, not an app upload feature. |
| G5: source and local counts | UI | Fresh UI hierarchies assert source **0.2.0（7）**, format **1**, database **2**, and all four counts for both backup and receiver. The `source/` and `different-local/` snapshots must contain different learning data and preferences. |
| G6: both cancellation levels | UI | `preview-and-confirmation-cancel` opens confirmation, chooses **返回核对**, then **取消恢复**. `cancelled/` matches every table and preference byte in `different-local/`. Original picker cancellation is also exercised by the original UI tests. |
| G6–G8: complete replacement, independent restart | UI | `different-local-restore`, `idempotent-restore` and `fresh-install-restore` each compare `*-database/` and `*-restart/` against the exported source, retaining the receiving device's preference bytes. The fresh receiver has four empty tables before restore. The idempotent case repeats the same verified file. |
| Saved answers, scores, marks, content and retained versions | UI | Comparisons use column names and every value, including raw JSON, IDs, timestamps, revisions, relationships and orphan retained versions. Equal row counts alone do not pass. The backup fixture has 1 draft, 1 attempt, 1 annotation and 2 retained article versions. |
| G7–G8 on actual retained user data | UI | [Physical evidence](physical/README.md): fresh export, preview/cancel, confirmed same-source restore and independent restart. All columns and appearance are compared before reopening reading screens; then draft/history/annotation screens are checked in both orientations. Private raw files are not published. |
| Appearance and reachability | UI | `dark-large-font-both-orientations` executes the unchanged `BackupUiTest#backupControlsRemainUsable` and `RestoreUiTest#restoreControlsRemainUsable` at font scale 2.0. They verify enabled/visible controls, rotate the system picker, open confirmation in both orientations and cancel without replacement. Screenshots are under `screenshots/`. |
| Accidental deletion / return to an earlier state | UI | The different receiver and repeated full-replacement paths establish the guide's mechanism: apply an earlier valid backup as a complete replacement. They do not establish deleted-file recovery, selective merge or recovery without a valid backup. |
| Replacement device | UI | `fresh-install-restore` uses a fresh installation on each isolated API receiver. It does not reuse the source database, and it retains the new receiver's appearance settings. Physical hardware migration itself is not separately claimed. |

## Failures, interruptions and retry decisions

| Guide condition | Kind | Evidence and stop/retry boundary |
| --- | --- | --- |
| Picker cancellation and unavailable picker | UI + fault injection | `seed-and-test-provider-export`, `restore-picker-empty-and-failures`, `export-faults` and `restore-coordination`. Cancellations leave learning data unchanged; an unavailable picker does not yield a successful file operation. |
| Provider open/write/readback/corruption failure | Fault injection | `export-provider-failures` uses the original test provider's `open`, `read` and `corrupt` modes, asserts no database changes and verifies a later successful fresh export. `export-faults` separately tests incomplete writes and interruption status without rewriting the old destination. |
| Provider failure while importing | Fault injection | `RestoreUiTest#providerFailurePreservesDataAndEmptyBackupRequiresExplicitConfirmation` asserts that a provider read failure leaves the complete previous snapshot unchanged. Retry requires a readable trusted source. |
| Wrong package / format / database / checksum / truncated ZIP | UI with synthetic invalid inputs | `reject-wrong-package`, `reject-wrong-format`, `reject-wrong-database`, `reject-wrong-checksum`, `reject-truncated`. Each distinct filename is selected through the system picker; transferred SHA-256 matches the retained test input; the corresponding rejection text and unchanged database/preferences are required. The files are test fixtures, not repaired user backups. |
| Archive / manifest / payload limits | UI with synthetic invalid inputs | `reject-oversize-archive`, `reject-oversize-manifest`, `reject-oversize-payload` exceed the respective actual-byte limit by one byte and assert the size message plus no changes. Preserve originals; no splitting, editing or partial import is established. |
| Empty backup | Fault injection through real UI | `restore-picker-empty-and-failures` requires the explicit empty-backup warning and confirmation before clearing all four categories. `transaction-failures` also closes/reopens the empty database. A valid empty backup is destructive after confirmation. |
| Stale preview / changed staging | Fault injection | `RestoreViewModelTest#staleLocalDataRefreshesPreviewAndRequiresAnotherConfirmation`, `#failedImportAndChangedStagingPreserveDataAndPermitRetry`, and `RestoreRepositoryTest#changedPreviewAndInvalidSnapshotNeverOverwriteLocalRecords`. No stale overwrite is allowed; refreshed data requires another explicit decision. |
| Transaction failure and retry | Fault injection | `RestoreRepositoryTest#insertFailureRollsBackEveryDeleteAndInsertion` uses an actual SQLite trigger, verifies complete rollback, removes the injected trigger and successfully retries. |
| Interrupted while reading | Fault injection + independent process | `reading-seed`, `reading-interruption`, `reading-independent-restart`; raw `restore-reading-interrupted.txt`. A real checkpoint is observed, its process is terminated and a new instrumentation process checks every column, unchanged appearance, interrupted-read classification and cleanup. |
| Interrupted before commit | Fault injection + independent process | Corresponding `transaction-*` entries and `restore-transaction-interrupted.txt`. A real four-table replacement inside an uncommitted Room transaction is terminated; the independent process verifies rollback and **未提交**. |
| Interrupted after commit | Fault injection + independent process | Corresponding `committed-*` entries and `restore-committed-interrupted.txt`. The independent process verifies complete target data and **完整一致**, with no automatic replay. The three terminated invocations are explicitly excluded from JUnit pass counts. |
| Operation-marker cleanup fails after commit | Fault injection | `RestoreViewModelTest#cleanupFailureAfterCommitStillReportsSuccessfulRestoration` keeps the successful target state and reports the marker warning. Repeated overwrite is not a cleanup remedy. |
| Temporary-file cleanup fails after commit | Fault injection through production UI | `committed-cleanup-warning` removes write permission from the test-owned staging directory after preview. The app reports success plus **临时文件未能清理**. `committed-cleanup-warning/` has the full target snapshot; permissions are restored/read back, and independent restart cleans staging while preserving data in `cleanup-warning-restart/`. |
| Current data differs from the operation record | Fault injection through production UI | `unknown-operation-state` supplies a synthetic valid operation record matching neither old nor target fingerprints. The actual app displays **当前数据与操作记录不同** and applies no data changes; `unknown-operation-state/` equals `warning-baseline/`. This validates conservative classification, not a recovery method. |
| Unable to classify the previous operation | Fault injection through production UI | `unreadable-operation-record` supplies a malformed private test record, observes **无法核验上次恢复或清理临时文件**, and compares an unchanged snapshot. It does not simulate a corrupt learning database or promise repair. |

## Previously accepted compatibility

| Claim | Kind | Accepted evidence |
| --- | --- | --- |
| beta.3 / code 4 exports can be read by stable | Prior acceptance | [P3-04 acceptance, #35](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/35), original stable [run 51619978853](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853): original beta.3, beta.4 and beta.5 exports restored by stable on API 26/37, six forward paths. |
| Stable files can be read by original beta.4 / beta.5 | Prior acceptance | The same accepted stable run records four reverse paths using fresh original receivers. These are file-format compatibility checks, not APK downgrades. beta.3 has no import UI. |
| Stable upgrade and distribution identity | Prior acceptance + fresh identity verification | [Original artifact verification](original-artifact.json) rechecks run/source, archive digests, all 14 kit entries, app/test APK bytes, packages, versions and certificates. Historical upgrade compatibility remains owned by P3-04; this task does not rebuild or release an APK. |

An absence of a simulated fault is not a success claim. Inaccessible devices,
damaged databases, deleted/overwritten records without a valid backup, and imports
above the supported limits remain outside the recovery promises. The guide's
preservation and stop-retry advice does not turn those cases into tested repair
procedures.
