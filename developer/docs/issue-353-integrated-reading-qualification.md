# Integrated reading-content qualification (#353)

The integrated repairs pass the content acceptance matrix below on `opensource`
commit [`08e5ed77d874c19b4bcc27d72085264ad80a599f`](https://github.com/sallowayma-git/IELTS-practice/commit/08e5ed77d874c19b4bcc27d72085264ad80a599f).
The test runs on 2026-12-14 used a freshly extracted runtime ZIP, the real
`index.html` application, generated bundles, production registries and real
IndexedDB in Chromium 151.0.7922.34 on Windows. Both HTTP and `file://` passed.

## Accepted scope

Issue #353 inherits the confirmed content-repair scope of #351. For intensive
reading, acceptance means nine complete, correctly populated translations, exact
English/Chinese paragraph correspondence, labels/anchors and navigation, and
stable reopen/reload behavior. The existing reader hides all nine translation
cards and has no display toggle. This was observed without changing application
state or injecting a control. Shared translation visibility/toggling remains
deferred follow-up work; it is **not** claimed as passed. Passage-review
translations are visible and are checked as such.

This qualification neither publishes a release nor promotes content to another
branch. The parent tracker #349 and original defect #348 retain their broader
visibility boundary; this evidence alone does not complete that deferred item.

## Prerequisites and source evidence

| Node | Integrated implementation | Reproducibility and provenance evidence |
| --- | --- | --- |
| #350: predator explanations | [PR #354](https://github.com/sallowayma-git/IELTS-practice/pull/354), merge `7eaa4213bb5c4c20a90fcbbf331e79c09d5ccfa8` | [Correction guide](issue-350-predator-explanations.md) and [maintained source](../data/reading-explanation-corrections/p3-low-240.json): newly authored explanations bound to the current passage, questions and answers; byte-identical repeat application and changed-source refusal. |
| #351: castle translations | [PR #355](https://github.com/sallowayma-git/IELTS-practice/pull/355), merge `df2100d641680c6947db73dbaef836f61499eefb` | [Translation guide](issue-351-castle-translations.md) and [source-bound sidecar](../data/reading-passage-translations/p1-medium-247.json): nine newly authored body translations; ordered source units and hashes; repeat application, no-op preservation and changed-passage invalidation. |
| #352: completeness regressions | [PR #356](https://github.com/sallowayma-git/IELTS-practice/pull/356), merge `08e5ed77d874c19b4bcc27d72085264ad80a599f` | [Regression evidence](issue-352-content-regressions.md): 61 controlled negative cases; affected baseline `28d6895e55801d78466b919de39c1a6ab11c40bf` fails for missing predator manifest registration and castle translation coverage. |

All source/import and completeness tests were rerun as part of the 82 passing
Python tests. The negative cases and read-only correction checks passed. The
source documents describe Codex authorship and checking; no independent human
editorial review or recovered publisher provenance is claimed.

## Tested artifact

- Integrated runtime revision: `08e5ed77d874c19b4bcc27d72085264ad80a599f`.
- Diagnostic build ID: `sha256:c8228e8793f69ee4f8664f2e3f5a403abda13e48ac63a7de85f3b49f6428cfb8`.
- Local archive: `ielts-practice-issue-353-08e5ed77.zip`, 8,962,508 bytes.
- Archive SHA-256: `2a64a7f7bb07c6f71ebd54785af2b2a799a6ffa785baacd6777b89479a691be3`.
- Packaged inventory: 565 tracked files; every archive member matched its clean
  runtime source bytes. The tests use the extracted files, with no runtime source
  fallback. Local listening content is excluded.
- Inventory SHA-256: `8bf580a3758626de8ac4b0d1ebe5f812bee025271a62196ed5ec3af383c94cc1`.
- Diagnostic verification: 28 required assets and 228 mapped sections passed.

[Recorded browser and package evidence](evidence/reading-content-qualification-353.json)
includes both complete focused browser reports, target-asset hashes, actual
loaded resource paths and the package identity. This change adds tests and
evidence only; runtime files remain identical to the recorded integrated commit.
The build ID alone does not hash every explanation payload, so the evidence also
records individual asset hashes and the archive/inventory hashes.

## Acceptance matrix

| Contract | HTTP | `file://` |
| --- | --- | --- |
| Predator submission using current keys | 14/14 | 14/14 |
| Predator explanations | 14 unique cards, Q27–40, exact answer/evidence/rationale text and correct question groups | Same |
| Castle submission using current keys | 13/13 | 13/13 |
| Castle question explanations | All 13 retained and rendered exactly | Same |
| Castle passage review | Nine visible full translations, each paired with its exact English paragraph | Same |
| Castle intensive reading | Nine populated translations with exact text, `p-1`–`p-9` and A–I; each paragraph navigation target verified | Same |
| Review reopen/reload | Each passage reopened twice and reloaded twice; no duplicate cards or missing content | Same |
| Reader reopen/reload | Exact paragraph/translation mapping preserved; no loading placeholders | Same |
| Persisted records | One record per submission; IDs, answers and grading preserved through host reload, replay and reader navigation | Same |
| Required resource loading | Target modules/manifests loaded; no required-resource failures or uncaught page errors | Same |
| Reader translation visibility/toggle | Observed 0/9 visible; deferred under inherited #351 scope | Same |

The record comparison permits only the production lifecycle's empty annotation
envelope to materialize when a practice closes; all nonempty annotation content
and the remaining record fields stay in the comparison. Browser checks do not
seed a passing score, replace the grading implementation, stub the registries,
or alter translation visibility.

The optional `assets/generated/listening-exams/manifest.js` probe fails because
local listening content is intentionally absent from this package. These probes
are retained in `optionalListeningAbsences`, separate from required-resource
failures. No reading asset failure is excluded.

## Checks and CI

| Check | Recorded result |
| --- | --- |
| Python discovery | 82 passed, including both correction/import suites and 61 negative completeness cases |
| Full JavaScript unit/regression suite | 1,030 passed, 0 failed, 0 skipped; includes reader, review, catalog and diagnostic coverage |
| Reading-data integrity | 245 exam assets passed |
| Bundle drift | All 19 outputs current |
| Extracted runtime focused browser qualification | Both modes passed |
| Integrated-commit CI | `verify`, Ubuntu release qualification and Windows release qualification passed in [run 49290743125](https://github.com/sallowayma-git/IELTS-practice/actions/runs/49290743125) |

Comparing reading assets against the affected baseline shows no changes to any
exam payload or its answer keys. Among explanation assets, only the new predator
module, its manifest registration and the castle translation module changed.
The unified reading HTML changed only through the earlier generated diagnostic
build. All 243 unrelated explanation modules are unchanged. This qualification
introduces no runtime or reading-data changes.

The new focused browser check is also part of
[`qualify_reading_release.py`](../tests/ci/qualify_reading_release.py), so both
existing release-qualification CI jobs run it over HTTP and `file://` against
their freshly extracted package. Reports are included in the existing
`diagnostic-release-<os>-<attempt>` artifact's `*-report.json` upload pattern.

## Reproduce

Install the dependencies pinned in `developer/package-lock.json` and their
Chromium binary. From the repository root:

```sh
python -m unittest discover -s developer/tests/py -p "test_*.py"
npm test --prefix developer
python developer/tests/ci/check_reading_data_integrity.py
node scripts/build-bundles.mjs --check
node developer/tests/e2e/reading_content_qualification.node.js
```

The browser check defaults to `file://`. Set `READING_QUALIFICATION_MODE=http`
for HTTP. On Windows, set `PYTHONUTF8=1` when running the Python suite.

For the complete packaged CI path, run the following in a clean committed
checkout:

```sh
python developer/tests/ci/qualify_reading_release.py
```

For a separately extracted runtime, set `READING_QUALIFICATION_ROOT` to its
absolute directory and `READING_QUALIFICATION_REVISION` to the exact source SHA
before running the focused Node script in each mode. `READING_QUALIFICATION_REPORT`
can select a report file, and `READING_CONTENT_REPORT_DIR` a screenshot directory.
Default reports/screenshots are under ignored `developer/tests/e2e/reports/issue-353/`.

## Separate baseline debt

The whole-library explanation checker still exits 1 for the pre-existing
49 answer mismatches, 2 placeholder hits and 113 non-PDF source references across
115 blocking files. Its separate coverage report contains 29 incomplete files
and 317 missing explanation items. Neither repaired passage appears in those
findings. These figures match #352's recorded baseline, and the reading asset
tree has not changed in this qualification. The standard build also reports
eight existing non-blocking symbol conflicts. No checker policy is weakened,
and this report does not claim a library-wide content repair.
