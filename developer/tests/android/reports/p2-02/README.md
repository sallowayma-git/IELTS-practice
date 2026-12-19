# P2-02 implementation verification

**Result: PASS.** The expanded reading pack passed conversion, scoring, build and
emulator verification. This report submits P2-02 for review; PR merge, main-branch
integration verification and issue acceptance remain separate operations.

- Tested branch source: `367c4d992d3bdd7ee999e79be56fb926b13460af`.
- Successful workflow: [Android run 50508495954](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50508495954), executed for [PR #22](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/22).
- Verification date: 2026-12-20 Asia/Shanghai (2026-12-19 UTC in CI).
- Fixed upstream: `sallowayma-git/IELTS-practice` at `ca4f15bd497aa5deb17316b5e580ffe456582a87`.
- Scope: [approved coverage matrix](../../COVERAGE.md) and [versioned manifest](../../coverage.json).
- Machine-readable evidence: [verification.json](verification.json), including every source hash, question group, device profile and APK hash.

The content pack contains **12 passages, 160 scored slots and 160 explanations**,
with four passages in each of P1, P2 and P3. The first six generated assets remain
identical to the frozen Phase 1 pack; the six additions follow the agreed order.
Content schema 1, Room schema 1 and the `ReadingRepository` interface are unchanged.

## Executed checks

| Check | Result | Evidence |
| --- | --- | --- |
| Deterministic conversion and source validation | 21 Python tests passed; current generated artifact | [CI check output](logs/build-checks.txt), [conversion tests](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/367c4d992d3bdd7ee999e79be56fb926b13460af/developer/tests/android/test_conversion.py) |
| Kotlin scoring and practice clock | 11 tests; no failures, errors or skips | [Scoring XML](junit/TEST-org.ielts.evo.android.ReadingScorerTest.xml), [clock XML](junit/TEST-org.ielts.evo.android.PracticeClockTest.xml) |
| Independent scoring fixtures | 28 scenarios across all six additions, including three-choice order, omissions, duplicates and partial credit | [Literal fixtures](../../fixtures/p2-scoring-cases.json), [executed test source](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/367c4d992d3bdd7ee999e79be56fb926b13460af/developer/tests/android/unit/ReadingScorerTest.kt#L37) |
| Android Lint | 0 errors; 9 existing version-update warnings | [Lint XML](lint-results-debug.xml) |
| Debug APK and test APK | Both built successfully | [Build job](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50508495954/job/155847281081) |
| API 26 phone | 18 main tests plus persistence seed and verification | [Main log](logs/api-26-phone-repository-and-ui.txt), [seed](logs/api-26-phone-persist-seed.txt), [verify](logs/api-26-phone-persist-verify.txt) |
| API 37 phone | 18 main tests plus persistence seed and verification | [Main log](logs/api-37.0-phone-repository-and-ui.txt), [seed](logs/api-37.0-phone-persist-seed.txt), [verify](logs/api-37.0-phone-persist-verify.txt) |
| API 37, 200% fonts | Passed, including labeled table cards and reachable submission | [Font log](logs/api-37.0-large-font-large-font-flow.txt), [screenshot](screenshots/api-37.0-phone-large-font-table.png) |
| API 37, 1600 x 1200 window at 160 dpi | Passed; passage and table questions visible together | [Wide-window log](logs/api-37.0-tablet-tablet-flow.txt), [screenshot](screenshots/api-37.0-tablet-table.png) |

There were **42 instrumentation executions** across the four profiles. Each profile
disabled non-loopback network interfaces and verified the absence of a default
route. Expected execution counts are enforced by the device runner. The complete
artifacts are `android-build`, `android-device-26` and `android-device-37.0` in the
successful workflow; [toolchain.txt](toolchain.txt) records the actual build tools.

## Per-passage native-control results

The [native journey test](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/367c4d992d3bdd7ee999e79be56fb926b13460af/developer/tests/android/instrumented/PracticeUiTest.kt#L134)
opens every passage, answers through text fields, radio controls, choice dialogs
or shared-selection controls, submits it and asserts the displayed full score.
Both phone logs above record this test passing. Scoring correctness is separately
checked against independent fixtures, rather than using the native journey as
the scoring oracle.

| Asset ID | API 26 asserted score | API 37 asserted score |
| --- | ---: | ---: |
| p1-high-01 | 13 / 13 | 13 / 13 |
| p1-high-24 | 13 / 13 | 13 / 13 |
| p2-high-09 | 13 / 13 | 13 / 13 |
| p2-high-235 | 13 / 13 | 13 / 13 |
| p3-high-229 | 14 / 14 | 14 / 14 |
| p3-low-44 | 14 / 14 | 14 / 14 |
| p1-medium-20 | 13 / 13 | 13 / 13 |
| p1-medium-33 | 13 / 13 | 13 / 13 |
| p2-low-06 | 13 / 13 | 13 / 13 |
| p2-high-14 | 13 / 13 | 13 / 13 |
| p3-high-15 | 14 / 14 | 14 / 14 |
| p3-low-07 | 14 / 14 | 14 / 14 |

Additional native tests verify repeated paragraph choices, heading-option reuse
restrictions and paragraph labels, the three-choice limit and a 3 / 14 partial
score, and stable 12 / 160 library totals while filtering and searching.
Conversion checks retain all five table column labels, eight source rows, empty
cells, emphasis and numbered gaps. Radio matrices preserve their row prompts and
option letters. Unsupported or merged tables, incorrect hashes, missing or
duplicate mappings and stale generated output fail validation.

## Snapshot compatibility

| Scenario | Verified behavior | Source and execution evidence |
| --- | --- | --- |
| Frozen six-passage content followed by the expanded catalog | Original content objects decode identically; saved draft answers, marks, pane, question and passage positions, and duration survive | [Frozen fixture](../../fixtures/phase1-pack.json), [separate-process tests](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/367c4d992d3bdd7ee999e79be56fb926b13460af/developer/tests/android/instrumented/ProcessPersistenceTest.kt#L22), both phone persistence logs |
| Same ID with changed text, answer, explanation and source hash after database reopen | Existing draft retains its original asset and scores its original FALSE answer as correct; a new draft uses the revised TRUE key and scores FALSE as incorrect | [Content replacement test](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/367c4d992d3bdd7ee999e79be56fb926b13460af/developer/tests/android/instrumented/RoomReadingRepositoryTest.kt#L74), both main device logs |
| Existing history after catalog replacement and new submissions | Original attempt, score, answers and content/source snapshot remain exactly equal; history is not regraded | Same Room and separate-process tests and logs |
| Independent processes and reinstall | Seed frozen content, force-stop, run `adb install -r`, then compare complete persisted draft, asset and attempt snapshots | Both persistence seed/verify logs |

This tests content compatibility using test-only frozen assets and a same-ID
replacement fixture. It does not claim an upgrade between two distributed product
versions or physical-device acceptance; those remain within the later P2 scope.

## Artifact integrity and visual evidence

- App APK SHA-256: `5ad9e79cd8eb537c525b4b0f5a1af85c8787659859fa8b16f5025c1e8a32de43` (12,780,485 bytes).
- Test APK SHA-256: `edc9933766c0ab268a57f088b25dee4e9b9c91f8eff8b907a74f56d537e44b69`.
- Pack SHA-256: `81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef`.
- `apksigner verify --print-certs` passed. The PR uses an ephemeral Android Debug certificate with SHA-256 `aafe8596d052161d769187cc8ed89a55dd9e9abe599ffb8685af6bdcb033b777`.
- The pack inside the app APK matches the checked-in output byte-for-byte. The exported Room schema matches the versioned schema. The frozen Phase 1 fixture is present in the test APK and absent from the app APK.

Unedited screenshots were inspected for [API 26 phone](screenshots/api-26-phone-table.png),
[API 37 phone](screenshots/api-37.0-phone-table.png),
[200% fonts](screenshots/api-37.0-phone-large-font-table.png) and
[the wide window](screenshots/api-37.0-tablet-table.png).
Column labels remain attached to their values. Large text wraps within the card
and longer cards remain vertically scrollable; submission remains reachable.

The original [Phase 1 report](../phase-1/README.md) is retained unchanged. This
evidence report was added after the tested implementation and does not alter the
APK or imply authorization to merge PR #22 or close issue #7.
