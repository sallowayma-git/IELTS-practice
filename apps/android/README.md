# Android reading preview

## Build

Use JDK 17, Python 3.12, Android SDK Platform 37.0 and Build Tools 37.0.0. Set `JAVA_HOME` and `ANDROID_HOME` (or specify `sdk.dir` in an untracked `local.properties`). The wrapper pins Gradle 9.6.0 and verifies its SHA-256. Dependency versions are pinned in `gradle/libs.versions.toml`.

From the repository root:

```sh
python developer/tests/android/convert_reading.py --check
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

`app` is the only Android module. `domain` contains serializable content/snapshot models, the independent scorer and a monotonic practice clock. `data` implements `ReadingRepository`, Room transactions and DataStore display preferences. `ui` uses Compose and a ViewModel/StateFlow. UI code does not access Room directly.

Room schema version 1 has one draft per passage and one immutable attempt per submitted draft ID. Each draft and attempt carries its content snapshot; updates to the packaged content cannot silently change an existing history detail. Draft revision checks reject stale replacements. Submission scores, inserts history and removes the draft in one transaction. Repeating a submission returns the original attempt.

Input is reflected immediately and queued for serialized persistence. The saved indicator advances only after Room commits. Leaving or submitting waits for pending saves; failures retain the current input and expose a retry. The timer uses elapsed realtime and excludes background, manual pause and time away from practice. Its accumulated value is persisted with edits and periodically while active.

The UI switches between passage/questions on phones and shows two panes at available width >= 840 dp and content height >= 480 dp. Each pane retains its own list position. The application supports system, light and dark appearance through DataStore.

## Scope

Included: category/title filtering, all question types in the curated selection, marks, resume, submission confirmation, per-question answers and existing explanations, history, responsive native layout.

Deferred: AI, writing, listening, vocabulary, desktop synchronization, import/export, full exam simulation, annotations, dictionary lookup, store publishing and release signing. Single-passage accuracy is not converted to an IELTS Band.
