# P2-02 reading coverage

This matrix was approved before expanding the pack in [issue #7](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/7).
The target is **12 passages, 160 scored slots and 160 explanations**, with four
passages in each of P1, P2 and P3. Preserve the first six assets in their existing
order, then append the six additions in the order below.

All inputs come from `sallowayma-git/IELTS-practice` at
`ca4f15bd497aa5deb17316b5e580ffe456582a87`. `coverage.json` pins the source paths,
SHA-256 hashes, metadata, question IDs, display numbers and group coverage. The
original payload is authoritative for frequency; an ID's legacy frequency label
does not override current payload metadata.

| Asset ID | Slots | Source group kinds (in order) | Actual question coverage / structure |
| --- | ---: | --- | --- |
| p1-high-01 | 13 | matching, matching | Heading bank; country matching |
| p1-high-24 | 13 | true_false_not_given, summary_completion | Judgment radios; text summary |
| p2-high-09 | 13 | multi_choice x4, matching | Four two-selection banks; people matching |
| p2-high-235 | 13 | sentence_completion, matching, matching | Sentence gaps; dates and paragraph matching |
| p3-high-229 | 14 | yes_no_not_given, single_choice, summary_completion | Judgment and single-choice radios; summary word bank |
| p3-low-44 | 14 | yes_no_not_given, summary_completion, sentence_completion | Judgment radios; text summary and notes |
| **p1-medium-20** | **13** | table_completion, true_false_not_given | **Five-column text table; judgment radios** |
| **p1-medium-33** | **13** | true_false_not_given, short_answer | **Judgment radios; sectioned notes** |
| **p2-low-06** | **13** | table_completion, matching, summary_completion | **Paragraph radio matrix; reusable researcher options; text summary** |
| **p2-high-14** | **13** | matching, multi_choice, summary_completion | **Paragraph-keyed heading bank; two-selection bank; text summary** |
| **p3-high-15** | **14** | yes_no_not_given, summary_completion, multi_choice, table_completion | **Judgment radios; text summary; three-selection bank; paragraph radio matrix** |
| **p3-low-07** | **14** | table_completion, sentence_completion, true_false_not_given | **Paragraph radio matrix; short answers; judgment radios** |

## Conversion and presentation contract

Keep source group kinds and actual semantic coverage separate. For example, the
three new paragraph matrices are labeled `table_completion` upstream, the notes
in Cestius are labeled `short_answer`, and Star Performers' short answers are
labeled `sentence_completion`. Completion checks must follow actual controls
and audited structures rather than suffix matching on these labels.

Convert the Plastics table into one native row card per source row. Each card
retains all five column labels, cell order, empty cells, emphasis and numbered
gaps; retain the table caption. Use the existing text answer cards below the
context. Radio matrices become native question/option cards, preserving the row
prompt, letter options and permitted reuse. Resolve heading paragraphs through
their explicit question/paragraph association. Unsupported or ambiguous input
must fail conversion, including non-rectangular tables and merged cells.

Use existing schema-1 `ContentBlock` fields with `kind: table_row` for row cards;
do not change the Room schema or snapshot serialization contract. Library totals
come from the full pack and do not change when filtering or searching.

## Required evidence

- Verify pinned source hashes, exact coverage, complete answer/explanation
  mappings, deterministic generation and unchanged output for the original six.
- Independently pin scoring inputs and expected results for every addition,
  including blanks, wrong answers, partial credit and three-choice ordering,
  omissions and duplicates.
- Preserve old draft/attempt snapshots after catalog replacement, database
  reopen and process/reinstall checks. A changed answer key must not regrade old
  history or change the content used by an existing draft.
- Run Python, JVM, lint, APK builds and all twelve native practice journeys on
  API 26 and API 37. Check table cards with 200% fonts and a wide window.

The original Phase 1 report remains historical evidence. This coverage agreement
does not accept P2-02 or authorize a PR merge; record actual validation separately.
