# P2-04 reading interaction and device adaptation

Implementation and verification are in progress for
[issue #9](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/9).
Physical-tablet acceptance is **pending**; no physical run has been performed by
the implementation agent.

The emulator matrix retains API 26/37 baseline coverage and adds API 37 phone,
360 dp compact, compact at 200% fonts, tablet, tablet at 200% fonts, and
800 x 1280 dp layout-boundary profiles. Each adaptation profile executes keyboard,
rotation, question navigation and annotation-editor scenarios. The boundary
profile additionally checks passage/question position preservation and input
when IME resizing crosses the dual-pane height condition.

The [manual tablet guide](MANUAL_TABLET.md) covers one physical Android tablet in
portrait and landscape. Use the [results template](manual-results.template.json)
and the separate physical-evidence collector with the exact trusted CI APK and
its build-info.json. Collection and manual acceptance have separate statuses.

Executed CI results, inspected screenshots, artifact hashes and any resolved
regressions will be recorded here after verification. This report does not accept
the issue, authorize a PR merge, or claim P2-05 upgrade acceptance.
