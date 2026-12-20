# P2-03 implementation verification

**Result: PASS.** Persistent native passage annotations passed conversion, domain,
migration, repository, recovery, build and emulator verification. This report
submits P2-03 for review. PR merge, main-branch integration verification and issue
acceptance remain separate operations.

- PR source commit: `86386002a7d0128760993dbaa159f9729620ad4d`.
- Successful workflow: [Android run 50596468572](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50596468572).
- Delivery: [issue #8](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/8), [PR #23](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/23).
- Machine-readable checks, APK hashes, schema hashes and device profiles:
  [verification.json](verification.json).

## Verified behavior

Annotations belong to a saved content version identified by article ID, content
schema, source hash and converted passage content. Practice and history use their
displayed asset snapshots. Exact ranges reopen an existing record; partial
overlaps remain independent and are sorted by original position. Notes can be
edited without changing the selected range, and a blank note represents a
highlight. Older versions remain accessible through independent article snapshots
after a draft is submitted or the catalog changes.

The original passage uses native TextView selection handles and a platform menu
inside Compose. Text spans and themed highlights are retained, and timer
recompositions preserve the active selection. The editor retains unsaved input
across Activity recreation and rotation, confirms discards and deletion, and
keeps save actions above the keyboard. Database success is reported after commit;
failed writes retain input or the original record for retry.

## Executed checks

| Check | Result | Evidence |
| --- | --- | --- |
| Deterministic content conversion and Python validation | Passed; 12 passages, 160 scored slots, 21 Python tests | [Build checks](logs/build-checks.txt) |
| Kotlin domain, scoring and practice clock | 14 tests; no failures, errors or skips | [Annotation XML](junit/TEST-org.ielts.evo.android.AnnotationContentTest.xml), [scoring XML](junit/TEST-org.ielts.evo.android.ReadingScorerTest.xml), [clock XML](junit/TEST-org.ielts.evo.android.PracticeClockTest.xml) |
| Android Lint | 0 errors; 9 version-update warnings | [Lint XML](lint-results-debug.xml) |
| Application and instrumentation APKs | Both built and signatures verified | [Build job](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50596468572/job/156121539660), [certificate output](apk-certificates.txt) |
| API 26 phone | 26 main tests plus persistence seed and verification | [Main](logs/api-26-phone-repository-and-ui.txt), [seed](logs/api-26-phone-persist-seed.txt), [verify](logs/api-26-phone-persist-verify.txt) |
| API 37 phone | 26 main tests plus persistence seed and verification | [Main](logs/api-37.0-phone-repository-and-ui.txt), [seed](logs/api-37.0-phone-persist-seed.txt), [verify](logs/api-37.0-phone-persist-verify.txt) |
| API 37, 200% fonts | Existing practice flow and native annotation flow passed | [Practice](logs/api-37.0-large-font-large-font-flow.txt), [annotations](logs/api-37.0-large-font-annotation-large-font.txt) |
| API 37, 1600 x 1200 window at 160 dpi | Existing wide practice flow and native annotation flow passed | [Practice](logs/api-37.0-tablet-tablet-flow.txt), [annotations](logs/api-37.0-tablet-annotation-tablet.txt) |

There were **60 instrumentation executions** across the four profiles. Each
profile disabled non-loopback network interfaces and verified that no default
route remained. The runner enforces test counts; the evidence check also rejects
ignored or assumption-skipped tests. Full workflow artifacts are `android-build`,
`android-room-schema`, `android-device-26` and `android-device-37.0`.

## Acceptance coverage

| Concern | Verified behavior and source |
| --- | --- |
| Anchors and version identity | Repeated text uses position, overlaps are separate, invalid ranges, whitespace and split UTF-16 surrogate pairs are rejected. Article/schema/source/rendered-content changes isolate versions; unrelated source-commit changes do not duplicate them. [Domain tests](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/86386002a7d0128760993dbaa159f9729620ad4d/developer/tests/android/unit/AnnotationContentTest.kt) |
| Durable CRUD and conflicts | Concurrent exact-range creation deduplicates; edits persist after reopen; stale updates/deletes are rejected; delete retries do not resurrect records. [Repository tests](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/86386002a7d0128760993dbaa159f9729620ad4d/developer/tests/android/instrumented/AnnotationRepositoryTest.kt) |
| Explicit schema 1-to-2 migration | MigrationTestHelper creates a database from exported schema 1 and inserts every draft and attempt column. The real migration preserves their raw JSON, answers, marks, positions, revisions, duration and scores, then accepts a new annotation. Both schemas are packaged in the test APK. Same repository tests and both phone main logs |
| Shared notes and immutable history | Native selection creates a note; the list locates it; history edits it; another practice sees the edit; deletion leaves the complete submitted attempt and score unchanged. [Native UI tests](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/86386002a7d0128760993dbaa159f9729620ad4d/developer/tests/android/instrumented/AnnotationUiTest.kt) |
| Archived content | Source-hash and converted-text changes produce separate versions. The saved old snapshot stays readable after submission. Opening and editing another version retains the current draft ID and asset. Repository and native UI tests |
| Failed writes and retry | Simulated creation, edit and deletion failures retain input or the existing record and show an error. Retry succeeds; concurrent save clicks create one record. A real failed insertion rolls back its new snapshot. [ViewModel tests](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/86386002a7d0128760993dbaa159f9729620ad4d/developer/tests/android/instrumented/AnnotationViewModelTest.kt) and repository tests |
| Activity and process lifecycle | Unsaved input survives recreation and portrait/landscape rotation. Committed history and draft annotations survive separate instrumentation processes, force-stop and same-certificate reinstall, while a changed version starts with no annotations. [Persistence tests](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/86386002a7d0128760993dbaa159f9729620ad4d/developer/tests/android/instrumented/ProcessPersistenceTest.kt) and native UI tests |

The exported schema 1 remains unchanged, and the schema 2 definitions of the
existing `drafts` and `attempts` tables exactly match schema 1. The migration adds
only `annotation_versions`, `annotations`, their indexes and the version foreign
key. The unique constraint covers version, paragraph index and UTF-16 bounds.

## Inspected visual evidence

- [API 26 real long press and dragged native selection](screenshots/api-26-phone-annotation-native-dragged-selection.png), with Copy and the custom menu action visible.
- [API 26 saved highlight](screenshots/api-26-phone-annotation-highlight-phone.png) and [annotation list](screenshots/api-26-phone-annotation-list-phone.png).
- [API 26 dark editor with the keyboard](screenshots/api-26-phone-annotation-dark-phone-editor.png) and [API 37 landscape editor](screenshots/api-37.0-phone-annotation-editor-phone-landscape.png).
- [API 37 native selection](screenshots/api-37.0-phone-annotation-native-dragged-selection.png), [dark editor](screenshots/api-37.0-phone-annotation-dark-phone-editor.png) and [dark highlight](screenshots/api-37.0-phone-annotation-dark-phone-highlight.png).
- [Archived original snapshot](screenshots/api-37.0-phone-annotation-archived-version.png).
- [200% font editor and keyboard](screenshots/api-37.0-large-font-annotation-large-font-editor.png) and [large-font list](screenshots/api-37.0-large-font-annotation-large-font-list.png).
- [Centered tablet editor and keyboard](screenshots/api-37.0-tablet-annotation-tablet-editor.png), [tablet list](screenshots/api-37.0-tablet-annotation-tablet-list.png) and [dark tablet original](screenshots/api-37.0-tablet-annotation-tablet-dark.png).

The phone editor fills the available screen in both orientations. The tablet
editor is centered and capped at 640 dp. Editor content scrolls when space is
limited, while save remains visible above the IME. The native menu driver uses
UI Automator because current Android versions embed its content in a system
surface outside Espresso's app view tree; selection and handle drags still use
real input events.

Both phone APIs passed assertions for actual landscape/portrait editor dimensions,
retained input and visible save actions. The API 26 landscape capture in the full
workflow artifact contains a system rotation transition frame and is not used as
final visual evidence here; the inspected API 37 landscape capture is linked above.

## Integrity and scope

APK sizes, SHA-256 hashes, the ephemeral Android Debug certificate fingerprint,
both Room identity hashes and exported-schema hashes are recorded in
verification.json. The APK reading pack matches the versioned pack byte-for-byte.
Both exported schemas and the frozen Phase 1 fixture are present in the test APK
and absent from the application APK.

Committed text logs normalize line endings and remove trailing horizontal
whitespace. Original logs and all captures remain in the workflow artifacts;
inspected screenshots are copied without image edits. Earlier diagnostic runs
are not counted as passing evidence: [initial run](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50587083669)
and [platform-menu investigation](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50592286888).

This suite verifies a same-certificate reinstall of its test build. Physical-device
integrated acceptance and upgrades between distributed preview releases remain
P2-04 and P2-05 work. Unsaved editor text is not promised to survive process death.
No sync, cross-paragraph selection, question annotations, handwriting or multiple
highlight colors are introduced.
