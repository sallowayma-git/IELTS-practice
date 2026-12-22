# Integrated-source evidence

The retained CI records are from
[run 51070112466, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51070112466)
at `5489f4c93d3c00f6530c2a02aab8e6b8119c4346`, with both P2-07 and P2-08 integrated.
They are distinct from the earlier P2-08 candidate evidence.

- [workflow.json](workflow.json) records the 19 successful jobs and their URLs.
- [artifacts.json](artifacts.json) pins the 21 archive IDs, digests, expiry dates
  and counts of extracted files independently compared with each original ZIP.
- [build-info.json](build-info.json), [build.log](build.log), [JVM XML](junit)
  and [Lint XML](lint-results-debug.xml) retain source identity and build results.
- [verification.json](verification.json) records rechecked raw logs, all 15 new
  history methods on each baseline API, six stopped-database comparisons,
  preserved immutable rows after UI reopening and every beta-kit checksum.
- [beta-validation.json](beta-validation.json) is the original kit output. Its
  `physical_upgrade` and `integration_acceptance` fields deliberately remain
  pending: packaging cannot perform either independent acceptance. The separate
  [physical readback](../physical-readback.json), [delivery registry](../deliveries.json)
  and [report completion gate](../README.md#publication-historical-failures-and-completion-gate)
  establish those boundaries without rewriting the raw record.
- `devices/` retains all 13 device reports and their executed instrumentation
  logs. `upgrades/` retains six reports and all 24 instrumentation-stage logs.
- [lifecycle-tests.txt](lifecycle-tests.txt) is the fresh local P2-06 execution
  of all 44 project lifecycle tests. The integrated CI run is linked in the
  main report.

Preparation/diagnostic logs and synthetic emulator database snapshots remain
in the complete Actions archives retained locally. Command entries in each raw
report locate them in those artifacts; this repository subset does not pretend
to contain every diagnostic reference. Physical databases are excluded.

The parent [SHA256SUMS](../SHA256SUMS) covers every retained file except the
checksum manifest itself. Retained text uses the repository's LF line endings;
the original ZIP digests refer to the unchanged downloaded archives. No test
result or raw-log content was rewritten. [The main report](../README.md) gives the interpretation,
historical limitations and remaining exact-main acceptance steps.
