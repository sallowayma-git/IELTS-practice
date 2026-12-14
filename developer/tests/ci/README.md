# Static CI entrypoint

This directory contains tooling that emulates the minimum CI checks for the
IELTS practice application.  The current focus is validating the static test
harness before running heavier manual validation.

## Usage

```bash
python developer/tests/ci/run_static_suite.py
```

The script generates `developer/tests/e2e/reports/static-ci-report.json` with a
machine-readable summary that can be uploaded by future CI/CD jobs.

Diagnostics integration is part of `python developer/tests/e2e/e2e_runner.py`.
Run `python developer/tests/e2e/diagnostic_qualification.py` for the focused
three-mode matrix. `qualify_reading_release.py` now qualifies reading and
diagnostics from a freshly extracted runtime on both Windows and Linux CI.
See [the acceptance matrix and evidence contract](../../docs/diagnostic-acceptance.md).

## Repaired reading-content contracts

The normal CI Python discovery runs `test_reading_content_completeness.py`,
including committed-asset checks for `p3-low-240` and `p1-medium-247` and 61
controlled negative cases. The normal JavaScript suite also loads both passages
through the shipped manifests and real registries in `readingCatalogIdentity.test.js`.
Neither check depends on an import, a dirty working tree or `--scope changed`.

See [the issue #352 contracts, reproduction commands and baseline evidence](../../docs/issue-352-content-regressions.md).
The existing whole-library explanation quality report remains separate and retains
its coverage-debt diagnostics and existing blocking findings.
