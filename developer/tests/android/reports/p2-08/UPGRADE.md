# Updating to internal beta.2

Save current answers and note edits before stopping the application. Install the
trusted `IELTS-EVO-0.2.0-beta.2.apk` with `adb -s DEVICE install -r APK`.
Do not uninstall, clear application data, downgrade or substitute an ephemeral
PR build. Installation failure does not authorize any of those actions.

The package remains `org.ielts.evo.android.debug`; version code increases to 3.
The authorized certificate SHA-256 is
`6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f`.
Verify the APK against `build-info.json` and SHA256SUMS before installation.

## Emulator evidence

Manual Android CI with `verify_beta=true` uses disposable emulators for API 26/37
and each pinned original P1, P2-04 and P2-05 application/test APK pair. Historical
applications seed their own data. The new application must preserve all business
rows across update and restart, then reopen the draft, history and annotations.
The accepted P2-05 baseline is run 50784896286, artifact 17430703530, source
`eeda35c0574ee512f41b8cf54359744b708375a2`. Do not rebuild historical baselines.

## Preserving physical verification

Use Python 3.12+, JDK 17, platform-tools and Build Tools 37.0.0. Set ANDROID_HOME
and JAVA_HOME. Keep the APK, metadata and bundled Python helpers together.

The physical collector accepts `prepare`, `install` and `verify`. Supply `--serial`,
`--apk`, `--build-info` and an ignored private `--output` directory at every stage.
For a tablet currently running P2-07 or another trusted integrated build, also
supply **both** `--baseline-apk` and `--baseline-build-info`, downloaded from that
build's trusted CI. The collector verifies the actual installed APK, certificate,
manifest version and baseline identity; it does not call that build P2-04 or P2-05.
Omitting both baseline arguments retains the historical P2-04-only workflow.

Run `prepare` after confirming input is saved, adding `--saved-input-confirmed`.
Repeat the same arguments for `install`, again with `--saved-input-confirmed`.
Run `verify` to compare stopped-app database snapshots before, after installation
and after restart. All baseline arguments must remain the same throughout.
Then run the separate `verify_physical_upgrade_ui.py` against that session to
reopen preserved data. No instrumentation or database clearing runs on real devices.

For history management, create dedicated samples through the application UI;
identify their IDs against private before/after snapshots. Check single and batch
deletion, cancel, all-selection followed by cancel, recreation/restart, portrait,
landscape and enlarged text. Delete only those dedicated samples. Compare every
pre-existing attempt, draft answer/content snapshot and versioned annotation.
Restore original display settings. Raw databases and UI dumps remain local; publish
only inspected screenshots, aggregate comparisons and artifact provenance.

Physical deletion evidence must come from this changed APK. Historical screenshots
are not a substitute. Candidate evidence supports review; integration and delivery
acceptance follow a separately authorized merge.
