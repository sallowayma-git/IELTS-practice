# Listening history replay

PR #316 adds a split view for listening results and opens saved attempts from
history rows, the replay button, or the record detail modal. Transcript text is
optional; imported scan images remain the fallback. No listening source material
is included in this change.

## Data boundary

- The existing host replay entry remains the input: `answers`,
  `answerComparison`, `correctAnswerMap`, `scoreInfo`, `noteText` and metadata.
  There is no database/schema migration, bulk rewrite or new persistent key.
- The bridge restores the form once and derives a transient result-row view.
  Review Studio renders that view. Historical replay never invokes the source
  page's native grading/submission function or uses its current answer key to
  recalculate saved verdicts. Missing verdicts stay unknown.
- Explicit saved blanks are authoritative. A saved multiple-choice group takes
  precedence over individual aliases and comparison fallbacks; those sources
  are not unioned. Group selections do not add an extra scored question when
  separate saved question rows exist.
- Answers and notes are read-only in history. The bridge blocks completion and
  reset, and the host independently blocks both review-mode and read-only
  completion messages. A replay receipt is emitted only after application
  succeeds; exceptions and false returns remain retryable.
- One bridge replay signature owns idempotency. Studio has no second signature,
  pending replay payload or replay event channel. Split width and font size are
  page-local presentation state, not localStorage settings.

## Retakes

Native reset methods and supported reset buttons wait for any queued completion
capture, the durable save acknowledgement and the next authenticated host
session. Rapid reset clicks share the operation. The original pending payload
and note snapshot remain unchanged while saving.

A new session alone does not authorize recapturing the old result DOM: a reset
fence remains until native reset actually leaves review mode. Cancellation,
failure or a late INIT after timeout cannot create a second record from the old
answers. Legacy pages without `App.state` must remove their review artifacts to
confirm reset. Unsupported custom reset controls are outside this adapter.

Host in-flight submission coalescing and session-specific metadata cleanup stay
in place. Existing canonical persistence, commit receipts, import/export and
backup representations remain unchanged.

## Verification

`developer/tests/js/listeningRecordBridgeProtocol.test.js` covers retry identity,
authenticated replay, failed render receipts, immediate reset after Finish,
cancelled reset, late INIT and independent subsequent attempts.

`python developer/tests/e2e/listening_history_replay.py` uses synthetic content,
the shipped bundles, real app windows and IndexedDB under HTTP and `file://`.
It verifies two saved attempts, unchanged original records, saved notes,
read-only controls, automatic styles, historical grading after answer-key
changes, blank/group precedence, and single replay launches from double-clicks.
It does not certify every third-party listening page or audio playback adapter.

Integration was compared with target `6caf06ebf97841bc83159da72eec228bd2c35557`.
The full JS suite passes 980 tests. The static aggregate has four existing
target failures: folder-sync CSS allowlist, settings-button coverage, existing
v2 architecture guard entries, and 12 reading UI audit timeouts. The target and
candidate both pass the 239-file reading data integrity audit. These baseline
failures are recorded separately from the listening regression checks.
