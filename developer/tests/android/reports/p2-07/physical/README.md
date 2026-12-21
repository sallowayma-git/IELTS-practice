# HONOR ELN-W09 landscape regression

The physical tablet passed the P2-07 layout regression on 2026-12-21, using
Android 13 / API 33 at its native 1200 x 2000 pixels and 280 dpi. Default-font
landscape now shows the passage and questions together. Portrait, software
keyboard transitions and 200% fonts remain usable.

The installed candidate came from the successful build job in
[run 50796440170](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50796440170),
source `c86982edc308934950739138a6f0574fdabfa82a`. That run's complete matrix
failed two emulator width assertions because its phone AVD contributed a cutout
inset; this physical result does not change that failed CI result. The corrected
tablet AVD is verified separately by the candidate report in the parent directory.

The corrected candidate from
[run 50798240786](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50798240786),
source `5cef9c63056235d3f5816ff949bacac735723acb`, was downloaded and verified to
have the same application APK bytes and certificate. `candidate_byte_identity`
records this binding; no redundant installation was needed.

The APK SHA-256 is
`01fbdef8b98ad05172f358d265493eb2d7b078d06c408b75851ae6e2dbeb1abc`.
The authorized preview certificate SHA-256 is
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
The installed APK was read back and checked against both. This is a preserving
replacement of version code 2 (`0.2.0-beta.1`), not a version-number upgrade.
Original distributed APK upgrade coverage is a separate CI result.

## Observed geometry

The keyboard-closed practice window is `[0,42][2000,1140]` pixels, approximately
1143 x 627 dp. Its controls occupy 211 dp, leaving 417 dp for the questions.
The previous layout rejected that remainder against a 480 dp window breakpoint.
The corrected layout uses the available window height while the keyboard is
closed. The existing reading-height guard still applies during text input.

The new screenshot shows independent passage and question regions at
`[0,495][999,1140]` and `[1001,411][2000,1140]` respectively. The passage's
annotation bar accounts for its different top edge.

## Physical checks

| Scenario | Observed result | Screenshot |
| --- | --- | --- |
| Default font, landscape, keyboard closed | Both panes visible | [View](landscape-default-dual-pane.png) |
| Default font, portrait | Passage/questions tabs available | [View](portrait-default-tabs.png) |
| Default font, landscape keyboard | Saved answer focused and visible above IME | [View](landscape-default-keyboard.png) |
| Keyboard dismissed | Both panes restored | [View](landscape-keyboard-dismissed-dual-pane.png) |
| 200% font, landscape | Both panes and practice controls available | [View](landscape-large-font-dual-pane.png) |
| 200% font, landscape keyboard | Focused answer visible above IME | [View](landscape-large-font-keyboard.png) |
| Rotate to portrait at 200% | Current question and saved answer retained; IME closes on this device | [View](portrait-large-font-input.png) |
| Return to landscape at 200% | Both panes restored | [View](landscape-large-font-restored.png) |

ADB interaction used observed UI hierarchy bounds. No answer was edited or
submitted. Screenshots were visually inspected before publication. These checks
reopened existing drafts; emulator tests separately exercise new text entry and
independent passage/question scroll restoration.

## Data preservation

The accepted P2-05 APK hash was verified before installation. Consistent private
snapshots were taken with the application stopped. Pre-install, post-install and
post-restart comparisons retained every business field exactly, including all
4 drafts, 5 attempts, 2 annotations, 1 annotation-version row and display DataStore.
No uninstall, app-data clear, root or instrumentation operation ran on the tablet.

After UI navigation, all history, annotation and annotation-version rows still
matched exactly. Every draft identity, serialized article, saved answer and mark
was preserved. Two visited drafts changed only their normal timer, save revision,
update time and, for one draft, question scroll position. The other drafts stayed
unchanged. System font scale 1.0, rotation 1 and automatic rotation 0 were restored
and read back; native resolution and density were unchanged. The app was stopped
and the tablet returned to its launcher.

[verification.json](verification.json) contains sanitized provenance, checksums,
geometry and results. Raw databases and UI dumps remain in the local ignored
`artifacts/p2-07/physical/` directory. Post-merge integration and independent
P2-07 acceptance remain separate requirements.
