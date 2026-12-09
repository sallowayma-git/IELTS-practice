# Sentence analysis data

From the repository root, export the corpus with Python 3.

```powershell
python developer/tests/tools/sentence-analysis/export_sentences.py --output sentences.jsonl
```

Each row has `sentenceId`, `examId`, `paragraph`, `index`, `text`, and `prev`.
Indexes start at zero. The previous sentence is scoped to its source paragraph.
Subtitle slots are reserved to preserve corpus IDs.

Submit one JSON object per line in `analyses.jsonl`. Supply `sentenceId`, the
English `skeleton`, a Chinese `gist`, and `nodes`. Each node has a unique string `id`, a `parent` ID or `null`,
`role`, `form`, an exact contiguous excerpt in `text`, the Chinese rendering
`zh`, the relationship label `rel`, and an optional `tags` array. List siblings
in source order. Include 4–25 nodes, with at most four levels below the
implicit whole-sentence root. Use `{"sentenceId":"…","skip":true}` to omit a row.
Limit `gist` to 60 characters, `zh` to 20 Chinese characters, and `rel` to
2–8 Chinese characters. English attachment targets can appear in `rel`.

- Roles are `subject`, `predicate`, `object`, `complement`, `main_clause`,
  `attribute`, `adverbial`, `appositive`, `parenthetical`, `conjunction`, `head`.
- Forms are `word`, `phrase`, `prep_phrase`, `nonfinite`, `relative_clause`,
  `noun_clause`, `adverbial_clause`, `clause`, `coordination`.
- Tags are `modal`, `phrasal_verb`, `passive`, `inversion`, `ellipsis`,
  `comparison`, `emphasis`, `there_be`, `it_formal`, `negation`.

```powershell
python developer/tests/tools/sentence-analysis/import_analyses.py sentences.jsonl analyses.jsonl
python -m pytest developer/tests/py/test_sentence_analysis.py -q
```

For a repair run, replace rejected lines in the complete input before reimporting.
The analyses argument can also be a directory containing per-exam JSONL files.
Each import rebuilds the packs for exams represented in the sentence input.
Use `--output` and `--rejects` to write a trial import to a separate directory.
Packed node offsets use UTF-16 code units with an exclusive end. The hash is
the SHA-256 of the UTF-8 sentence from the export.

`run_luna_batch.py INPUTS ANSWERS WORK OUTPUT` runs the `gpt-6-luna` Codex CLI
with medium reasoning effort. `INPUTS` contains one exported JSONL file per
exam. `ANSWERS` stores completed JSONL, and `WORK` stores per-exam checkpoints,
model responses and rejection reasons. Restart with the same directories to
reuse any validated records. The runner writes an exam pack after every input
sentence is accepted or skipped, and prints one JSONL status record per exam.
