# Pre-fix reproduction evidence

These are failing observations, not acceptance results. The unchanged application
from main was exercised by the new adaptation tests at
[`9c1057b64d9939509b6ab880f5bd7278a56efc83`](https://github.com/k-undurkhaan-2/EVO-in-Android/commit/9c1057b64d9939509b6ab880f5bd7278a56efc83),
in [trusted run 50606744254](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50606744254).
Build, JVM, Lint and both API baseline jobs passed; all six new API 37 adaptation
profiles failed. The runner stopped before annotation adaptation in that revision.

| Observation | Reproduction | Evidence |
| --- | --- | --- |
| The answer field leaves the visible viewport above the keyboard at 200% fonts. | Compact profile, Ferret, first answer, enter text with the docked keyboard. | [Log](compact-large-font.txt), [unaltered screenshot](compact-large-font-hidden-input.png) |
| Shared question jumps land on a long instructions item, with the answer bank below the viewport. | Phone landscape, Whale Culture, jump to any question in the three-choice group. | [Phone log](phone.txt) |
| Focus and the IME are lost when resizing moves the questions subtree between single and dual panes. | Tablet, Ferret, first answer, landscape keyboard entry. | [Tablet log](tablet.txt) |

The [boundary log](boundary.txt) also exposed a test synchronization issue: it
asserted a jump after the database target changed but before animated scrolling
completed. The revised test waits for the jump to be consumed and the resulting
scroll state to save. Its independent-scroll check uses a middle question;
first/last-question reachability is checked separately because an end-of-list
position can legitimately clamp when the viewport grows.

The original failure watcher ran after rotation cleanup, making landscape failure
screenshots unsuitable for visual conclusions. Those original files remain in the
CI artifact. Only the unaffected portrait screenshot is retained here. New failures
are captured before rotation cleanup. Later pass evidence must identify its own
tested source and APK; it does not overwrite these observations.

## Annotation actions in a short landscape window

[Run 50608133472](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50608133472)
at `c54daed2f41efce21c09162a30bb829118e0f017` passed the reading adaptation
journeys but reproduced a hidden annotation Save action in both 360 dp profiles.
Open a native selection note, rotate to landscape, focus the editor and keep the
docked keyboard open. The [log](annotation-compact-large-font.txt) and
[screenshot](annotation-hidden-save.png) capture the 200% case before rotation
cleanup. The subsequent fix puts editor actions in the top toolbar and reduces
title/padding and the minimum input height when vertical space is constrained.

Visual inspection of the same run also found the submission explanation clipped
in landscape at 200% fonts, although its buttons passed visibility assertions.
The [original screenshot](submit-clipped-message.png) preserves that observation.
The explanation now scrolls independently while Confirm and Continue remain
reachable; the adaptation journey scrolls it before collecting the dialog image.

## API 26 question jump while closing the keyboard

[PR run 50622186675](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50622186675)
at `922369304da531e1bf457cdb9439cc53a26ebdaf` reproduced a navigation regression
after entering Ferret Q14, completing/reopening input and jumping to Q26 with the
keyboard shown. The [screenshot](api26-jump-after-ime.png) shows Q26 selected in
navigation while the question list has returned to Q14. The
[saved state](api26-jump-after-ime-state.txt) confirms `currentQuestionId=q13`
(displayed Q26), hidden IME, completed jump and the first answer's scroll position.
The [instrumentation log](api26-jump-after-ime.txt) records the failed target
visibility assertion. Its other reading journey stopped at a separate, premature
touch-mode precondition before the initial library window was ready.

On Android 8 a field can retain/reacquire focus after `clearFocus`. The added
input visibility effect reacted to viewport growth during keyboard dismissal
and competed with explicit question scrolling. The fix limits that effect to
the current question while the IME is shown and no transition is busy; changes
to any of these conditions cancel an obsolete reveal request. The same test
still requires the last question to be displayed and its mark to survive
recreation. A later test refinement enters the visible library search field
through the system touchscreen input path instead of asserting the
instrumentation touch-mode setter's behavior.
