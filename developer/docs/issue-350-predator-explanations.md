# p3-low-240 explanation correction (#350)

This correction restores Q27–40 for **How a prehistoric predator took to the skies** on `opensource`. It adds one `ReadingExplanationV1` module and the existing `p3-low-240` data key to the explanation manifest. The exam asset, passage, question controls, order, display map and all 14 answer-key entries are preserved.

## Provenance and editorial review

The maintained source is [`../data/reading-explanation-corrections/p3-low-240.json`](../data/reading-explanation-corrections/p3-low-240.json). Codex authored the Chinese rationales and evidence translations on 2026-12-14 from the committed exam at `28d6895e55801d78466b919de39c1a6ab11c40bf`. These are newly authored explanations, not recovered publisher material. No independent human review is claimed.

The [December import audit](evidence/passage-2026-12-01-r2-sync.json) lists this passage under `unmatchedExisting`. No matching explanation source was recovered from the checked-in assets, and the legacy generator's `data/` directory is absent. Repeating that December import is not the repair path for this passage.

Every question was checked against its wording, answer key and current passage. All quoted evidence is also checked mechanically against the current text. Body paragraph numbers 1–6 exclude the italic introductory blurb and the amphibians glossary note; paragraph-opening phrases make each location identifiable.

| Displayed questions | Internal IDs | Reviewed answers |
| --- | --- | --- |
| Q27–32 | q1–q6 | D, L, F, J, I, B |
| Q33–36 | q7–q10 | YES, NO, YES, NOT GIVEN |
| Q37–40 | q11–q14 | D, A, B, C |

The review specifically distinguishes Q34's contradicted research purpose (how to take off, rather than proving long-distance flight) from Q36's unreported number of head replicas. Q31 explains the author's supporting-bone puzzle without turning it into a general biological claim. Q35 retains the text's tentative link between lift and large size. Q37 explains why ordinary takeoff mechanisms do not resolve the large-pterosaur problem, and does not imply that pterosaurs could never fly. Q38–39 address every distractor. Q40 explains the idiom *leave it at that* in the context of Wilkinson's model-building plans. No answer conflict was identified and no grading correction is included.

## Supported correction workflow

From the repository root, using Python 3 and Node.js:

```sh
python developer/tests/tools/reading-json/apply_p3_low_240_explanations.py --apply
python developer/tests/tools/reading-json/apply_p3_low_240_explanations.py --check
node scripts/build-bundles.mjs
node scripts/build-bundles.mjs --check
```

The correction command validates all input before writing. It owns only `assets/generated/reading-explanations/p3-low-240.js` and that exam's entry in `assets/generated/reading-explanations/manifest.js`. It preserves all other entries and never writes an exam asset. Its default mode is `--check`, which reports missing or changed generated content without repairing it. Repeated `--apply` runs produce identical bytes.

After any future explanation generation/import that removes or replaces this correction, run the same targeted command and standard bundle build. Keep the JSON source and this procedure in the repository; do not manually edit only the generated module. The legacy full-library markdown generator is not needed for this repair.

The source binding hashes the exam's `examId`, `passage`, `questionGroups`, `questionOrder`, `questionDisplayMap` and `answerKey`, using the existing synchronizer's SHA-256 of `json.dumps(value, sort_keys=True, ensure_ascii=False).encode()`. The reviewed digest is `50f40e994995dfafe1d557c23d6c2afe1c1b6b19f9246022d3271ae7217c1a88`. If any of these fields changes, the command refuses to apply. Review and revise the evidence, translations, rationales and provenance against the new source before deliberately updating the digest. Do not refresh the digest just to bypass a failure. Frequency-only metadata changes do not invalidate the content binding.

The standard bundle build refreshes the diagnostic resource inventory, bootstrap copies, stamped bundles and build manifest to include the new explanation resource. These derived changes are expected even though runtime source code is unchanged.

## Validation

```sh
python -m unittest discover -s developer/tests/py -p "test_*.py"
python developer/tests/ci/check_reading_data_integrity.py
python developer/tests/ci/check_reading_explanation_quality.py --scope changed
node --test developer/tests/js/readingCatalogIdentity.test.js
node --test developer/tests/js/diagnosticBuild.test.js developer/tests/js/readingDiagnostics.test.js
```

`test_p3_low_240_correction.py` exercises reconstruction from missing assets, byte-identical repeated application, preservation of unrelated entries/files, refusal after passage/question/grading changes, rejection of incorrect answers or invented evidence, and read-only drift detection. Existing generated-data tests check manifest/file/registry identity and explanation IDs/display numbers. The committed JSON carries all 14 answers and source quotes so review does not depend on an external import file.

Validation on 2026-12-14: all 66 Python unit tests, 4 catalog identity tests and 27 diagnostic build/reading tests passed. The integrity checker passed for all 245 exam assets. The changed-file explanation checker passed with zero answer mismatches, placeholders, missing items or duplicate IDs. The standard bundle drift check passed for all 19 outputs. Loading the generated module through the real exam/explanation registries in a Node VM confirmed all 14 unique IDs, displayed Q27–40 and matching answers. The exam asset and all pre-existing explanation-manifest entries were compared with the base and remain unchanged. Apart from the new manifest entry, runtime changes are generated diagnostic stamps and inventory metadata. The resulting build ID is `sha256:c8228e8793f69ee4f8664f2e3f5a403abda13e48ac63a7de85f3b49f6428cfb8`.

Cross-cutting completeness regression ownership remains in #352; integrated application qualification over HTTP and `file://` remains in #353. This repair does not claim to complete the castle translation work or close the parent defect.
