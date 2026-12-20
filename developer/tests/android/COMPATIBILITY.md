# Reading conversion and scoring compatibility

## Pinned inputs

Inputs are the twelve upstream packaged JSON payloads under `assets/resource-pack/reading/payloads/` at commit `ca4f15bd497aa5deb17316b5e580ffe456582a87`. Exact copies and the Rust reference scorer are kept in `upstream/`. The approved [coverage matrix](COVERAGE.md) and `coverage.json` pin their order, source hashes, metadata and question/group mappings. Each generated asset records its source commit, path and SHA-256. The pack schema remains version 1.

| Asset ID | Title | Scored slots |
| --- | --- | ---: |
| p1-high-01 | A Brief History of Tea | 13 |
| p1-high-24 | Rubber | 13 |
| p2-high-09 | Early Approaches to Organisational Design | 13 |
| p2-high-235 | The return of the black-footed ferret | 13 |
| p3-high-229 | All in the family | 14 |
| p3-low-44 | Conformity | 14 |
| p1-medium-20 | The Development of Plastics | 13 |
| p1-medium-33 | The Pyramid of Cestius | 13 |
| p2-low-06 | Biomimicry | 13 |
| p2-high-14 | Should space be explored by robots or by humans | 13 |
| p3-high-15 | Whale Culture | 14 |
| p3-low-07 | Star Performers | 14 |
| Total | | 160 |

Run `python developer/tests/android/convert_reading.py` to regenerate `apps/android/app/src/main/assets/reading/pack.json`. Run with `--check` in CI to reject drift. No conversion occurs on the device and the app contains no HTML renderer.

The converter is deliberately scoped to the audited structures in these twelve inputs. It converts paragraphs, headings, emphasis spans, question instructions, native options and numbered gap placeholders. It preserves the original exam/group/question IDs and separate display numbers, including payloads whose internal `q1` maps to display number 14. UTF-16 emphasis offsets match Compose strings. It retains all existing question explanations and validates their mapping. The original six converted assets remain identical to the frozen `fixtures/phase1-pack.json` baseline.

Rectangular text tables become labeled native row cards using the existing `ContentBlock` fields and `kind: table_row`. Captions, column labels, empty cells and numbered gaps are retained. Radio matrices become native option cards with their original prompts and letter choices. Merged cells, nested tables and ambiguous/missing mappings fail conversion. Source `kind` labels are preserved separately from semantic coverage; a radio matrix labeled `table_completion` is not counted as text table completion. Frequencies follow payload metadata, not legacy asset filenames.

Unsupported tags, malformed structures, missing question/answer/option mappings, incorrect counts and output drift fail the conversion. An explicitly recognized legacy decorative HTML suffix is removed from four passage payloads. Desktop drag/drop instructions are rewritten for native answer selection. Heading matching, matching information, matching categories and word-bank completion use native choice controls; text completion uses text fields. Shared multiple-choice groups use a bounded selection control. Option reuse restrictions apply to shared matching/word banks; independent radio questions can repeat the same answer even when the source group carries `allowOptionReuse: false`.

## Scoring

`ReadingScorer` ports the pinned upstream normalization and comparison rules into independently testable Kotlin. `fixtures/scoring-cases.json` supplies literal normalization/equivalence expectations; unit tests cover the whole pack and shared-choice behavior.

`fixtures/p2-scoring-cases.json` independently records the six additions' reviewed upstream answer vectors and per-slot expected results. Cases include full, blank, wrong and partial answers, plus three-choice reversal, omission and duplication. Python checks compare these vectors with the pinned source; Kotlin runs them against the generated pack.

- Whitespace, smart quotes/dashes and surrounding punctuation are normalized. Text comparison ignores ASCII case and punctuation according to the upstream loose comparison.
- TRUE/T/YES/Y, FALSE/F/NO/N, and the supported NOT GIVEN aliases retain upstream equivalence.
- Letter-list scalar answers, set answers and alternative accepted answers retain distinct comparison semantics.
- Empty user answers do not earn credit. A comparison with both answer definitions empty is unscored/unknown rather than correct.
- One multi-select group can occupy multiple scored slots. The scorer aligns selected values against correct slots before comparison, making order irrelevant and preserving partial credit. A repeated selection cannot satisfy two different correct slots.
- Question weights contribute to both the earned and possible totals. The curated pack has 160 one-point slots. No Band estimate is generated.

The stored `Attempt` includes the original draft answers, aligned per-slot comparisons, score, source/version information and a complete content snapshot. Shared-choice review follows the aligned result while the original selections remain in the saved draft snapshot.

The content pack remains schema 1 and `ReadingRepository` is unchanged. Room schema 2 adds versioned passage annotations through an explicit 1-to-2 migration; exported schema 1 remains the migration fixture. Migration tests compare every existing draft and attempt column and then exercise the migrated repositories. Content-update tests reopen a database with changed text, answers, explanations and source hashes: existing drafts retain their original content and scoring, old history remains immutable, and new drafts use the new catalog. Separate instrumentation processes seed the frozen six-passage fixture and annotations and verify them after force-stop and reinstall. This persistence evidence is separate from P2-05's distributed-build upgrade acceptance.

Annotations use a separate `AnnotationRepository`. A content version includes asset ID, content schema, source SHA-256 and the serialized rendered passage blocks, so converter changes are distinguishable even when upstream bytes stay unchanged. Source commit changes alone do not invalidate an unchanged passage. One retained asset snapshot serves all annotations in a version. A block index, UTF-16 range and exact quote anchor each annotation; identical ranges are unique, partial overlaps are allowed, and invalid/split-surrogate ranges are rejected. Updates and deletion check the original revision, preventing stale edits or resurrection after deletion. Other versions remain independently accessible from the annotation list and never change a draft or regrade history.

## Interoperability boundary

Android uses a versioned Room database, not the desktop SQLite schema. Retained identifiers, content provenance, draft/attempt semantics and the `ReadingRepository` interface form the future interchange boundary. Direct desktop database exchange, synchronization and cross-repository contribution are not implemented in this phase.
