# P4-07 study workflow and accessibility review evidence

P4-07 / [#52](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/52) has
completed pre-review verification for [PR #63](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/63).
This report records checks on **2027-01-02**. It does not accept a merge or close
the delivery issue. P4-08 owns the subsequent release kit.

The tested implementation is
[`51d74cdf6d0e1e1d15de4e25809b41c4acd6b122`](https://github.com/k-undurkhaan-2/EVO-in-Android/commit/51d74cdf6d0e1e1d15de4e25809b41c4acd6b122).
Later commits containing this report change documentation and evidence only.
Version remains **0.3.0-beta.6 / 13**, package `org.ielts.evo.android.debug`,
Room **7**, and backup format **6**.

## Candidate and verification

| Identity | SHA-256 |
| --- | --- |
| Application APK | `34699c375645fa43725a7fdaa8f008f7aae479d88a836a887ad5edb60c511efb` |
| Instrumentation APK | `c02f07669abbce50489a7c57af991cdbc2991bb44be6725d3d3deae14214cc4f` |
| Authorized certificate, both APKs | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |

[The final trusted workflow](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53267290902)
completed successfully on attempt 2: **66 verification jobs passed**. Separate
optional packaging workflows were not selected. The build passed **170 Android
Python tests, 44 project lifecycle tests, 101 JVM tests, Lint, content conversion,
the 770,611-entry dictionary check, and both APK builds**. Its PR checks also
[passed](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53267293641).
Seventeen evidence-validator tests include rejection of wrong source/APKs,
missing or duplicate configurations, skipped or substituted methods, inconsistent
stage snapshots, altered exports, incorrect appearance and inconsistent totals.

Each configuration below executed four process-separated study stages and two
accessibility tests. **All 36 executions passed**, including all 40 reading
answer positions, one deliberate error (**39/40**), independent retry (**1/1**),
native source-word selection, contextual vocabulary, actual offline pronunciation,
dictation (**1/1**), statistics, export, preview cancellation, restoration and
another process restart. Both orientations, keyboard/IME use and scroll access
were exercised. Tablet profiles also check the two-column layout.

| Android | Form factor | Appearance / font | Result |
| --- | --- | --- | --- |
| API 26 | Phone | Light / 100% | 6/6 passed |
| API 26 | Phone | Dark / 200% | 6/6 passed |
| API 37 | Phone | Light / 100% | 6/6 passed |
| API 37 | Phone | Dark / 200% | 6/6 passed |
| API 37 | Tablet | Light / 100% | 6/6 passed |
| API 37 | Tablet | Dark / 200% | 6/6 passed |

The retained gate covers **350 executions across 13 configurations**, 58
dictation executions, 34 statistics executions, 84 integrated learning-data
executions and six observed integration interruptions. It also verifies **26
original-APK upgrade paths, 18 legacy imports, 14 unsupported-format rejections
and two same-format restores**, with independently recalculated statistics.

## Downloaded evidence was independently replayed

The final build and all six study artifacts were downloaded and verified locally
against the exact `51d74cdf...` source and APK pair. The independently generated
study report exactly matches the downloaded CI report.

The complete retained gate was downloaded from
[run 53263006517](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53263006517)
at source `79933f5ef3a9f8c87a13c4fe0c97094def6cba4f`: all **488 raw database
snapshots** passed replay, and **13,645 indexed files / 7,471,364,254 bytes**
matched the published evidence index. That source and the final source produce
**byte-identical application and instrumentation APKs**. The intervening commit
changes only the display-output parser and its Python tests. The final CI repeats
the retained gate at `51d74cdf...`; its downloaded kit checksums, source and APK
identities were checked separately. Reports retain their actual source IDs.

Use [the verification procedure](../../STUDY_WORKFLOWS.md) and the existing
`verify_study_workflows.py`, `verify_learning_data.py` and
`create_learning_data_kit.verify_index` entry points to repeat these checks. CI
artifacts retain logs, execution records, databases/WAL, exports, screenshots and
UI hierarchies for 90 days. [Attempt history](ATTEMPTS.md) preserves failures and
their resolutions.

## Physical device and actual TalkBack

The selected **ELN-W09 / API 33** passed an in-place upgrade from the original
installed APK, the complete learning journey, a verified real backup round trip,
and another process restart. Every original learning row was preserved. The
post-restore comparison covers all fourteen persisted categories and unchanged
scores, source snapshots, annotations, context relationships and statistics.
Temporary settings were restored and read back, including the original **light**
app appearance, font, rotation, speech engine/locale, network, volume and
accessibility settings.

Actual **Google TalkBack built from pinned official source** passed the physical
navigation and announcement checks documented in [PHYSICAL.md](PHYSICAL.md).
These observations are separate from Compose semantics assertions. The operator
confirmed clear English speech, clear Chinese after selecting the Chinese eSpeak
locale, and complete offline word pronunciation. Digital loopback recording did
not clearly capture accessibility speech and is not claimed as audio-content
evidence. Raw user databases, identifiers and unreviewed images remain in ignored
local storage; only sanitized results are published.

The machine-readable [verification.json](verification.json) records exact source,
binary, tool and backup identities and separate coverage totals. Required
pre-review evidence is complete. Merge authorization, fresh `main` and
Source-to-Base checks, independent integrated acceptance and closure of #52
remain separate steps.
