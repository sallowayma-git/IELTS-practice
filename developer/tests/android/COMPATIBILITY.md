# Reading conversion and scoring compatibility

## Pinned inputs

Inputs are the six upstream packaged JSON payloads under `assets/resource-pack/reading/payloads/` at commit `ca4f15bd497aa5deb17316b5e580ffe456582a87`. Exact copies and the Rust reference scorer are kept in `upstream/`. Each generated asset records its source commit, path and SHA-256. The pack schema is version 1.

| Asset ID | Title | Scored slots |
| --- | --- | ---: |
| p1-high-01 | A Brief History of Tea | 13 |
| p1-high-24 | Rubber | 13 |
| p2-high-09 | Early Approaches to Organisational Design | 13 |
| p2-high-235 | The return of the black-footed ferret | 13 |
| p3-high-229 | All in the family | 14 |
| p3-low-44 | Conformity | 14 |
| Total | | 80 |

Run `python developer/tests/android/convert_reading.py` to regenerate `apps/android/app/src/main/assets/reading/pack.json`. Run with `--check` in CI to reject drift. No conversion occurs on the device and the app contains no HTML renderer.

The converter is deliberately scoped to the audited structures in these six inputs. It converts paragraphs, headings, emphasis spans, question instructions, native options and numbered gap placeholders. It preserves the original exam/group/question IDs and separate display numbers, including payloads whose internal `q1` maps to display number 14. UTF-16 emphasis offsets match Compose strings. It retains all existing question explanations and validates their mapping.

Unsupported tags, malformed structures, missing question/answer/option mappings, incorrect counts and output drift fail the conversion. An explicitly recognized legacy decorative HTML suffix is removed from four passage payloads. Desktop drag/drop instructions are rewritten for native answer selection. Heading matching, matching information, matching categories and word-bank completion use native choice controls; text completion uses text fields. Shared multiple-choice groups use a bounded selection control. Option reuse restrictions apply to shared matching/word banks; independent radio questions can repeat the same answer even when the source group carries `allowOptionReuse: false`.

## Scoring

`ReadingScorer` ports the pinned upstream normalization and comparison rules into independently testable Kotlin. `fixtures/scoring-cases.json` supplies literal normalization/equivalence expectations; unit tests cover the whole pack and shared-choice behavior.

- Whitespace, smart quotes/dashes and surrounding punctuation are normalized. Text comparison ignores ASCII case and punctuation according to the upstream loose comparison.
- TRUE/T/YES/Y, FALSE/F/NO/N, and the supported NOT GIVEN aliases retain upstream equivalence.
- Letter-list scalar answers, set answers and alternative accepted answers retain distinct comparison semantics.
- Empty user answers do not earn credit. A comparison with both answer definitions empty is unscored/unknown rather than correct.
- One multi-select group can occupy multiple scored slots. The scorer aligns selected values against correct slots before comparison, making order irrelevant and preserving partial credit. A repeated selection cannot satisfy two different correct slots.
- Question weights contribute to both the earned and possible totals. The curated pack has 80 one-point slots. No Band estimate is generated.

The stored `Attempt` includes the original draft answers, aligned per-slot comparisons, score, source/version information and a complete content snapshot. Shared-choice review follows the aligned result while the original selections remain in the saved draft snapshot.

## Interoperability boundary

Android uses a versioned Room database, not the desktop SQLite schema. Retained identifiers, content provenance, draft/attempt semantics and the `ReadingRepository` interface form the future interchange boundary. Direct desktop database exchange, synchronization and cross-repository contribution are not implemented in this phase.
