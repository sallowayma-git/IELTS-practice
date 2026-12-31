# Android reading practice

The P4-05 candidate is **0.3.0-beta.5 (version code 12)** with learning statistics in **记录 → 学习统计** and history management in **记录 → 练习历史**. Reading, independent reviews, vocabulary viewing and completed dictation show saved activity and time, with weighted accuracy where applicable and separate unfinished totals. See the [statistics contract](../../developer/tests/android/STATISTICS.md) and [candidate and recovery guide](../../developer/tests/android/STATISTICS_RECOVERY.md). The independently accepted dictionary, vocabulary collections, reading sets, mistake reviews and offline dictation remain available. Physical study-tools acceptance belongs to P4-07.

The independently accepted internal stable distribution is **0.2.0 (version code 7)**. It
retains the Debug channel, package ID and authorized preview certificate.
See the [P3-04 release notes](../../developer/tests/android/reports/p3-04/RELEASE_NOTES.md),
[installation instructions](../../developer/tests/android/reports/p3-04/UPGRADE.md)
and [validation report](../../developer/tests/android/reports/p3-04/README.md).
Only a complete `android-stable-kit` has passed the exact-APK physical packaging gate.

Use the [backup and recovery guide](RECOVERY.md) for the exercised export,
preview, replacement, interruption and recovery procedures for this stable artifact.

Settings supports unencrypted learning-data backup export through the system document picker.
The versioned ZIP retains drafts, immutable history, annotations, frozen content versions, mistakes, review progress, vocabulary, dictation and vocabulary viewing time;
it excludes appearance settings and the rebuildable dictionary. Export verifies the saved bytes before reporting success.
**Select backup and restore** opens the system picker, validates compatibility and shows backup/local counts.
A second confirmation completely replaces all fourteen learning tables; an empty backup clears them. Legacy formats 1–3 restore empty vocabulary; formats 1–4 restore empty dictation; formats 1–5 restore empty vocabulary timing. Both preview and final confirmation explicitly warn about clearing these categories.
Appearance settings are preserved. Export current data first. Import is limited to a 32 MiB ZIP,
a 64 KiB manifest and a 32 MiB decompressed payload. See the [backup format](../../developer/tests/android/BACKUP_FORMAT.md).

## Build

Use JDK 17, Python 3.12, Android SDK Platform 37.0 and Build Tools 37.0.0. Set `JAVA_HOME` and `ANDROID_HOME` (or specify `sdk.dir` in an untracked `local.properties`). The wrapper pins Gradle 9.6.0 and verifies its SHA-256. Dependency versions are pinned in `gradle/libs.versions.toml`.

From the repository root:

```sh
python developer/tests/android/convert_reading.py --check
python developer/tests/android/convert_dictionary.py --check
python -m unittest discover -s developer/tests/android -p 'test_*.py' -v
cd apps/android
./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug :app:assembleDebugAndroidTest
```

On Windows, use `gradlew.bat`. Install SDK packages with:

```sh
sdkmanager 'platforms;android-37.0' 'build-tools;37.0.0' 'platform-tools'
```

The Debug APK is `app/build/outputs/apk/debug/app-debug.apk`. Install it with `adb install -r app/build/outputs/apk/debug/app-debug.apk`. This preview uses the development signing key and application ID `org.ielts.evo.android.debug`. Trusted branch and manually dispatched CI builds restore the authorized persistent internal key from the repository Actions secret `ANDROID_PREVIEW_KEYSTORE`. Its certificate SHA-256 is `60:14:30:0A:67:2E:87:B6:6E:B3:94:24:8C:C5:20:77:A2:58:AC:98:E5:56:CE:AF:A5:9B:70:3F:73:0A:AD:1F`. Updates signed with this key retain installed data through `adb install -r`; keep a secure backup of the key. Pull-request builds use an ephemeral Debug key and cannot replace this accepted preview. Local builds also require the same authorized key at `~/.android/debug.keystore` for upgrade compatibility. This is an internal development credential, not a release key. Do not commit signing keys.

The minimum device API is 26. Compile and target API are 37. The packaged reading data makes the first launch and the entire practice journey available without a network connection. The application declares no Internet permission. Uninstalling clears local practice data.

## Structure

`app` is the only Android module. `domain` contains serializable content/snapshot models, the independent scorer and a monotonic practice clock. `data` implements `ReadingRepository`, `ReadingSetRepository`, `MistakeReviewRepository`, Room transactions and DataStore display preferences. `ui` uses Compose and a ViewModel/StateFlow. UI code does not access Room directly.

Room schema 7 adds vocabulary viewing records with stable identities and cumulative timing revisions. The complete 1-to-7 migration chain preserves existing columns and original JSON; 6-to-7 only adds the timing table and its index, without inventing historical time. Schema 6 introduced dictation, schema 5 vocabulary entries and frozen contexts, schema 4 independent mistake sources and reviews, schema 3 separate set practice and schema 2 versioned annotations. Original submission saves history, collects mistakes and removes its draft atomically. Repeated submission returns the original attempt. Review submission is separately idempotent and does not create reading history. Each snapshot retains its content version; packaged-content changes cannot silently change an existing detail. Revision checks and restore generations reject stale writes.

Input is reflected immediately and queued for serialized persistence. The saved indicator advances only after Room commits. Leaving or submitting waits for pending saves; failures retain the current input and expose a retry. The timer uses elapsed realtime and excludes background, manual pause and time away from practice. Its accumulated value is persisted with edits and periodically while active.

The UI switches between passage/questions on phones and shows two panes at available width >= 840 dp and window height >= 480 dp, including the practice controls. While the keyboard is visible, two panes additionally require at least 480 dp of remaining reading height; shorter windows retain the focused question in one pane. The controls occupy at most 40% of the available height and remain independently scrollable with enlarged text. Each pane retains its own list position. The application supports system, light and dark appearance through DataStore.

## Passage annotations

Long-press text within a passage block and use the native selection handles, then choose **添加批注**. Save an optional note or leave it empty for a highlight. The **批注** list can locate, edit and delete notes. Selecting an identical range reopens its annotation; partially overlapping ranges remain separate. Highlights use theme-aware foreground/background colors, and note controls remain scrollable above the keyboard with enlarged fonts.

`AnnotationRepository` stores annotations independently of answers and scores. Identity includes the asset ID, content schema, source payload hash and serialized rendered blocks. Anchors retain block and UTF-16 offsets plus the exact quote; Unicode surrogate boundaries and snapshot correspondence are validated. Matching content versions share notes across practice and history without modifying an attempt. **其他版本** opens the independently retained snapshot without opening or replacing a draft; anchors are never automatically moved to revised text.

Only committed writes display success. Failed writes retain the input or original record for retry. Editor state survives Activity recreation; saved annotations survive process restart. Unsaved editor text is not guaranteed across process death. The schema-1 migration fixture, version isolation, stale writes, native selection, history sharing and separate-process checks run in the Android test suite.

## History management

Open **记录 → 练习历史**, then use **删除** on a history card for one record, or **管理** to select multiple records.
**全选** includes every existing history record, including those outside the viewport;
it does not automatically include subsequently added records. Confirmation freezes
the selected IDs and states that the review and answer snapshots cannot be restored.
Canceling keeps the records and selection. A failed write keeps the confirmation
open for retry; controls are disabled while a deletion is running.

Deletion batches at most 900 IDs per SQL statement in one Room transaction. No
history or count is removed optimistically: Room's committed history flow updates
the list, library total and per-passage counts. Other attempts, active drafts and
versioned annotations are untouched, including notes whose only history record
was deleted. Their older passage remains accessible through **查看其他版本**.
Selection and confirmation survive Activity recreation but reset after process
termination; committed deletion survives both. Filtering, custom sorting,
archiving and undo are outside this increment.

## Scope

Included: category/title filtering, all question types in the curated selection, marks, resume, submission confirmation, per-question answers and existing explanations, history, responsive native layout, versioned within-block passage annotations, offline passage/search dictionary lookup and persistent vocabulary with frozen paragraph contexts.

Deferred: AI, writing, listening, desktop synchronization, content import/export, full exam simulation, cross-block selections, question annotations, store publishing and release signing. Single-passage accuracy is not converted to an IELTS Band.
