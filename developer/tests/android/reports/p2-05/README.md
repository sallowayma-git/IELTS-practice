# P2-05 internal beta and compatible upgrade evidence

**Candidate validation passed on 2026-12-21.** The trusted
[Android run 50760575263, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50760575263)
passed its build, all existing device checks, four original-APK upgrade paths and
Beta packaging. The HONOR tablet update also passed, using identical application
APK bytes. This report supports review of [PR #25](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/25)
and [P2-05 / #10](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/10).
Merge, main verification and independent delivery acceptance remain pending.

## Build and internal distribution

| Property | Verified value |
| --- | --- |
| Source | `a72c32589c63c4d1f9b5de53a9b1fc983a9b58c6` |
| Version | `0.2.0-beta.1`, version code `2` |
| Application ID | `org.ielts.evo.android.debug` |
| SDKs read from APK | Minimum 26, target 37 |
| Application APK SHA-256 | `1f7e84646539458346690b875380488d28a7c441f61b0c585a9000eca843de23` |
| Test APK SHA-256 | `f6c8c062aab46c06bb5cf0ea47e4d67c4d6c46eb7128509d2d67c42a1ef12972` |
| Both APK signer SHA-256 | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |
| Content SHA-256 | `81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef` |
| Beta kit artifact | [17420388339](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50760575263/artifacts/17420388339) |
| Original Actions ZIP SHA-256 | `3866384b73b48f2d99961ac65e61e987a4ee3e88de2f29ddfc0c2f0ec5cd5c74` |
| Artifact retention | 90 days; expiry recorded as `2027-03-21T08:29:58Z` |

[build-info.json](ci/build-info.json) records exact provenance and manifests.
[artifacts.json](ci/artifacts.json) indexes the build, device, upgrade and kit
artifacts with their IDs, digests and expiry. The kit contains the exact tested
application APK, provenance, [checksums](ci/KIT-SHA256SUMS), English release notes,
upgrade instructions and validation index. All 13 listed files were checked after
download. It contains no test APK or private signing key.

The original Actions ZIP and extracted kit are retained locally under the ignored
`artifacts/p2-05/run-50760575263/` directory. This is an internal Debug build using
the existing authorized preview certificate; formal release-signing authority
and configuration are unchanged. [Release notes](RELEASE_NOTES.md) and
[upgrade instructions](UPGRADE.md) describe supported use and boundaries.

## Executed validation

| Check | Result |
| --- | --- |
| Versioned reading content conversion | Passed: 12 passages, 160 scored positions; content hash unchanged |
| Python tool tests | 52 executed, passed |
| JVM tests | 14 executed, no failures, errors or skips |
| Android Lint, application APK and instrumentation APK | Passed |
| Existing device checks | All 82 executions passed across 11 reports / 9 CI jobs |
| Original-APK upgrade checks | All four API/baseline paths passed |
| Physical HONOR ELN-W09 update | Data, restart and six portrait/landscape UI checks passed |
| Application content integrity | Packaged assets exactly match versioned main assets; no test fixtures |
| Offline manifest | No Internet permission; only the existing application receiver permission |

The device counts are independently verified in [validation.json](ci/validation.json)
and the [device reports](ci/devices/): API 26 baseline 28 and phone 3; API 37
baseline 28, large-font 2, wide layout 2; phone, compact, compact-large-font,
tablet and tablet-large-font 3 each; boundary 4. Missing, failed, skipped or
incomplete mandatory checks prevent packaging. The generated CI validation index
deliberately leaves physical and integration acceptance separate; the completed
physical evidence is linked below.

Local conversion, all 52 Python tests, 14 JVM tests, Lint and both APK builds also
passed. Failure-path coverage includes package/certificate/hash mismatches,
non-increasing target versions, expired baselines, business-data differences,
disconnected/failed ADB operations, invalid/incomplete database snapshots, WAL
contents, reused output directories and Android 8 shell behavior.

## Original historical upgrade matrix

The [baseline registry](../../upgrade-baselines.json) pins original run IDs,
artifact IDs, archive digests and both APK digests. No old source was rebuilt.
Each path used a separate fresh emulator, installed the original application and
original test APK, and seeded records through that APK's existing persistence test.

| API | Original distribution | Schema | Exact data comparison, restart and UI | Report |
| --- | --- | --- | --- | --- |
| 26 | [P1 run 50356874513](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50356874513), source `d823249abd136231cc89224feebe14288b76cb97` | 1 → 2 | Passed | [JSON](ci/api26-p1.json) |
| 37 | Same original P1 distribution | 1 → 2 | Passed | [JSON](ci/api37-p1.json) |
| 26 | [P2-04 run 50650915448](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50650915448), source `2616880948f0fdefb30b83a4bdf5c9c4e5b30e06` | 2 → 2 | Passed | [JSON](ci/api26-p2-04.json) |
| 37 | Same original P2-04 distribution | 2 → 2 | Passed | [JSON](ci/api37-p2-04.json) |

Each path executed one original seed, two dedicated read-only repository checks
in separate processes and one non-clearing UI journey: 16 instrumentation
invocations in addition to the existing 82 executions. Complete business rows,
content/score snapshots, answers, marks, positions, timers, annotation anchors and
version links survived `install -r`. P1 created valid empty annotation tables;
P2-04 retained both seeded versioned notes. Synthetic databases, logs, baseline
manifests and screenshots remain in the separate `android-upgrade-*` artifacts.

## Physical result and failed attempts

The [physical report](physical/README.md) and [sanitized verification JSON](physical/verification.json)
document the actual P2-04-to-Beta upgrade on HONOR ELN-W09, Android 13 / API 33.
Three drafts, four attempts, two annotations and one annotation-version row
survived exactly, including DataStore settings, across installation and two
launches. Existing draft, history and annotation screens reopened in both
orientations. Rotation settings were restored and read back. No new samples,
uninstall, data clear, root access or instrumentation were needed on the tablet.

The tablet used the build from `9bb73a4ff02b43f8b1fe2b4e45b2e69df5b4d3f2`,
run 50758243174. Its application APK is byte-identical to the final candidate
above; the original attribution is retained rather than claiming a second
physical upgrade. Raw physical data stays local; only reviewed screenshots and
aggregate checksums are published.

[Failed attempts](failed-attempts/README.md) retain the initial API 26 snapshot
failure, its shell-compatibility correction, and API 37 Quickstep ANR
interruptions observed during ordinary device tests. These attempts remain
failed; the complete successful trusted run is the candidate's acceptance-build
evidence. Ordinary PR checks still run independently with ephemeral signing and
do not require historical artifacts.

## Integration checkpoint

The starting main commit is `2616880948f0fdefb30b83a4bdf5c9c4e5b30e06`.
Its [Source-to-Base publication run 50650915456](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50650915456)
is successful. P2-05 does not modify that publishing workflow. The implementation
and Android 8 fix are signed conventional commits, verified by GitHub.

PR merge requires separate explicit authorization. After an authorized merge,
run `verify_beta=true` on the actual main source, verify Source-to-Base publication
and preserved original signed commits, and compare the main APK with the physical
APK hash. Reuse the physical evidence only for identical bytes; otherwise verify
the actual installed-version-to-main chain. Only then record independent issue
acceptance and close #10. P2-06 and phase acceptance remain separate work.
