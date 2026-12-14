# Building a castle paragraph translations (#351)

This correction supplies nine complete Chinese body-paragraph translations for `p1-medium-247` on `opensource`. The English exam asset, question controls, question order, displayed numbers, all 13 answers and all 13 existing question explanations remain unchanged. No consumer code or bank manifest is changed.

## Provenance and review

The maintained source is [`../data/reading-passage-translations/p1-medium-247.json`](../data/reading-passage-translations/p1-medium-247.json). Codex authored and checked these translations against the committed English at `7eaa4213bb5c4c20a90fcbbf331e79c09d5ccfa8` on 2026-12-14. No matching full-translation source was recovered from the checked-in assets and import evidence. These are newly authored translations, not recovered publisher translations; no independent human review is claimed.

The nine body paragraphs exclude the `READING PASSAGE 1` heading, exam instruction and article title. A title unit is included in the maintained sidecar to satisfy the existing `translated_passage_notes` coverage contract, but is omitted from `passageNotes`. The generated notes retain the complete English text, its SHA-256 and a source-unit ID.

The sidecar's `p-1` through `p-9` block IDs describe local reader blocks in the committed body order. They are not represented as original upstream block IDs. The source passage identity remains `passage.castle`.

| Body paragraph / reader ID | Note label | English opening | Meaning and boundaries checked |
| --- | --- | --- | --- |
| 1 / `p-1` | Paragraph A | Guédelon is no ordinary building site. | Sounds and setting; 1229 is the project's assumed year; only thirteenth-century tools and techniques. |
| 2 / `p-2` | Paragraph B | ‘The project has four main aims,’ | All four aims: experimental archaeology, employment, tourism funding and public access. |
| 3 / `p-3` | Paragraph C | The idea for the project emerged | Guyot's original plan, Moulin's smaller design, five months, EUR 600,000 and all six materials. |
| 4 / `p-4` | Paragraph D | The only major cheat so far | Earthmoving exception, quarrying sequence, mortar, 800°C, poisonous gases, 25–30-year life expectancy and both laying directions. |
| 5 / `p-5` | Paragraph E | The scientists and craftspeople alike | Learning during construction and all three practical uses of the stone marks. |
| 6 / `p-6` | Paragraph F | Guédelon has a scientific committee | Historical authenticity, difficulty reaching agreement and winter research/approval procedure. |
| 7 / `p-7` | Paragraph G | The castle will take at least a decade | At least ten extra years, the historical fifteen-year estimate and each condition in Franck's comparison. |
| 8 / `p-8` | Paragraph H | Workers come and go | About forty workers, each worker group, training as needed and possible winter training in modern techniques. |
| 9 / `p-9` | Paragraph I | So, indeed, what will happen | Hypothetical houses, villages and agricultural experiments after completion. |

Relative times and statements about working hours are translated as statements in the supplied passage, without updating them to present-day facts. The long fourth paragraph remains one unit. The final paragraph preserves the speculative wording.

## Supported targeted update

From the repository root with Python 3 and Node.js:

```sh
python developer/tests/tools/reading-json/apply_p1_medium_247_translations.py --apply
python developer/tests/tools/reading-json/apply_p1_medium_247_translations.py --check
node scripts/build-bundles.mjs
node scripts/build-bundles.mjs --check
```

The default mode is the read-only `--check`. `--apply` owns only `passageNotes` and `meta.passageTranslationSource` in the existing explanation module. It preserves the module wrapper, every question explanation and all other metadata. It never writes the exam asset, any manifest or another passage. Repeated application produces identical bytes. Keep the sidecar as the maintained source rather than editing only the generated module. After an import that overwrites the notes, rerun this targeted correction.

The entire committed `passage` object is bound by SHA-256 using the synchronizer's `digest` function: SHA-256 of `json.dumps(value, sort_keys=True, ensure_ascii=False).encode()`. The reviewed digest is `0e155201c603246a2369a7a6e272fd5a9f92171d266b5311531e1567b00785e1`. Any change to that object is rejected before writing, even if the number of paragraphs stays at nine. Frequency-only metadata changes do not invalidate translations.

The command also checks the ordered unit IDs, unit types and block IDs, then calls `translated_passage_notes` to validate complete coverage, exact source text and both English and Chinese hashes. A self-consistent hash for the wrong English text is still rejected. On a future source change, review and revise the translations and provenance before deliberately updating the binding; do not refresh a digest just to bypass validation.

The existing `explanation_from_source` synchronizer preserves these notes on a no-op update and clears them when it replaces the English passage. The focused regression exercises both behaviors and confirms that unchanged question explanations survive.

## Consumer mapping and visibility boundary

The review renderer excludes the exam instruction and pairs the nine notes with the nine body paragraphs in order. The intensive reader normalizes the same unlettered paragraphs to `p-1` through `p-9` and letters A–I. Using `Paragraph A` through `Paragraph I` makes its existing label matcher populate each correct card. No title or instruction displaces a translation, and no castle card retains the loading placeholder.

The current intensive reader hides translation cards by default and has no translation toggle. This shared behavior also affects other passages. The general visibility control is outside this correction's confirmed scope. Accordingly, this change demonstrates nine visible translations in review and nine correctly populated translations in intensive reading, including reopen/reload. It does **not** claim that a user can reveal the intensive-reader translations with the current UI. The general display control and other passages' mapping defects remain separate work; the issue's broader visibility acceptance must not be marked complete on this evidence alone.

## Reproducible checks

```sh
python -m unittest discover -s developer/tests/py -p "test_*.py"
python developer/tests/ci/check_reading_data_integrity.py
python developer/tests/ci/check_reading_explanation_quality.py --scope changed
node --test developer/tests/js/readingCatalogIdentity.test.js developer/tests/js/readingVocabContent.test.js developer/tests/js/readingVocabIntroLabels.test.js developer/tests/js/diagnosticBuild.test.js developer/tests/js/readingDiagnostics.test.js
node developer/tests/e2e/castle_translations.node.js
```

The browser check defaults to `file://`. Set `READING_QUALIFICATION_MODE=http` for a local HTTP server; in PowerShell use `$env:READING_QUALIFICATION_MODE = 'http'` before the last command. It runs the real application, production registries, review renderer, reader and submission flow with real IndexedDB. It checks complete English/Chinese equality at each paragraph, labels/IDs, reopened and reloaded reader content, all 13 rendered question explanations and a 13/13 submission. It reports actual reader visibility without changing the hidden state or injecting a toggle. Reports and screenshots are written under the ignored `developer/tests/e2e/reports/issue-351/` directory.

The Python correction tests cover reconstruction of missing notes, byte-identical repeated application, preservation of other content, changes to English with unchanged paragraph counts, frequency-only changes, bad order/types/coverage/text/hashes, read-only drift detection and no-op/changed-passage synchronization. Shared completeness enforcement remains in #352 and final integrated qualification remains in #353.

Validated on 2026-12-14: 72 Python tests and 43 focused JavaScript tests passed; reading-data integrity passed for all 245 exam assets; the changed-module explanation checker reported zero answer mismatches, placeholders, missing items or duplicate IDs; all 19 bundle outputs matched the standard build. Both HTTP and `file://` checks passed the mapping, reload, complete-question-explanation and 13/13 grading assertions in Chromium 151.0.7922.34. Against the implementation base, the complete exam payload and every pre-existing question explanation are identical. The runtime sources, resource inventory and existing build ID are unchanged; the changed explanation asset supplies the new content.
