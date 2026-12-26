# P3-06 stable reading acceptance review

The five implementation deliveries of P3 are independently accepted. This report
collects their acceptance records and rechecks the original stable distribution,
the final integrated application's regression results and its exercised recovery
guide for [P3-06 / #37](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/37).

**This is the report-review checkpoint. P3-06 and the P3 phase are not accepted or
closed by this report.** A separately authorized report merge must be followed by
fresh exact-main verification and independent acceptance. The parent and milestone
remain open until those gates complete.

## Source and evidence boundaries

The current integrated application source is
[`ff72667e47714411bc21d10ffdabafc40c093025`](https://github.com/k-undurkhaan-2/EVO-in-Android/commit/ff72667e47714411bc21d10ffdabafc40c093025).
Its application and instrumentation APKs are byte-identical to the independently
accepted original stable distribution from source
`98b4527526d850d61867a22e5509ae286bc94513`. The changes between those sources add
the recovery guide and its exercises; application code and build inputs are
unchanged. This report adds verification tooling and evidence, with no application
API, behavior, version, package, signer, database or backup-format change.

The operator selected retained-evidence rechecking before review and complete new
verification after the separately authorized merge. The checks below reread live
run/artifact metadata, original archive bytes, extracted files, raw logs, SQLite
columns and actual exported ZIPs. They are new evidence verification, **not new
emulator or physical executions**. The machine-readable entry point is
[verification.json](verification.json).

| Evidence | Exact source and run | Independently rechecked result |
| --- | --- | --- |
| Accepted stable distribution | `98b4527`; [51619978853](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853), attempt 2 | All 31 jobs; 219 device JUnit executions; 14 original-APK upgrades; 6 forward and 4 reverse backup paths; stable kit |
| Integrated main regression | `ff72667`; [51739121355](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51739121355), attempt 1 | Build and 11 device jobs; 219 JUnit executions across 13 profiles; exact original application and test APK identities |
| Integrated recovery guide | `ff72667`; [51739231717](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51739231717), attempt 1 | API 26/37 each: 33 scenario records, 30 JUnit passes and 3 separately observed process terminations with restart checks |

Stable and main regression each have six intentional process terminations with
independent restart verification, separate from their 219 JUnit passes. The guide's
66 scenario records, 60 JUnit passes and six terminations use different units and
are not added together. The two 219-execution results also describe separate
historical runs, not additional test coverage.

## Delivery acceptance and relationships

The roadmap, native phase hierarchy, milestone and Project identify six required
delivery leaves and no additional P3 delivery. Five are accepted; this acceptance
delivery is the sixth. Parents and PRs do not add delivery credit.

| Delivery | Independent acceptance | Final evidence coverage |
| --- | --- | --- |
| [P3-01 / #32](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/32) | `a92578d`; [PR #38](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/38) | Consistent four-table export, provenance/integrity, cancellation/failure and original beta.3 compatibility |
| [P3-02 / #33](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/33) | `1a73ea4`; [PR #39](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/39), [#40](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/40) | Bounded validation, preview/confirmation, atomic complete replacement, rollback, stale-save isolation and interruption recovery |
| [P3-03 / #34](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/34) | `e0ee89f`; [PR #41](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/41) | Empty/populated schema migrations, every-column upgrades, actual forward/reverse backup exchange and restart |
| [P3-04 / #35](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/35) | `98b4527`; [PR #42](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/42) | Original internal stable kit, fourteen upgrades, six/four compatibility paths, physical upgrade and exact-APK packaging |
| [P3-05 / #36](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/36) | `ff72667`; [PR #43](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/43) | Formal guide, real production export/restore, failures/interruptions, dark/200% text, fresh receiving installation and preserving HONOR recovery |
| [P3-06 / #37](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/37) | Pending report merge and exact-main verification | Collect acceptance, verify final integration, then complete controlled phase closure |

[deliveries.json](deliveries.json) preserves each exact roadmap criterion,
dependency, live state, acceptance-text digest and evidence URLs. Primary
acceptance runs were checked against their accepted source and successful result.
Native parent/dependency relationships and [bidirectional Development
links](native-links.json) were read back. All six implementation PRs are merged
and their merge commits are ancestors of the integrated source. The [read-only
Project audit](project-audit.json) has no findings and records the 5/6 checkpoint.
Historical references to later deliveries being Backlog remain historical facts.

The report is submitted as [PR #44](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/44),
with its native Development link to #37 verified in both directions. It is the
sole open P3 PR at this review checkpoint; P3 remains In Progress with five of
six deliveries accepted and milestone 3 open.

## Raw verification and stable identity

[Stable verification](stable-verification.json) checks the complete accepted
matrix, original historical APK archives, APK signatures, all 14 kit checksum
entries, build provenance and every raw source/restore/restart comparison.
Fourteen upgrades use original P1, P2-04, P2-05, beta.2, beta.3, beta.4 and beta.5
APK pairs on API 26/37; none is rebuilt. Every path exports upgraded data,
replaces it, restores the actual file and verifies an independent restart.
Actual beta.3/4/5 exports restore in stable; stable exports restore in original
beta.4/5 receivers installed on fresh emulators, without an APK downgrade.

[Main regression verification](regression-verification.json) requires all 13
profile reports and raw successful instrumentation logs, 39 JVM tests with no
failure/error/skip, zero Lint errors and the exact source/APK association. The
build log contains 98 Android Python tests and 12 passages / 160 scored positions.
Its three dispatch-only jobs (upgrade, backup compatibility and packaging) are
explicitly skipped; their coverage comes from the separate accepted stable run.
Both builds retain 14 existing Lint warnings. The stable source had 88 Python
tests; the additional guide checks account for the current 98-test inventory.

[Guide verification](guide-verification.json) rechecks archive identity, every
extracted byte, actual invalid/exported ZIPs, all four tables and local appearance
before/after replacement and restart. It retains failure/empty/stale-preview,
rollback/retry, cleanup-warning and observed process-interruption evidence from
the unchanged original stable APKs. See the [formal guide](../../../../../apps/android/RECOVERY.md)
and [step-to-evidence map](../p3-05/EVIDENCE.md) for production versus controlled
fault-injection boundaries and unsupported recovery cases.

| Stable identity | Value |
| --- | --- |
| Package / version | `org.ielts.evo.android.debug`; `0.2.0`, code `7` |
| Room / backup | Schema `2`; `evo-learning-backup` format `1` |
| Application APK SHA-256 | `26ab6a00fa412a757309daa152bf59125a77330c7769b4d9ca86810420d7ad29` |
| Instrumentation APK SHA-256 | `59e5e6f883621358b245a1d8799557bf64878ce3d6e1b6859e48b05952724f3a` |
| Authorized preview certificate SHA-256 | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |
| Recovery guide SHA-256 | `82001e892bb8e8f3f78a08341a1be36e213d235934da005554d3e56bc152212d` |

The [original stable kit](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853/artifacts/17783675980)
remains the accepted distribution. Its archive SHA-256 is
`b1579ace7b8471b58d1b4a8cf7d899c0a1b0771452b6babc1c8d6ff154d92b80`.
The workflow retains evidence for 90 days, anchored to workflow creation; the
original kit expires on `2027-03-24T16:13:16Z`. Original archives and independently
checked extracted bytes remain in local storage. [SHA256SUMS](SHA256SUMS) binds the
bounded report bundle. No new stable distribution is generated for this review.

## Physical evidence, publication and historical failures

The accepted [P3-04 physical upgrade](../p3-04/physical/verification.json) is bound
to the identical stable application bytes. The [P3-05 preserving recovery](../p3-05/physical/README.md)
was recorded on 2026-12-25 on HONOR ELN-W09 / API 33. A new read-only
[retained-file recheck](physical-recheck.json) verifies the actual stored database,
actual exported ZIP, all columns after export/cancellation/restoration/restart,
the retained installed APK and the six recorded orientation/UI checks.

The preserved dataset has four drafts, five attempts, two annotations and one
article-version row. Exact comparisons precede UI navigation that can advance
draft timers/revisions/scroll state. No device interaction, new screenshot or new
physical exercise is claimed. Real databases, ZIPs, identifiers, UI trees and
screenshots remain local; only sanitized results are committed.

[Publication verification](publication.json) compares every P3 commit after
accepted P2 `c0fcf7b45cb95a2ad00b48671ef9b3ba08274c8a` between Source and Base:
SHA, tree, parents, author/committer metadata, message, signature and signed payload
are identical, and GitHub verifies the signatures in both repositories. Source
main and Base/EVO-in-Android point to `ff72667e47714411bc21d10ffdabafc40c093025`;
[publication run 51739121327](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51739121327)
succeeded. This does not include the unmerged P3-06 report commits.

The accepted stable run's first API 37-to-beta.5 receiver attempt failed when a
fresh system-picker hierarchy was unavailable. The full path passed on a fresh
emulator with unchanged APKs and checks; its original failed archive is retained
separately. P3-02's picker follow-up and P3-05's earlier exercise/compact-large-font
failures remain recorded in their original reports and PRs. No failed, cancelled,
skipped or interrupted invocation is relabeled as a passing JUnit execution.
No root-cause fix is claimed for the P3-05 transient annotation visibility failure.

## Reproduction

Use Python 3.12+, authenticated local `gh`, JDK 17 and Android build-tools 37.0.0.
Set `JAVA_HOME`, `ANDROID_HOME` and UTF-8 Python I/O. Run from the repository root.
Use new output paths; the verification entry points make only GitHub reads and
do not install, start, stop or modify an application/device.

```sh
python developer/tests/android/reports/p3-04/download_evidence.py --run 51619978853 --output artifacts/p3-06/stable
python developer/tests/android/reports/p3-04/download_evidence.py --run 51739121355 --output artifacts/p3-06/regression
python developer/tests/android/reports/p3-04/download_evidence.py --run 51739231717 --output artifacts/p3-06/guide
python developer/tests/android/reports/p3-04/verify_evidence.py --artifacts artifacts/p3-06/stable --run 51619978853 --lifecycle-run 51619925213 --source 98b4527526d850d61867a22e5509ae286bc94513 --channel stable --output artifacts/p3-06/stable-recheck.json
python developer/tests/android/reports/p3-06/verify_evidence.py regression --artifacts artifacts/p3-06/regression --run 51739121355 --source ff72667e47714411bc21d10ffdabafc40c093025 --expected-python-tests 98 --output artifacts/p3-06/regression-recheck.json
python developer/tests/android/reports/p3-06/verify_evidence.py guide --artifacts artifacts/p3-06/guide --run 51739231717 --source ff72667e47714411bc21d10ffdabafc40c093025 --output artifacts/p3-06/guide-recheck.json
python developer/tests/android/reports/p3-06/collect_acceptance.py --source ff72667e47714411bc21d10ffdabafc40c093025 --output artifacts/p3-06/live-snapshot
python developer/tests/android/reports/p3-06/test_verifier.py -v
python developer/tests/android/convert_reading.py --check
python -m unittest discover -s developer/tests/android -p 'test_*.py' -v
python -m unittest discover -s developer/project -p 'test_*.py' -v
```

After this report PR exists, pass `--report-pr NUMBER` to `collect_acceptance.py`
to verify that its sole open phase PR has a bidirectional native issue link.
The collector is intentionally a review-stage snapshot and refuses completed
phase state or a changed source. After closure, use `projectctl.py audit` for
the final state instead. On the machine retaining the private HONOR session:

```sh
python developer/tests/android/reports/p3-06/verify_physical.py --private-root artifacts/p3-05/honor --output artifacts/p3-06/physical-recheck.json
```

The stable checker keeps its historical default of 88 Python tests. New source
checks must pass the exact reviewed inventory with `--expected-python-tests 98`.
The six focused contract tests cover old/current counts, mismatches, missing or
multiple summaries, missing content verification and invalid argument values.
They run separately; the existing Android inventory remains 98 tests.

## Independent acceptance after separately authorized merge

1. Verify the reviewed tree and resulting main, then wait for ordinary Android
   checks and Source-to-Base publication. Pin every following run to that exact
   main SHA and verify its returned `headSha`.
2. Dispatch Android with `verify_stable=true`, Stable recovery guide and Project
   management checks. Require the complete 31-job stable matrix, both guide jobs
   and 44 lifecycle tests. Recheck downloaded raw artifacts with the commands
   above, using the new run/source values and `--expected-python-tests 98`.
   The stable packager copies the exact tested APK; verify all 14 checksum entries.
3. Require original stable APK and guide identities to remain unchanged for reuse
   of the physical and original-artifact guide evidence. A mismatch, new product
   defect or missing required evidence blocks acceptance and needs a separately
   agreed resolution. Preserve all failed attempts and their original outcomes.
4. Verify original-commit publication for every new report/merge commit. Record
   immutable report, CI, artifact and publication URLs after `<!-- evo-acceptance -->`
   in #37, then close that delivery as completed and set its Project status Done.
5. Recheck all required/additional phase deliveries, dependencies and open PRs.
   Move P3 to In Review and use `projectctl.py close-phase P3 --evidence` with the
   immutable merged report and final acceptance evidence. Read back six of six
   accepted deliveries, P3 Done, closed milestone 3 and a clean audit. Preserve
   the existing schedule and P4's undispatched state.
