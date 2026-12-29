# Third-party notices

The Android reading pack and scoring compatibility logic are derived from
[IELTS-practice](https://github.com/sallowayma-git/IELTS-practice), revision
`ca4f15bd497aa5deb17316b5e580ffe456582a87` on the `IELTS-EVO` branch.
The upstream project is distributed under GNU GPL version 3; the full license
is included in `LICENSE` and in the APK assets. Upstream copyright and content
attributions remain with their respective authors.

Original payloads and the reference scorer are preserved under
`developer/tests/android/upstream/`. The generated pack records the original
repository, revision, source path and SHA-256 digest for each passage. The
conversion script preserves the original reading text, questions, answers and
explanations while replacing desktop-specific interaction instructions with
native selection instructions.

The twelve passages are an internal evaluation selection. This project makes no
additional claim to ownership of third-party exam materials or permission for
commercial redistribution beyond the rights granted by their owners.

The Android implementation uses Kotlin, AndroidX, Jetpack Compose, Room and
other dependencies declared in `apps/android/gradle/libs.versions.toml`.
Their respective licenses continue to apply.

## ECDICT offline dictionary

Android vocabulary lookup includes the complete basic ECDICT database at
`39cfb9672c0906b63569e0453c2e6abfb9ab182a` from
https://github.com/skywind3000/ECDICT. Its MIT declaration, copyright notice,
original README and compressed CSV are retained in
`developer/tests/android/upstream/dictionary/`; the full license is also bundled
in the APK as `licenses/ECDICT-MIT.txt`. See the Android vocabulary contract for
source checksums, provenance, coverage and conversion details.
