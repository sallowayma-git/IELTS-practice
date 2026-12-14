# Repaired reading-content regressions (#352)

This change enforces the content contracts repaired by #350 and #351. It targets
`opensource` from `df2100d641680c6947db73dbaef836f61499eefb`. It changes tests and
test documentation; exam assets, answer keys, explanation assets, importers and
whole-library quality policy are unchanged. Integrated browser qualification is
owned by #353.

## Enforced contracts

The Python tests start from the two required exam IDs and their current manifests,
then load the referenced exam and explanation modules. They do not enumerate only
surviving explanation files. Removing both an explanation module and its manifest
entry therefore fails, including on a clean checkout.

| Contract | Required result |
| --- | --- |
| Manifest and module identity | Existing file, matching exam ID/data key/registration key, correct script, explanation schema and metadata ID |
| Predator questions | Exactly q1–q14 in current exam/group order, Q27–40, ranges Q27–32/Q33–36/Q37–40 and answers matching the exam |
| Castle questions | All 13 items in current exam/group order, correct displayed numbers, ranges and answers |
| Explanation substance | Nonempty text, no known placeholders, a substantial rationale, location, evidence and translated evidence; predator quotations must occur in the current passage |
| Castle translations | Nine nonempty notes, Paragraph A–I labels, ordered source-unit IDs, exact English paragraph binding and SHA-256 matches |
| Chinese text binding | Each note equals the maintained sidecar translation for its stable source unit; swapping only Chinese text fails |
| Maintained corrections | Both targeted correction commands pass their read-only checks against the committed assets |

The existing correction suites continue to exercise byte-identical repeated
application, preservation of unrelated assets and question explanations, refusal
of changed source contracts before writing, no-op synchronization and invalidation
of translations when passage text changes. The new committed-source checks ensure
those tested correction inputs also match the shipped output.

The Python suite includes **61 controlled negative cases** covering absent
modules/manifest entries (including simultaneous removal), wrong identities and
paths, missing/duplicate/unknown/reordered question IDs, group/range/display/answer
errors, empty or placeholder explanations, missing rationales/evidence/translations,
invented quotations, absent/incomplete/extra paragraph notes, empty or removed
translations, swapped notes or Chinese text, wrong/missing source-unit IDs, stale
source text with a self-consistent hash, bad hashes and changed English with an
unchanged paragraph count. Each case asserts its specific failure reason and that
validation does not rewrite the fixture.

The JavaScript regression executes the actual registry, manifest and module
wrappers in a Node VM, resolves the advertised data keys and confirms all 27
question items and nine castle notes. This complements the Python payload checks
by detecting failures in executable registration.

## CI and reproduction

Both suites already run unconditionally in `.github/workflows/ci.yml`:

```sh
npm ci --prefix developer
npm test --prefix developer
python -m unittest discover -s developer/tests/py -p "test_*.py"
python developer/tests/ci/check_reading_data_integrity.py
node scripts/build-bundles.mjs --check
```

For the focused checks:

```sh
python -m unittest discover -s developer/tests/py -p test_reading_content_completeness.py -v
python -m unittest discover -s developer/tests/py -p test_p3_low_240_correction.py -v
python -m unittest discover -s developer/tests/py -p test_p1_medium_247_translations.py -v
node --test developer/tests/js/readingCatalogIdentity.test.js
```

To replay the two original defects, extract the affected baseline's generated
reading directories into a separate directory and set `READING_CONTENT_REPO_ROOT`
to its absolute path. Run these tests from `developer/tests/py` in the new checkout:

```sh
python -m unittest -v test_reading_content_completeness.CommittedReadingContentTests.test_predator_committed_content test_reading_content_completeness.CommittedReadingContentTests.test_castle_committed_content
```

The override affects only the committed-content checks. Negative fixtures still
use current assets. Leave the override unset for normal CI. The baseline archive
can be obtained without checking out or modifying the working tree:

```sh
git archive --format=zip --output=issue-352-baseline.zip 28d6895e55801d78466b919de39c1a6ab11c40bf assets/generated/reading-exams assets/generated/reading-explanations
python -m zipfile -e issue-352-baseline.zip issue-352-baseline
```

## Recorded before/after evidence

Validated on 2026-12-14:

| Input | Outcome |
| --- | --- |
| Pinned affected baseline `28d6895e55801d78466b919de39c1a6ab11c40bf` | Both committed-content tests fail: `p3-low-240: missing_manifest_entry:reading-explanations` and `castle: translation_coverage` |
| Integrated content at `df2100d641680c6947db73dbaef836f61499eefb` | All 10 focused Python tests pass, including the 61 controlled negative cases and read-only correction checks |
| Current manifests and real registries | All 6 catalog JavaScript tests pass, including both repaired passages |
| Reading data integrity | 245 exam assets pass |
| Bundle consistency | All 19 outputs are current |

The implementation PR records the final committed checkout's complete regression
results and CI runs. These tests require only repository assets and the normal test
dependencies, with no original publisher files or local import directories.

## Separate whole-library debt

`python developer/tests/ci/check_reading_explanation_quality.py --scope all`
continues to scan all 245 explanation modules and return exit code 1 for existing
blocking findings. Its report includes 49 answer mismatches, 2 placeholder hits,
113 non-PDF source references and 115 blocking files. Coverage debt remains
separately reported: 29 files with incomplete question coverage and 317 missing
items, with no missing modules, duplicate IDs or unknown IDs. Neither repaired
passage appears among the reported blockers or incomplete-coverage files.

The full report was also generated against the extracted implementation base
`df2100d641680c6947db73dbaef836f61499eefb` and compared with the working result:
the complete JSON reports are equal. These findings are outside #352. The report
and its enforcement policy are not weakened or filtered to claim a library-wide pass.
