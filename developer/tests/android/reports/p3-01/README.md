# P3-01 learning-data backup export review evidence

This report supports review of [P3-01 / #32](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/32) in [PR #38](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/38). The delivery exports learning data; preview and restore belong to P3-02. It does not record independent delivery acceptance, a merge, or main integration acceptance.

## Candidate identity

| Property | Verified value |
| --- | --- |
| Tested source | `ff8a8cc19cb25d5946b909f23dbba8f4eab86d90` |
| Trusted CI | [51339610654, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51339610654) |
| Version | `0.2.0-beta.3`, code `4` |
| Application ID | `org.ielts.evo.android.debug` |
| APK SHA-256 | `4e1c5ce851880be60d286171b85f4f9a8b93ce99fca0519ac1d55150fef4e191` |
| Preview certificate SHA-256 | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |
| Instrumentation APK SHA-256 | `e86045f4c91d1e5df9abf8d0699e5e205ed6ac90c87ff1bb8350c97af2c76c4d` |
| Reading pack SHA-256 | `81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef` |
| Room schema | `2`, unchanged |
| Minimum / target API | `26` / `37` |
| Build artifact | [android-build, 17665391690](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51339610654/artifacts/17665391690) |
| Build artifact archive SHA-256 | `a50d37a8c469f6b1a7d330e8571dfd3f84ca195d3eef9e330d822bbfb8c62eda` |

The application keeps the existing package and authorized preview certificate. No broad storage or network permission is added. The beta kit takes its version, APK filename, release notes and upgrade guide from explicit inputs and rejects a version mismatch. Packaging reuses the exact tested application APK.

Evidence-only commits after the tested source add this report, aggregate results and reviewed screenshots. They do not change the application, test sources, build configuration, release notes or packaging scripts. The exact tested source and binary identity above remain the candidate provenance.

## Export contract and behavior

[`BACKUP_FORMAT.md`](../../BACKUP_FORMAT.md) and the fixed synthetic [manifest](../../fixtures/backup-v1-manifest.json) / [payload](../../fixtures/backup-v1-learning-data.json) define the input contract for P3-02. The archive contains exactly `manifest.json` and `learning-data.json`, uses independent `formatVersion: 1`, and records UTC export time, app/database versions, all four record counts and the payload SHA-256.

One read-only Room transaction captures every saved draft, attempt, annotation version and annotation. It preserves IDs, timestamps, revision, draft timing/position, original JSON strings and content-version associations. Unannotated saved version records remain included; deleted history does not reappear. Appearance settings and unused bundled content are excluded. Empty data yields a valid empty backup. Invalid stored data or missing associations fail validation without omitting rows.

Settings explains the included data, unencrypted format and export-only scope. The application prepares and validates a complete private ZIP before opening Android's `CreateDocument` picker. Success requires opening, writing, flushing, closing and reading back the target with exactly matching length and SHA-256. SHA-256 detects damage; it does not encrypt the file or authenticate its origin.

The dedicated view model suppresses duplicate submissions, keeps an operation through rotation and reports process interruption without resuming a target write. Cancelled, failed and completed operations discard their private staged file; startup also removes interrupted staged archives. An uncertain external document is left for the user to handle. The existing save-before-leaving-practice behavior supplies the persisted draft before entering Settings.

## Verification

| Check | Result |
| --- | --- |
| Content conversion | 12 passages / 160 question slots; generated pack matches |
| Python suite | 70 passed |
| Project lifecycle suite | 44 passed |
| JVM | 25 passed, no failures or skips, including 11 new archive/exporter cases |
| Android Lint and APK assembly | Passed; 0 lint errors / 12 warnings |
| Targeted system-picker UI verification | 3 passed on API 26 |
| Full device matrix | 162 passed across 13 profiles in 11 device jobs; no missing or skipped tests |
| Original distributed APK upgrades | 8 passed: four original baselines on API 26 and API 37 |
| Physical HONOR upgrade and backup | Passed; see [physical-evidence.json](physical-evidence.json) |

The new tests cover empty data, complete fields, Chinese/Unicode and special characters, multiple content versions, a version without annotations, deleted history, invalid JSON and broken associations. The independent Python parser checks ZIP entries, counts, exact payload digest and frozen content in the synthetic fixture. JVM tests exercise target open, write, close, read and corruption failures, successful retries, and private-file cleanup.

Room tests race capture against atomic updates of all four tables and against actual draft open/save, submit and history-delete operations. Every capture must match a complete committed state. View-model tests cover duplicate clicks and picker claims, cancellation, unavailable picker, retries, delayed write verification and restored process state. Device tests use a test-only Java documents provider to inject open/read/corruption failures through the real system picker. The test provider is absent from the application APK.

The picker recreation test rotates the display while DocumentsUI owns the foreground, verifies that a new `MainActivity` resumes, saves once and compares all data and appearance preferences. Ten new instrumented cases are included in the execution-count gates. The complete matrix covers phone/tablet, compact/boundary widths, both orientations, dark mode and 200% fonts; the kit rejects missing, skipped, failed or mismatched results.

The [complete CI evidence](ci-evidence.json) records all 21 successful jobs, artifact identifiers/digests and exact execution counts. The [verified beta.3 kit](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51339610654/artifacts/17666301716) (artifact `17666301716`) contains the exact tested APK, release notes, upgrade guide, build provenance, validation results and `SHA256SUMS`. Every kit checksum was independently verified after download. Actions artifacts are retained for 90 days; preserve a local copy.

## Original APK upgrade paths

All baselines are downloaded as their original distributed application and instrumentation APKs, with pinned artifact, APK and certificate checks. No historical APK is rebuilt from source. Each path seeds data with the original APK, updates in place, verifies database/prefs, restarts, reopens preserved content and generates/verifies a backup before and after restart.

| Original baseline | Original run | Original build artifact | API 26 | API 37 |
| --- | --- | --- | --- | --- |
| P1, code 1 / Room 1 | [50356874513](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50356874513) | `17252873720` | Passed | Passed |
| P2-04, code 1 / Room 2 | [50650915448](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50650915448) | `17375931799` | Passed | Passed |
| P2-05 beta.1, code 2 / Room 2 | [50784896286](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50784896286) | `17430703530` | Passed | Passed |
| Accepted beta.2, code 3 / Room 2 | [51087983620](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51087983620) | `17559482848` | Passed | Passed |

The accepted beta.2 application SHA-256 is `f61782fa33745a2769aeea2a4462a5d1caf67be9395dbc09cb78cb084d64ff39`; its original artifact archive SHA-256 is `910c2b53102f18a7d35afcc7d5b8aeff6cdfcce2f1c46603d9f09b650300b840`. The [versioned baseline registry](../../upgrade-baselines.json) retains the full identities of all four originals.

## Preserving physical verification

The HONOR ELN-W09 (API 33, 1200 × 2000 at 280 dpi) was updated from its installed beta.2, whose APK matched the accepted original. No uninstall, application-data clearing, downgrade or instrumentation installation was used on the physical tablet. Four learning tables and appearance preferences matched across installation and two application launches. Six UI checks reopened the existing draft, history and annotations in portrait and landscape. Opening a draft can legitimately advance its timer/revision; IDs, answers, marks and frozen content were preserved.

The physical upgrade used the trusted application artifact from source `a5aeee11780d95a63fa4b48c2240d205b93e113b`, run [51327381556](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51327381556). Subsequent changes only corrected instrumentation synchronization. The final candidate's application APK is byte-for-byte identical. Its SHA-256 was compared against both the downloaded final candidate and a fresh read of the installed tablet APK; the original physical provenance is retained in the JSON report.

Through the real system picker, cancellation displayed the cancelled state and allowed retry. With the picker foreground, the application process was killed as a background process; returning displayed the interruption prompt. An explicit retry saved a verified ZIP in Downloads. An independent local parser compared every exported field and original JSON string with the pre-export database: 4 drafts, 5 attempts, 1 annotation version and 2 annotations. All four tables and appearance preferences remained exactly unchanged through cancellation, interruption and export. The private staging directory was empty afterward.

Dark-mode backup controls were inspected at 200% font in both orientations. The original light theme, font scale and locked rotation were restored; data and preference comparisons passed again. Only the two screenshots below are published. They contain static settings text and controls, with no answers, notes, learning counts, passage cards, document listings or account/device identifiers. Real backups, database snapshots, serial numbers and raw UI/command logs remain local.

| Portrait, dark / 200% | Landscape, dark / 200% |
| --- | --- |
| ![Physical portrait backup settings](physical-dark-font200-portrait.png) | ![Physical landscape backup settings](physical-dark-font200-landscape.png) |

## Review boundary

P3's six delivery definitions and native dependencies are aligned with the reviewed roadmap. The phase and milestone kickoff record was completed without restarting the phase. Only P3-01 is dispatched; P3-02 through P3-06 remain Backlog. Existing owner, priority and dates are preserved.

The intended checkpoint is PR #38 and P3-01 In Review, with P3 remaining In Progress. Merge, independent acceptance of #32, integrated main verification and Source-to-Base publication require the later authorized integration step. [Release notes](RELEASE_NOTES.md) and the [upgrade/export guide](UPGRADE.md) describe this candidate; no P2 historical report was rewritten.
