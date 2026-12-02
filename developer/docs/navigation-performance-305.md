# PR 305 responsiveness follow-up

Historical measurements for commit `c09bf3f0`. See the [first-entry follow-up](cold-entry-performance-305.md) for the current simplified controls and newer results.

Verified on Windows with isolated Chromium profiles and synthetic records on
2026-11-29. Baseline: `89eba2f9`. Raw measurements are in
[navigation-performance-305.json](evidence/navigation-performance-305.json).

## Changes

- Index standalone reading submissions by their explicit suite link before
  aggregating statistics. Preserve input order, strict ID matching, provenance
  checks, deduplication, and the original scores.
- Build exam cards after a paint, stopping each slice after approximately 6 ms
  or 20 cards. Pause while Browse or the document is hidden; resume on return.
  Replacing a list cancels its pending callbacks and observers.
- Coalesce segmented-control geometry updates into one animation callback.
  Read geometry before writing styles, skip unchanged writes, and observe
  controls for size changes, including controls added later.
- Remove the navigation indicator's second backdrop blur. Shorten navigation
  and filter movement to 180 ms and stop animating filter indicator width.
  No additional settings or product modes are introduced.
- Align the E2E script snapshot with optional Three.js loading. Supply the
  built-in library provenance in the reading audit's session fixture so timing
  can freeze and submission can finish through the existing safeguards.

## Measurements

Reading aggregation, three runs each; every result was compared in full:

| Synthetic records | Baseline | Optimized |
| --- | --- | --- |
| 2,000 (1,000 suites and linked children) | 249–254 ms | 9–13 ms |
| 8,000 (4,000 suites and linked children) | 4,271–5,713 ms | 51–66 ms |

The navigation harness used 1,000 records, a 1400×1000 viewport, 4× CPU
throttling, and a one-second sampling window per switch. Tests were stopped
before the recorded comparison. Example maximum frame gaps:

| Switch | Baseline | Optimized |
| --- | --- | --- |
| First Browse | 206 ms | 183 ms |
| First Practice | 297 ms | 251 ms |
| First Settings | 173 ms | 120 ms |
| Repeat Browse, first/second sample | 149 / 178 ms | 146 / 153 ms |

These are single-run navigation observations, not a stable performance budget.
Slow frames remain, especially on first Practice and More activation; some
Practice long-task totals also increased. This change does not establish that
all views are smooth. The aggregation benchmark and bounded-work regression
tests provide the stronger evidence for the specific fixes.

## Reproduction and checks

Run from the repository root:

```powershell
node developer/tests/e2e/reading_analytics_performance.node.js
$env:RECORDS = '1000'
$env:CPU_RATE = '4'
node developer/tests/e2e/navigation_frames.node.js
```

The analytics harness accepts `BASE_REF` and defaults to the original PR head.
The frame harness accepts `SNAPSHOT_ROOT` for a baseline runtime snapshot.
Neither harness opens an existing browser profile or uses real learning data.

Targeted regression coverage checks suite-link read counts and ordering,
time-budgeted card construction, hidden-view pause/resume, cancellation and
cleanup, and segmented-control read/write ordering and request coalescing.
All 943 JavaScript tests pass. The full-reset and suite-practice browser flows pass. Reading audit passes
239/239 static exercises and 12/12 browser samples. Bundle freshness passes. The packaged 1,000-record navigation harness also passes, including full-detail reads, annotations, exports, bounded history rendering, and filters.

The aggregate static suite still fails on three pre-existing categories:

- The CSS checklist omits the already shipped `css/folder-sync.css`.
- Settings interaction targets omit the already shipped `folder-sync-entry-btn`.
- The V2 architecture guard reports 11 source and 34 test references. All 22
  implicated files are identical to the original PR head.

These failures were verified against `89eba2f9`; the guard was not relaxed.
The suite browser flow also logs one `ERR_FILE_NOT_FOUND` while completing its
assertions successfully. The packaged navigation harness reports no page errors.
