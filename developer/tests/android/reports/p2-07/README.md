# P2-07 landscape dual-pane candidate

This candidate fixes the accepted P2-05 beta's single-pane layout on the physical
HONOR ELN-W09 in default-font landscape. Implementation starts from accepted main
`eeda35c0574ee512f41b8cf54359744b708375a2`. The related P2-04 finding remains
historical evidence; its earlier physical checklist allowed single-pane tabs.

The tablet provides about 1143 x 627 dp to the practice window. Subtracting its
211 dp controls before applying the 480 dp window-height breakpoint incorrectly
rejects dual panes. Keyboard-closed layout now uses available window height;
keyboard-open layout retains the existing minimum reading viewport and focused
question behavior. Width remains at least 840 dp, and the controls retain their
40% height cap and independent scrolling.

## Candidate and evidence

- Application change: signed commit `c86982edc308934950739138a6f0574fdabfa82a`.
- Tested tablet configuration: signed commit `5cef9c63056235d3f5816ff949bacac735723acb`.
- Trusted candidate: [Android run 50798240786, attempt 1](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50798240786).
- Review: [PR #28](https://github.com/k-undurkhaan-2/EVO-in-Android/pull/28), linked natively to [P2-07 #26](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/26).
- [Physical regression report](physical/README.md): eight reviewed screenshots,
  exact install/restart data comparisons and verified candidate byte identity.
- [Executed native-size profile summaries](native-size-profiles.json): four
  passing tests at each of 100% and 200% font scale.

The new profiles use 1200 x 2000 pixels at 280 dpi and a Pixel C AVD without a
phone cutout. They assert a landscape width of approximately 1143 dp, a short
available height of 580-660 dp allowing for OS system-bar differences, less than
480 dp remaining after controls, simultaneous side-by-side panes, retained scroll
positions and focused text entry. Actual HONOR geometry is recorded separately.
Existing compact and boundary profiles remain required.

The candidate build job passed conversion for 12 passages / 160 scoring
positions, 53 Python support/content tests, 14 executed JVM tests, lint (zero
errors, nine existing warnings), and both APK assemblies. Project lifecycle
checks passed all 44 tests. The complete workflow requires 90 device executions
and four original-APK upgrade paths before producing `android-beta-kit`;
the run's artifacts retain its final `validation.json` and individual results.
The PR also runs its own checks with ephemeral APK signing.

The first trusted run,
[50796440170](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50796440170),
failed the two new width assertions because the initial Pixel 6 AVD applied a
107-pixel landscape cutout inset. Switching those two profiles to the verified
tablet AVD preserves the strict assertion. The physical APK from that build was
byte-identical to the corrected candidate; the failed run is not counted as a
passing complete matrix.

## Delivery boundary

The versioned roadmap now includes P2-07 and P2-08 as mandatory direct P2 children.
Each depends on accepted P2-05, with no dependency between the siblings. P2-06
depends on P2-05, P2-07 and P2-08 and retains its Release workstream.

History management is recorded independently as [P2-08 #27](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/27).
It remains Backlog pending the deletion/filtering/sorting/archiving scope decision
and selected dispatch. It is not implemented by this candidate.

This report supports candidate review. PR merge needs separate authorization;
after merge, integrated-source checks, original-commit publication and independent
P2-07 acceptance remain required. P2-06 must validate the final combined version
after P2-08 is implemented and accepted. Previous APK evidence cannot replace
checks of changed application bytes.
