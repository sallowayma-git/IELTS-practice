# EVO-in-Android

A native, offline Android reading client for IELTS EVO. Phase 1 provides six curated passages (80 scored question slots), drafts, a foreground-only practice timer, answer review and local history. All reading and question interfaces use Jetpack Compose.

The upstream content and scoring baseline is [IELTS-practice at ca4f15bd497aa5deb17316b5e580ffe456582a87](https://github.com/sallowayma-git/IELTS-practice/tree/ca4f15bd497aa5deb17316b5e580ffe456582a87). The Android application is independently buildable and stores its own versioned Room database.

- [Android build and installation](apps/android/README.md)
- [Content conversion and scoring compatibility](developer/tests/android/COMPATIBILITY.md)
- [Automated acceptance checks](developer/tests/android/README.md)
- [Phase 1 acceptance report and screenshots](developer/tests/android/reports/phase-1/README.md)
- [Later upstream contribution](developer/tests/android/CONTRIBUTING_UPSTREAM.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

Development takes place on `codex/android-phase-1`. A later upstream contribution may target `EVO-in-Andriod`; cross-repository synchronization and merging are outside this phase.
