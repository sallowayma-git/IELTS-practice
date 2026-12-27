# Fixed reading practice combinations

P4-01 adds internal **0.3.0-beta.1 (8)**, Room **3**, and backup format **2**.
The user-facing label is “阅读练习组合”. These are practice combinations of the
existing content, with a foreground stopwatch, optional pause, and incomplete
submission. There is no enforced exam deadline or IELTS Band conversion.

| Set | P1: 13 positions | P2: 13 positions | P3: 14 positions |
| --- | --- | --- | --- |
| `practice-set-01` | `p1-high-01` | `p2-high-09` | `p3-high-229` |
| `practice-set-02` | `p1-high-24` | `p2-high-235` | `p3-low-44` |
| `practice-set-03` | `p1-medium-20` | `p2-low-06` | `p3-high-15` |
| `practice-set-04` | `p1-medium-33` | `p2-high-14` | `p3-low-07` |

The reviewed inventory is [sets.json](sets.json). Every passage comes from
`sallowayma-git/IELTS-practice` at
`ca4f15bd497aa5deb17316b5e580ffe456582a87`, path
`assets/resource-pack/reading/payloads/<passage-id>.json`. The inventory pins each
original SHA-256; [coverage.json](coverage.json) independently pins its source
path, hash, question IDs, display positions and semantic mappings. Conversion
requires exactly three ordered passages, positions 1–40 once each, all answers,
explanations and unit scoring weights, and all twelve original assets once.
The single-passage pack is unchanged (SHA-256
`81e9a7c4019225e717285086c5162e2ef51579306414348b8a65846dc99737ef`).
[set-scoring-cases.json](fixtures/set-scoring-cases.json) independently copies
answers from the pinned upstream inputs; JVM tests cover all 160 positions,
blank/wrong/partial answers, reordered shared choices and duplicate selections.

The library defaults to single passages. Set cards show three titles, saved
completion and a start/continue action. Answers, marks, current question, panel
and both scroll positions belong to a passage ID within the set. Global question
navigation also carries the passage ID, so repeated `q1` identifiers cannot
collide. All passages share the same foreground stopwatch and manual pause.

`ReadingSetRepository` owns independent `set_drafts` and `set_attempts` tables.
There is at most one unfinished draft per set; single drafts remain independent.
Each draft freezes the definition and three content snapshots. Submission saves
all answers, immutable per-passage scores and the total in one transaction, then
removes the draft. The draft ID makes submission idempotent. Delayed saves cannot
recreate submitted drafts. Failure retains input and exposes retry. Historical
review uses frozen content and scores, without consulting the current catalog.

History combines single and set summaries by submission time; a set is one
practice record. Type-qualified selection keys avoid collisions with arbitrary
legacy IDs. Mixed deletion is one coordinated transaction and does not delete
drafts or annotations. Annotations use the original passage content version in
both workflows. Restore drains saves and invalidates old sessions and queued
writes through the existing learning-data coordinator.

See [BACKUP_FORMAT.md](BACKUP_FORMAT.md) for six-category export and full-replacement
restore, including old-format warnings and versioned interruption fingerprints.
The emulator gate retains all previous scenarios and adds set UI, state,
transactions and process restart checks on API 26/37, all existing phone/tablet
profiles, both orientations, keyboard, dark theme and 200% fonts.

Dispatch Android with `verify_sets=true` for sixteen original-APK upgrade paths
and six new-format rejection paths. The eighth baseline is the independently
accepted original P3 stable APK: source
`98b4527526d850d61867a22e5509ae286bc94513`, run `51619978853`, artifact
`17781967836`. Historical APKs are downloaded and verified, never rebuilt.
Actual original beta.3/4/5/stable format-1 exports are restored in this candidate;
actual populated format-2 exports are rejected by original beta.4/5/stable without
changing their databases or appearance preferences. Physical acceptance remains
with P4-07. This feature stops at review; merge and independent acceptance are
separate authorized operations.
