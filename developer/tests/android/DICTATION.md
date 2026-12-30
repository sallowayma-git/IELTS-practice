# P4-04 offline vocabulary dictation contract

The operator approved this contract on 2026-12-30 before implementation.
The candidate is **0.3.0-beta.4 / version code 11**, Room **6**, backup
format **5**. Preserve `org.ielts.evo.android.debug` and the authorized
internal preview certificate. Submit incremental signed English commits and
complete evidence, stopping at In Review. Merge and independent integrated
acceptance require separate authorization.

## Pronunciation inventory and availability

Production uses Android's installed TextToSpeech engines and voices, not a
bundled voice, remote pronunciation API or downloaded audio. Voice resources
and their licenses belong to the installed provider. The application neither
redistributes them nor declares Internet permission. Show the actual engine,
version, voice and locale; record the successful voice in each learning item.
An installed offline English voice is a prerequisite, not a promise that every
Android image includes one. Users manage installation in system TTS settings.

Only select English voices whose `isNetworkConnectionRequired` is false and
whose features exclude `KEY_FEATURE_NOT_INSTALLED`. Check before `setVoice`,
which can otherwise trigger a resource download, and verify the selected voice
again. Prefer the default engine's eligible current voice, then British,
American and other English voices. Rate and pitch are 1.0. Provide explicit
engine/voice selection, settings and recheck controls. An unavailable saved
voice requires an explicit replacement; never silently substitute an online
voice. See the Android [engine resource contract](https://developer.android.com/reference/android/speech/tts/TextToSpeech.Engine),
[voice API](https://developer.android.com/reference/android/speech/tts/Voice),
[utterance callbacks](https://developer.android.com/reference/android/speech/tts/UtteranceProgressListener)
and [audio focus rules](https://developer.android.com/media/optimize/audio-focus).

The reproducible test-only engine is **eSpeak NG 1.52.0**, official source
`4870adfa25b1a32b4361592f1be8a40337c58d6c`,
[official Android release](https://github.com/espeak-ng/espeak-ng/releases/tag/1.52.0).
Download `espeak-1.52.0-signed.apk` (10,446,659 bytes), SHA-256
`741b46abf84d843f9b0cce80136f60ffee9b9fe591601b9701aa2a9ff99c9ddf`.
The upstream [license declaration](https://github.com/espeak-ng/espeak-ng/blob/4870adfa25b1a32b4361592f1be8a40337c58d6c/README.md#license-information)
is GPL-3.0-or-later; retain source and COPYING references with test provenance.
Install only on disposable API 26/37 emulators, open its Activity to extract
bundled resources, and verify the production adapter with networking disabled.
The APK contains x86_64 support and is not included in the product APK or kit.
Record actual engine/voice, nonempty synthesized audio and completion/replay.
Controlled substitutes cover failure paths; they do not replace real synthesis.

## Exercise and scoring

The Vocabulary entry contains a Dictation area with creation, unfinished rounds
and newest-first completed results. Multiple unfinished rounds coexist, sorted
by last saved time. Only the open round receives input or playback callbacks.
Deletion requires confirmation and affects only that selected round.

Manual selection supports search, checkboxes, select all filtered entries and
clear selection. Quick creation randomly selects 10 or 20 distinct normalized
headwords, or all available when fewer exist. Group selected meanings by the
answer normalization below; keep every selected definition/context. Choose the
first entry in existing newest-first order as the representative spelling.
Revalidate the selected entries in the creation transaction. Changed/deleted
selections require refresh, not silent omission. Shuffle once and persist the
order with independent frozen vocabulary snapshots; subsequent vocabulary edits
or deletions cannot rewrite a round. Reject empty or over-TTS-limit headwords
before creation with an actionable message.

Each word has replay, input, submit and "I do not know" controls. Hide its word,
definitions, notes and contexts, including accessibility semantics, until its
answer is committed. At least one successful playback is required to submit.
An explicit unknown/blank answer is wrong. A committed answer cannot be edited;
show feedback and advance only on Next. The final answer atomically writes an
immutable whole-round result and removes that draft. Repeated submission returns
the same stored result. Review shows original/input spelling, correct/total,
each outcome, selected definitions and frozen contexts.

Comparison policy **1** applies NFC, Locale.ROOT lowercase, trims Unicode
White_Space and collapses consecutive whitespace to one ASCII space. Freeze
the same whitespace set in Kotlin and Python. Punctuation, apostrophes,
hyphens, word forms and spelling differences remain significant. No fuzzy
matching or dictionary re-query changes a recorded answer.

Use unique utterance IDs, explicit initialization/playback deadlines and
completion callbacks: enqueue success is not playback success. Stop on focus
loss, noisy audio route, leaving the screen or backgrounding. Preserve input
and require manual replay; never auto-submit/advance after interruption.
Reject stale round/item/request/generation callbacks. Rotation retains state;
process restart resumes the last committed input, feedback and item order.
Reuse foreground practice timing, excluding pause, background and feedback.

## Persistence and replacement

Add independent `dictation_drafts` and `dictation_attempts` tables with an additive
5-to-6 migration. Preserve the full 1-to-6 chain and every existing column/raw
JSON. Snapshot IDs identify source vocabulary without deletion cascades.
Drafts persist item order, current index/feedback, inputs/outcomes, successful
play counts and actual voice provenance, rule version, timestamps, duration and
revision. Attempts retain their exact final snapshot. Writes use the shared
coordinator, revision checks and restore generation. Save indicators advance
after commit; failed writes keep input for retry. Flush before switching rounds,
leaving or restoring. Stop audio and invalidate prior sessions after replacement.

Export format 5/database 6 with `dictationDrafts` and `dictationAttempts`, all
thirteen categories in one snapshot and verified replacement transaction.
Import formats 1/2/3/4/5 with database versions 2/3/4/5/6; preserve legacy
normalization and provide empty dictation for old formats. Preview and final
confirmation explicitly explain clearing current dictation. Retain existing
size limits, rollback, stale-preview confirmation and empty replacement rules.
Use journal fingerprint 5; freeze 1-4 serialization. Old comparisons require
empty dictation and their original eligibility conditions, without adding new
default fields to old fingerprint bytes. Voice packages are external prerequisites,
not backup payloads; restored unavailable voices need explicit reselection.

## Candidate gates

Retain the existing 350 device executions across 13 configurations and six
observed restore interruptions. Add business, repository, migration, UI, audio,
failure and real process-stop checks on API 26/37. Cover multiple simultaneous
drafts, selection/shuffle, comparisons, per-item feedback, repeated finalization,
failed writes, source edits/deletions, old callbacks, rotation, keyboard, dark
appearance and 200% fonts. Stop real processes at saved-input, playback,
saved-feedback and final-commit checkpoints, then independently compare data.

Pin accepted original P4-03 to source
`fd263e86b6d30b22b7f4e36e8cfc1e9b75ce7a89`, run `52551695281`, artifact
`18158041177`, archive SHA-256
`d1a5ca2512bfff9ff837b3797343d1674a8bf240bf49e9bcd8f382846d340a1c`.
Application SHA-256: `f0645484a29b1ac50d9516af7b427d246bf5cc3229501742be54d1b26dc5774f`.
Test APK SHA-256: `3a34d5e0055458fc18c106fdadd6eb68a4a2b359d4d9218abbf1f8a5678e0aef`.
Require **22** unchanged-original-APK upgrades, **14** legacy forward imports
and **12** old-app format-5 rejections. Never rebuild historical APKs.

Pass content/dictionary conversion, Python, lifecycle, JVM, Lint and both APK
builds. The `verify_dictation` workflow and independent evidence verifier bind
raw logs, screenshots, all-column database snapshots and archives to exact
source, APKs and signatures, with 90-day retention. Package the tested bytes.
Physical integrated acceptance remains P4-07; statistics and integrated
compatibility remain P4-05/P4-06. Preserve the existing owner and 2026-12-30
through 2026-12-31 schedule. This delivery does not accept or close the phase.

## Reproducible speech test preparation

`run_dictation_checks.py` verifies both the downloaded and installed APK against
the approved digest, then launches eSpeak's exported `DownloadVoiceData` activity.
Despite its historical name, this activity extracts the APK's bundled
`R.raw.espeakdata` archive; it does not fetch voice data. The runner waits for
`version`, `intonations`, `phondata`, `phonindex`, `phontab` and `en_dict` in its
device-protected resource directory before disabling all non-loopback network
links. Both the initial and final routing checks must have no default route.
The runner waits for the installer activity to finish, then force-stops the
test engine and records an empty process lookup. It rechecks all six resources
after that stop and verifies the completion version against the pinned APK's
`raw/espeakdata_version` (`res/KJ`):
`a65a7d90fcc24719787bbf278e18c48d6e42d164473ab181db9337834e4bf56c`.
It does not reopen the settings activity, which can initiate another extraction
or reopen `CheckVoiceData` during display/font/night changes and steal the
foreground from the application. The production TTS adapter
must then bind and start the installed service itself. The independent gate
requires this stopped-process evidence as well as actual offline speech,
completed replay, stable application focus and every existing UI assertion.
See the pinned [resource installer source](https://github.com/espeak-ng/espeak-ng/blob/1.52.0/android/src/com/reecedunn/espeak/DownloadVoiceData.java)
and [resource readiness contract](https://github.com/espeak-ng/espeak-ng/blob/1.52.0/android/src/com/reecedunn/espeak/CheckVoiceData.java).

The test service selects `en-gb` / `en-GB`, requires two distinct completed
production requests and positive audio/nonzero-byte counts, and writes those
observations to `offline-tts.json`. Protected noisy-audio broadcasts are injected
with root only inside the disposable emulator. The application itself requests
no elevated permission. Production calls the user's installed system voice and
does not package, fetch or modify eSpeak.
