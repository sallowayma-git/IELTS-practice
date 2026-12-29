# P4-03 offline dictionary and vocabulary contract

The approved candidate is **0.3.0-beta.3 / version code 10**, Room **5**,
backup format **4**. Preserve `org.ielts.evo.android.debug` and the authorized
internal preview certificate. Delivery stops at In Review; merge and independent
integrated acceptance require separate authorization.

## Dictionary inventory and provenance

Use the complete ECDICT basic CSV from
[`skywind3000/ECDICT`](https://github.com/skywind3000/ECDICT/tree/39cfb9672c0906b63569e0453c2e6abfb9ab182a),
commit `39cfb9672c0906b63569e0453c2e6abfb9ab182a`.
The original `ecdict.csv` has **770,611 rows**, **66,009,548 bytes**, and SHA-256
`d1ecbdf9ee2b920afb6f430ca6b6bb9f559588cf0dff86e04bd255f9390843cc`.
All rows have at least one definition: 770,238 have Chinese translations,
160,884 have English definitions and 218,065 have phonetics. This is the basic
CSV inventory, not the separate expanded StarDict distribution.

The pinned repository declares MIT, copyright 2025 Linwei. Retain its complete
license and upstream README with the compressed original source, and include
the license and attribution in the APK. The upstream README describes EDictAZ,
examination vocabulary collections, cdict, community contributions, WordNet and
other source material; preserve that provenance rather than asserting a new
ownership claim over the definitions. The internal distribution boundary stays
unchanged. No audio or other online resource is fetched by the application.

The converter validates the original bytes and produces a compressed, indexed
SQLite dictionary plus an inventory with source and generated checksums. Keep
the original CSV compressed in the repository. The application streams and
verifies a private temporary database before atomic installation, then opens it
read-only. Initialization, missing/corrupt resources and retries are explicit.
The dictionary is independently replaceable; it is not a learning-data table.

Queries normalize Unicode NFC, surrounding whitespace and English case, while
retaining internal apostrophes and hyphens. Exact matches precede explicit
`exchange` candidates; prefix suggestions are capped at 20. Do not infer an
ambiguous stem. Definitions are nonempty original lines, separated by language;
do not split commas or pair Chinese and English lines by position. A user may
edit the final selected definition before saving. Unmatched words can be saved
with a required user-written definition and a custom-origin marker.

## User behavior and identities

The Vocabulary tab provides dictionary search and a saved vocabulary list.
Native passage selection offers lookup in single/set practice, history,
mistakes and archived passage versions. Question/option/explanation selection,
full-article snapshots, pronunciation, dictation and statistics are outside
this delivery. Lookup retains the reading state and its existing clock policy.

Each vocabulary entry has a stable UUID, normalized identity, revision and
creation/update instants. Its duplicate identity is the normalized headword plus
the final definition (NFC and collapsed whitespace, without semantic matching).
Same-word/same-definition collection unions distinct contexts without replacing
existing notes. An identical context is an idempotent no-op. Different meanings
remain separate. Editing into an existing identity reports the existing entry
and retains input; it never silently merges or overwrites it.

Order the list by first collection instant descending, then stable identity.
Support search, details, definition/note editing and explicitly confirmed
single-entry deletion. A custom entry's headword is editable; a dictionary
entry keeps its selected source headword. Reflect committed changes only.
Failed writes and cancellations preserve previous records and permit retry.

Contexts retain the selected quote, full paragraph, title, content-version
identity, block index and UTF-16 offsets. Preserve surrogate boundaries and
validate the quote against the saved paragraph. Their identity is the source
version and selected range; repeated collection from another history record of
the same content/range does not duplicate the context. Original history and
annotation deletion cannot delete these snapshots. Dictionary entry provenance
and definition snapshots remain readable without the current dictionary.

## Persistence and recovery

Room 4-to-5 adds only `vocabulary_entries`. Retain the complete additive
1-to-2-to-3-to-4-to-5 chain and all ten existing tables and raw JSON strings.
There is no destructive fallback or foreign key to original practice/history.
All vocabulary writes use the shared learning-data coordinator, transactions,
revision checks and restore-generation isolation. Rotation retains input;
process restart guarantees committed records, not unsaved editor drafts.

Format 4/database 5 exports eleven categories, adding `vocabulary` to the
previous ten. Persist complete vocabulary rows, frozen sources and contexts;
exclude the packaged dictionary. Read all tables consistently and restore them
in one verified replacement transaction. New journal fingerprints use version
4. Freeze old ten-category serialization for version 3, and preserve versions
1/2 and their existing eligibility rules. All old journal comparisons additionally
require empty vocabulary.

Import formats 1/2/3/4 with their exact database versions 2/3/4/5. Legacy imports
retain their existing normalization and supply empty vocabulary. Preview and
confirmation must explain removal of current vocabulary. Format 4 restores
exact snapshots without consulting the dictionary. Preserve existing limits,
failure rollback, stale-preview confirmation, mutual exclusion and old-session
invalidation. Empty backups clear every learning category, retaining appearance.

## Candidate evidence

Retain content, Python, project lifecycle, JVM, Lint, both APKs and all existing
309 instrumentation executions over 13 emulator configurations. Add dictionary,
vocabulary, migration, backup, UI and true process-restart coverage on API 26/37,
including tablets, rotation, keyboard, dark appearance and 200% fonts. Preserve
the six observed restore interruptions with independently checked restarts.

Add the accepted original P4-02 baseline: source
`0d3005d7c420fcef6b449d7cfc99c4ba7eda607f`, run `52288940362`, artifact
`18048161462`; application SHA-256
`efe5a4e08827ca0be373d5780543690b4a87a18dd568691f65b88a953076d747`,
instrumentation SHA-256
`e6b3ed5d0913378e44416a9c594c93f0bb35f609b530c888deb0dcc42b87e1c3`.
Verify 20 original-APK upgrades, 12 actual legacy exports/imports and 10 legacy
receiver rejections. Never rebuild original APKs. Bind raw logs, screenshots,
all-column snapshots and archives to exact source/APKs/signatures and retain
evidence for at least 90 days. Physical integrated acceptance remains P4-07.
