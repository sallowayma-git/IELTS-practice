# P4-07 physical device and actual TalkBack observations

Checked on **2027-01-02** on the explicitly selected **ELN-W09, Android API 33**.
The application SHA-256 is
`34699c375645fa43725a7fdaa8f008f7aae479d88a836a887ad5edb60c511efb`.
The installed bytes were read back and matched the final trusted build at
`51d74cdf6d0e1e1d15de4e25809b41c4acd6b122`. The earlier trusted build used for
the in-place installation produced the same application bytes.

## Data protection and real UI journey

Before the upgrade, current edits were saved through the UI, an actual document
export was verified against the stopped database, and database/WAL/preferences
copies were preserved. The original package was **0.2.0 / 7**, Room **2**, with
APK SHA-256 `26ab6a00fa412a757309daa152bf59125a77330c7769b4d9ca86810420d7ad29`.
The existing package and authorized signer were checked before an in-place
upgrade to **0.3.0-beta.6 / 13**, Room **7**. Original fields, immutable history,
annotations and content relationships survived migration unchanged.

All business operations used normal touch, Android's document picker or a
temporary UHID keyboard. The device was not cleared or rooted; no business
instrumentation APK, fixtures or fault injection were used.

| Check | Observation and independent comparison |
| --- | --- |
| Complete reading and restart | A new identifiable set draft held input across all three passages. Pause, rotation and a fresh process retained input and elapsed time. All 40 positions were then filled, with Q14 deliberately wrong. |
| Reading submission | Result **39/40**; the original content snapshot and saved duration remained consistent. |
| Independent mistake retry | The new mistake was retried correctly, producing **1/1**. The original set result and all pre-existing history remained unchanged. |
| Contextual vocabulary | Native text selection on the original passage opened offline lookup. Saving one dictionary entry retained its exact source title, paragraph and selected-word context. |
| Dictation interruption | Unfinished input and paused elapsed time survived another process restart. Voice selection was retained. |
| Real offline pronunciation | Airplane mode was enabled and Wi-Fi disabled; there was no external gateway route. eSpeak completed two plays. The device operator confirmed a complete, clear word pronunciation. |
| Dictation submission | The round completed **1/1**. The result retained the frozen vocabulary/context snapshot. |
| Statistics and layout | All four modules were reachable in dark appearance and 200% font, including portrait scrolling and landscape two-column cards. Displayed scores, counts and durations matched independent database calculations. |
| Actual export | A new format-6 export included every original record and the new learning records. All fourteen categories were compared field for field with the stopped database. |
| Preview cancellation | Normal UI cancellation reported no changes. Every table, stored snapshot, statistic and appearance preference remained identical. |
| Restore and another restart | Only the newly verified complete archive was restored. All fourteen categories, source snapshots, vocabulary context and recalculated statistics matched both immediately after restoration and after another process restart. |
| Final preservation | The final snapshot still matched the completed journey, including after the unmatched-word accessibility check. All original learning rows remained unchanged. |

The actual post-journey backup SHA-256 is
`ad4373ef7b6adba1c8f970b04c101f5139687caa2436cdc1a31973255f841e3a`.
The archive itself contains real user data and remains private. The original
pre-upgrade export, stopped snapshots, action logs, UI trees, screenshots and
comparison reports are retained in ignored local storage through at least
**2027-04-02**. Public results omit device identifiers and original user records.

## Actual TalkBack, separate from automated semantics

The official store route was unavailable for this check. The verification tool
was built from the unmodified official Google TalkBack source at
[`229212fdf5842191d0a93fc95d9ca1423b346866`](https://github.com/google/talkback/commit/229212fdf5842191d0a93fc95d9ca1423b346866)
in [run 53256030484](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/53256030484).
This is an **official-source open-source build, not a Google Play release**.

- Package: `com.android.talkback`.
- Version: `TfPu_release_16_2-2027_01_02_0547`, version code `0`.
- APK SHA-256: `a40bfaa84fa9a48a6b422e26ed3cfde156c31d20883ce48c0ee6c687b78ab2a9`.
- Build certificate SHA-256: `9e22deea866b78a07069ed6721d56b8a154b6afee8a676d35bf1f324b6c243b1`.
- Pronunciation engine: official eSpeak **1.52.0**, English voice `en-GB / en-gb`.
- eSpeak APK SHA-256: `741b46abf84d843f9b0cce80136f60ffee9b9fe591601b9701aa2a9ff99c9ddf`.

The service was actually enabled and bound. Real keyboard navigation used
TalkBack's Meta+Left/Right and Meta+Space actions through the official scrcpy
5.2 UHID protocol. Focus movement, activation and automatic scrolling were
observed on the device; TalkBack speech/TTS event logs record named controls and
result announcements. No vendor screen reader was substituted.

| Actual reader check | Observed coverage |
| --- | --- |
| Linear navigation and activation | Library, set selection, reading controls, retry, lookup, dictation, statistics and restore confirmation. Selected tabs and passage controls were announced. |
| Headings and panel names | Reading headings and the named offline-lookup/detail panels were announced; focus entered and left dialogs. |
| Voice choices | Selected and unselected radio states were announced. The list automatically scrolled through the choices to the return button, including at 200% font. The dialog remained open across rotation. |
| Input and keyboard | Dictation input was entered with the reader active, retained after restart, and later submitted. Lookup input and the unmatched-word state were also reachable. |
| Status and outcome announcements | Vocabulary saved state, reading **39/40**, retry **1/1**, dictation **1/1**, and backup restoration success were observed as user-result speech. The unmatched-word message was read on focus. |
| Timer and autosave | Running study status remained readable on explicit focus; periodic updates were observed without unsolicited timer/save speech while focus was elsewhere. Automated tests separately assert the absent live region. |
| Dictation answer concealment | Before answer entry/submission, navigation exposed playback status and the named input, without the expected word or its meaning/context being exposed as answer content. |
| Appearance and reachability | Important controls were exercised in both orientations, dark appearance and 200% font, with automatic scrolling to controls and dialog actions. |

The device operator confirmed clear English speech. Chinese was initially unclear
and was confirmed clear after selecting Chinese in eSpeak's system language
settings. The operator separately confirmed complete, clear offline word audio.
REMOTE_SUBMIX recordings did **not** clearly capture accessibility speech; these
recordings are not successful audio-content evidence. Evidence consists of actual
navigation, device focus observations, speech events and the operator's audible
confirmations. Save-failure injection is covered by automated validation, not by
claims of fault injection on this physical device.

The checks follow the distinction between manual reader testing and automated
checks in the [Android accessibility testing guide](https://developer.android.com/guide/topics/ui/accessibility/testing).

## Settings restored and read back

The final readback matches the preserved starting values: app appearance
**light**, system font **1.0**, locked landscape rotation, original Honor TTS
engine/locale/rate/pitch, network settings, media and accessibility speaker
volumes, and disabled accessibility/touch exploration. TalkBack diagnostic
logging returned to its default ERROR level and its speech overlay is off.
The temporary UHID server and UI-tree file are absent. The installed verification
tools remain disabled; the EVO learning records and verified backups remain
available to the user.
