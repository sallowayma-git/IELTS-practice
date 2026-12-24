# P3-02: backup preview and complete restoration

This report accompanies [PR #39](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/39)
for [P3-02 / #33](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/33).
The candidate is **0.2.0-beta.4 (version code 5)**, package
`org.ielts.evo.android.debug`, Room schema 2. Delivery ends at review submission;
merge and independent main integration acceptance require separate authorization.
P3-03 through P3-06 retain their existing scope.

## Behavior and contracts

Settings opens Android's `OpenDocument` picker. The importer copies the selected
file into private staging and validates that same content before preview and
again before restore. Preview identifies backup time, source version, compatible
format/database and all four backup/local counts. A separate confirmation
replaces drafts, history, annotations and article versions; empty backups clearly
warn that these categories will be cleared. Appearance settings remain local.

The [backup contract](../../BACKUP_FORMAT.md) fixes import limits at ZIP 32 MiB,
manifest 64 KiB and actual decompressed payload 32 MiB. Validation covers exact
root entries, required metadata, package, format 1/database 2, UTF-8, ZIP length
and CRC, payload SHA-256, counts, duplicate identities and annotation references.
Compatibility depends on the format, database and snapshot structure; source
application version is displayed rather than used as a version-order gate.

Restore rechecks the local fingerprint and refreshes an outdated preview for
renewed confirmation. The four-table replacement and readback comparison occur
in one Room transaction. Shared write coordination drains existing writes and
rejects obsolete queued writes; the UI drains its save queue and invalidates old
practice, history-selection and annotation-edit state after commit. Export and
restore are exclusive. Rotation retains the flow, repeated actions are ignored,
and a started restore waits for the transaction result. Each ViewModel owns a
distinct operation token and retains it through cancellation cleanup; disposal
of a blocked or older instance cannot release another instance's operation or
remove its active staging files.

A private journal records only an operation ID and data fingerprints. Startup
compares the complete current data with the before/after states, reports the
observed result and cleans staging without replay. Failed validation or a rolled
back transaction preserves the old state. Cleanup failure after commit remains a
successful restore with a cleanup warning.

## Exact build

- Tested implementation: `9357abab16f7e28806a1c9343538df34b960362d`.
- Trusted build and beta verification: [run 51544205712](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51544205712).
- APK SHA-256: `6265478a0666fac1d8dcaa05619c7116703f409b2746cae317aab4e3316eebe6`.
- Test APK SHA-256: `0f62247ae9d3fb4ca4ee29ba910e9079d7fe4e106e7a20fbb617f348548bddd9`.
- Authorized preview certificate SHA-256: `6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
- Distribution: [verified beta kit, artifact 17750973539](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51544205712/artifacts/17750973539).

The downloaded APK manifests, both signatures, hashes and JVM/Lint XML were
independently checked. The application APK is byte-identical to the `cea5ec2`
build installed and verified on HONOR. The subsequent `9357aba` commit changes
the physical evidence collector and its regression test to require a fresh UI
hierarchy after every successful dump. PR builds use an ephemeral signer and
are not the preserving-upgrade distribution.

The final review follow-up changes evidence documentation only. No application
or test source changes after the tested build. The PR workflow reruns the build
and device matrix for that evidence commit.

## Verification

The trusted workflow completed the following checks. The beta kit additionally
requires matching build provenance and every device/upgrade report before packaging.

| Check | Result |
| --- | --- |
| Reading conversion | 12 passages, 160 questions; packaged source checks pass |
| Android Python suite | 71 tests pass |
| Project lifecycle suite | 44 tests pass |
| JVM suite | 39 tests pass, no skips |
| Android Lint | 0 errors, 14 warnings |
| Application and test APK builds | Pass |
| Room schema | Remains version 2 |
| API 26/37 device matrix | 215 executions pass, no skipped tests |
| Observed restore process terminations | 6 checkpoints, each followed by a passing independent restart check |
| Original-APK upgrade matrix | All 10 paths pass |
| Original beta.3 export/restore | Pass on API 26 and API 37, including restart comparison |
| Beta packaging | Pass; all 13 downloaded manifest entries independently verified |

[Machine-readable verification](verification.json) records the exact build,
all 23 successful workflow jobs, device counts, six interruption/restart pairs,
ten upgrade paths and independently checked beta-kit provenance.

Lint warnings comprise two empty-super-call suggestions, three KTX suggestions,
and nine pinned dependency/Gradle update notices. No dependency or toolchain
version is changed by P3-02.

The device gate verified 215 completed executions: API 26/37 baseline suites,
enlarged-text and wide-window flows, compact/phone/tablet/boundary profiles, and
the HONOR-size profiles. Each API observes three live process checkpoints
(reading, uncommitted transaction and committed replacement), force-stops that
process, then verifies every column in a fresh process. The six interrupted
instrumentation invocations are recorded separately and never counted as passing
JUnit tests.

The API 26/37 baseline suite includes 63 repository, ViewModel and UI tests,
including operation ownership during paused cancellation cleanup. Together with
persistence and restart checks, each phone baseline executes 74 tests. The
remaining baseline profiles execute ten tests and the adaptation profiles 57.
Dark confirmation screenshots at 200% font were visually checked in portrait
and landscape; the body scrolls while both confirmation and return remain visible.

The upgrade gate verified all eight previous paths and original beta.3 on
API 26/37. The beta.3 application actually exports through `CreateDocument`;
beta.4 selects that document through `OpenDocument`, previews and restores it,
then compares the restored state after restart. The original export fixture is
isolated from the independent upgrade fixture in the disposable emulator.

Original beta.3 provenance is pinned in [upgrade-baselines.json](../../upgrade-baselines.json):
run `51350284600`, `android-build` artifact `17668284435`, source
`a92578db8b0e08837a47dfac03530e51031d6139`. Its archive SHA-256 is
`a58160c3f02202a7f30a72d1ebab4d34107b394fe41bc9e6d7af75f45635e38b`,
application SHA-256 is `4e1c5ce851880be60d286171b85f4f9a8b93ce99fca0519ac1d55150fef4e191`,
and test APK SHA-256 is `e86045f4c91d1e5df9abf8d0699e5e205ed6ac90c87ff1bb8350c97af2c76c4d`.
The original distributed APKs are downloaded and verified, never rebuilt.

## HONOR preserving verification

[Sanitized physical evidence](physical/verification.json) records 16 passing
checks on the final candidate on the authorized HONOR ELN-W09. Its stopped
baseline contains 4 drafts, 5 attempts, 2 annotations and 1 article version.
The original beta.3-to-beta.4 transition first verified an actual beta.3 export
against every database column, then checked preserving upgrade, same-source
restoration and restart.

After the lifecycle ownership change, a fresh stopped snapshot and independently
verified actual export preceded the preserving beta.4-to-beta.4 candidate update
at version code 5. The final candidate's upgrade and restart, preview in both
orientations, cancel after confirmation, confirmed same-source replacement and
subsequent restart all preserve every column and appearance preferences. The
report identifies both transitions and the exact final APK, rather than treating
an earlier candidate's physical results as final-candidate evidence.

Drafts, history and annotations were then reopened in portrait and landscape.
Exact pre/post restoration comparisons precede this UI journey: reopening a
practice can legitimately advance its timer, revision and scroll position. The
later UI check verifies unchanged answers, marks, draft identities, asset JSON
and immutable history/annotation/version records.

Real databases, WAL/SHM, preferences, backup ZIPs, device identity and UI captures
remain in ignored local artifacts. Public evidence contains aggregate counts,
hashes and outcomes only. The application was upgraded with `install -r`; no
uninstall, data clear, rooting or clearing instrumentation ran on the tablet.

## Recovery and distribution

See [release notes](RELEASE_NOTES.md) and [upgrade/recovery steps](UPGRADE.md).
Backups remain unencrypted and should be stored in a trusted location. Export
current data before replacing it; restoration merges no records and provides no
automatic undo. The beta kit is packaged only from the exact tested APK after
all required device and upgrade reports pass. Retain a local copy and verify its
`SHA256SUMS`; Actions artifact retention is finite.

Earlier P3-01 and P2 acceptance reports remain unchanged. The Project audit has
no structural findings; issue #33 and PR #39 are natively linked and retain P3,
Data, P1, the existing owner and milestone 3. P3 remains In Progress.
