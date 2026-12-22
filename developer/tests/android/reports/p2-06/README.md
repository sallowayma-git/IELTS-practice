# P2-06 integrated reading beta acceptance review

The integrated application at
[`5489f4c93d3c00f6530c2a02aab8e6b8119c4346`](https://github.com/k-undurkhaan-2/EVO-in-Android/commit/5489f4c93d3c00f6530c2a02aab8e6b8119c4346)
passes the complete beta.2 validation, including both P2-07 landscape adaptation
and P2-08 history management. This report brings the final-source results and
the seven independently accepted delivery records together for
[P2-06 / #11](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/11).

**This is the report-review checkpoint, not completed P2-06 or phase acceptance.**
The report PR still requires separately authorized merge and verification of the
resulting main commit. Final acceptance belongs in the issue's acceptance block;
the [P2 parent](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/5) and its
milestone remain open until every required delivery is accepted.

## Final application source and validation

[Android run 51070112466, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51070112466)
tested the integrated commit above with `verify_beta=true`. All **19 jobs** passed:
one build, 11 device jobs, six original-APK upgrade jobs and beta packaging.
The device jobs produce 13 report groups. No failed or skipped required execution
is included in the passing totals.

The ordinary [main push checks](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51068097814)
and [project lifecycle checks](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51068098086)
also passed on the same commit. P2-06 rechecked the retained original archives,
their extracted bytes, raw instrumentation logs, JVM XML, Lint output, upgrade
database comparisons and APK identities. This is a new evidence verification;
it does not claim that the existing CI or physical UI tests were executed again.

| Verification | Result |
| --- | --- |
| Reading conversion | 12 passages, 160 scoring positions; packaged content matches source |
| Python support/content tests | 66 passed |
| JVM tests | 14 executed; zero errors, failures or skips |
| Android Lint | Zero errors; nine existing version-availability warnings |
| Application and instrumentation APK assembly | Passed |
| Required device execution | 131 passed across 13 report groups on API 26/37 |
| History methods on baseline devices | All 15 new methods executed on each API |
| Original distributed APK upgrades | Six paths passed; 24 additional instrumentation stages |
| Project lifecycle tests | 44 passed in integrated CI and during P2-06 verification |
| Original Actions archives | All 21 SHA-256 digests and extracted file bytes rechecked |

The [machine-readable summary](verification.json) identifies this checkpoint.
[Raw evidence and verification details](ci/README.md) retain the exact run and
source association. [Lint XML](ci/lint-results-debug.xml) records one
`AndroidGradlePluginVersion`, three `GradleDependency` and five
`NewerVersionAvailable` warnings. Their reported versions are historical build
output, not a recommendation to update dependencies in this acceptance task.

## Mandatory delivery acceptance

The versioned roadmap requires eight direct delivery children of P2. Seven are
independently accepted; P2-06 is the remaining acceptance delivery. The current
scope has no approved deferred delivery or scope transfer. Phase parents and PRs
do not add delivery credit.

| Delivery | Independently accepted source and evidence | Final-source coverage |
| --- | --- | --- |
| [P2-01 / #6](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/6) | `bc8f0c0`; [integration PR #19](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/19) | Accepted Android history remains integrated; original-commit publication and both documentation sets are retained |
| [P2-02 / #7](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/7) | `70451cc`; [content PR #22](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/22) | Reviewed coverage and pinned provenance; 12 passages / 160 positions; scoring, explanations and retained snapshots |
| [P2-03 / #8](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/8) | `e794556`; [annotation PR #23](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/23) | Native create/revisit/edit/delete, content versions, Room migration, recreation/restart, phone/tablet, dark appearance and 200% fonts |
| [P2-04 / #9](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/9) | `2616880`; [adaptation PR #24](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/24) | Keyboard/navigation, rotation, compact/tablet/boundary layouts and enlarged fonts remain in final regression; original physical performance observations retain their historical scope |
| [P2-05 / #10](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/10) | `eeda35c`; [beta/upgrade PR #25](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/25) | Traceable beta.2 kit, unchanged authorized signer, six original-build upgrades and preserved learning data |
| [P2-07 / #26](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/26) | `c7cea4a`; [PR #28](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/28) and [PR #29](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/29) | Native-density landscape dual panes, independent scroll/input restoration, compact boundaries and 200% font checks |
| [P2-08 / #27](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/27) | `5489f4c`; [history PR #30](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/30) | Confirmed single/batch deletion, selection/cancellation/retry, atomic persistence, counts, restart, unrelated data preservation and beta.2 upgrades |
| [P2-06 / #11](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/11) | Pending report merge and exact-main verification | Collect final-source evidence, verify every delivery, then complete phase review and controlled closure |

[The acceptance registry](deliveries.json) retains each accepted delivery's exact
roadmap criteria, state, evidence URLs and acceptance-text digest. The issue
bodies remain the live authority for independent acceptance. Historical wording
about later tasks being Backlog describes those earlier checkpoints, not the
current P2-06 dispatch.

[Native Development links](native-links.json) were checked in both directions
for all eight implementation PRs, and their merged commits remain ancestors of
the integrated source. The fresh [read-only project audit](project-audit.json)
has no findings and confirms the 7/8 checkpoint before this report's acceptance.

## Device and upgrade coverage

| Profile group | Executed |
| --- | ---: |
| API 26 baseline | 43 |
| API 26 phone adaptation | 4 |
| API 37 baseline | 43 |
| API 37 baseline enlarged font / wide window | 3 + 3 |
| API 37 phone / compact / compact 200% / tablet / tablet 200% | 4 + 4 + 4 + 4 + 4 |
| API 37 layout boundary | 5 |
| API 37 physical-tablet dimensions at 100% / 200% | 5 + 5 |
| **Total** | **131** |

The original distributed P1, P2-04 and accepted P2-05 application/test APK pairs
seed their own data on API 26 and API 37. No historical application is rebuilt.
Every path performs seed, repository verification, independent restart
verification and UI reopening, for **six paths and 24 instrumented stages**.
Stopped database snapshots were independently compared after update and restart;
immutable history and annotation rows were also compared after UI reopening.
Drafts, answers, content/scoring snapshots and annotation-version associations
remain intact. P1 exercises Room 1 to 2; P2-04 and P2-05 retain Room 2.

The accepted P2-05 baseline is pinned to run `50784896286`, original build
artifact `17430703530` and source `eeda35c0574ee512f41b8cf54359744b708375a2`.
The final checks include 901-ID deletion and cross-batch rollback, failed-write
retry, stale saves/submissions, delayed count publication, fixed confirmation
targets, recreation/rotation, deleting the last history record and independently
retained annotations. Filtering, custom sorting and archiving were outside the
approved P2-08 scope; they are not missing P2 acceptance requirements.

## Physical evidence and artifact identity

The [beta.2 HONOR ELN-W09 record](https://github.com/k-undurkhaan-2/EVO-in-Android/blob/5489f4c93d3c00f6530c2a02aab8e6b8119c4346/developer/tests/android/reports/p2-08/physical/README.md)
was executed on 2026-12-22, on Android 13 / API 33 at native 1200 x 2000 pixels
and 280 dpi. It covers the real accepted P2-07-to-beta.2 installation, preserved
draft/history/annotation reopening in both orientations, native landscape panes,
default/200% text, cancellation, single/batch deletion, rotation and restart.
Only three dedicated UI-created samples were deleted. History counts were
5 -> 8 -> 8 after cancel -> 7 -> 5 -> 5 after restart; the four existing drafts,
five original attempts, two annotations and one version association survived.

The post-merge operation at `2026-12-22T13:23:41.696129Z` read back the installed
APK and already-stopped data. It did not install another build or repeat the UI
journey. [The sanitized readback](physical-readback.json) records that boundary.
P2-06 directly compared the retained installed APK with the integrated beta kit
and rechecked its matching data-comparison result. All use the same application
bytes. The P2-04 performance observations and P2-07-specific physical scenarios
retain their original source/APK applicability; they are not relabeled as new
beta.2 performance or UI executions.

| Final beta.2 identity | Value |
| --- | --- |
| Package | `org.ielts.evo.android.debug` |
| Version | `0.2.0-beta.2`, code `3`; min SDK 26 / target SDK 37 |
| Application APK SHA-256 | `f61782fa33745a2769aeea2a4462a5d1caf67be9395dbc09cb78cb084d64ff39` |
| Instrumentation APK SHA-256 | `cee93d61db103a11712c74512fc1ce7901f6071978e307b4cc3be86c844f2926` |
| Authorized preview certificate SHA-256 | `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f` |
| Reading pack SHA-256 | `81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef` |
| Beta-kit archive SHA-256 | `af5d250d0bb84b500d19bec50648101660b7c397154aff3e29e4bf3aaca9925f` |

The [integrated beta kit](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51070112466/artifacts/17551863284)
contains the exact tested APK, checksums, build provenance, release notes and
upgrade helpers. Its 90-day retention ends on `2027-03-22T13:31:12Z`; the complete
archives are also retained locally. The repository keeps a bounded evidence set
and [SHA256SUMS](SHA256SUMS). Physical databases and raw device dumps remain
private local files. Formal release-signing authority is unchanged.

## Publication, historical failures and completion gate

[Source-to-Base run 51068097853](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51068097853)
succeeded. A fresh [publication readback](publication.json) confirms Source/main
and Base/EVO-in-Android at `5489f4c93d3c00f6530c2a02aab8e6b8119c4346`. The three
original P2-08 commits and the merge commit retain identical SHAs, parents and
trees, with valid GitHub-verified signatures in both repositories. Earlier
delivery records retain their own original-commit verification evidence.

P2-03, P2-04, P2-05 and P2-07 record earlier emulator/launcher failures, skipped
steps, retries or cancelled workflow attempts. Their issue records and reports
remain unchanged. None of those attempts contributes to this final-source
131-execution result: run `51070112466`, attempt 1, independently passed every
required job. Latest workflow conclusions must not be used to overwrite an
earlier attempt's recorded outcome.

After separately authorized merge of this report PR:

1. Wait for ordinary main checks and original-commit publication to complete.
2. Dispatch the Android workflow on that exact main commit with
   `verify_beta=true`; verify every job, raw report, archive and APK identity.
   Keep the existing physical evidence only where application bytes match;
   otherwise resolve the difference and complete applicable physical validation.
3. Record real merged-report, CI, artifact and publication URLs after
   `<!-- evo-acceptance -->` in #11, then close it as completed and set Done.
4. Recheck all mandatory/additional P2 deliveries and open PRs. With no unresolved
   blocker, move the phase to In Review and use `projectctl.py close-phase P2`
   with the immutable merged-report URL and final acceptance evidence.
5. Read back phase/milestone closure and an 8/8 accepted-delivery audit. Preserve
   the existing schedule and P3's undispatched state.

No application behavior, public API, data schema, beta version or signing setting
changes in this report. A report merge alone is not delivery or phase acceptance.
