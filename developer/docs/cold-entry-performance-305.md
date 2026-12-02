# PR 305: first-entry responsiveness

Measured on Windows Chromium on 2026-11-30 against `c09bf3f0`, using isolated
profiles, 1,000 synthetic practice records, a 1400×1000 viewport and 4× CPU
throttling. No product features or settings were added.

## What changed

- Navigation and filter selection use the selected button's CSS background.
  Removed both moving indicators, their geometry measurements, observers and
  delayed update calls. A diagnostic trace attributed a 331 ms synchronous
  document layout to the old filter indicator's `offsetWidth` read.
- Statistics cards switch directly between content and settings. Inactive
  faces use `display: none`; removed 3D rotations and duplicate card backdrop
  blur. Hidden trend canvases are not measured or redrawn; closing settings
  redraws the current range after the chart is visible.
- The dashboard's checked practice-summary read also supplies recent insights.
  The existing independent insight API remains available, and ordinary light
  reads keep their previous behavior. Recent detail reads remain bounded; no
  caller-provided snapshot replaces authoritative data, and no new cache is used.
- History updates use the scroller's existing layout pass once. Temporary
  measurement samples have layout containment. Record cards transition only
  colors, borders and shadows, so resizing a virtual grid does not animate its
  coordinates and temporarily overlap mobile rows.

## Recorded results

Three runs per version, with performance runs separated from test execution.
The table gives medians; raw runs are retained in
[cold-entry-performance-305.json](evidence/cold-entry-performance-305.json).

| First entry | Maximum frame gap before → after | Content detected before → after |
| --- | --- | --- |
| Browse | 195 → 210 ms | 718 → 662 ms |
| Practice records | 249 → 195 ms | 937 → 642 ms |
| More | 152 → 170 ms | 60 → 31 ms |
| Settings | 105 → 85 ms | 13 → 11 ms |
| Overview | 102 → 104 ms | 12 → 11 ms |

Practice's maximum gap improved about 22%, and its content was detected about
31% sooner. Across the complete navigation sequence, practice-summary `getAll`
reads fell from 12 to 8, and filter-button geometry reads fell from 81 to zero
in every run. Record counts were preserved and no page errors were reported.

Browse and More maximum gaps did **not** improve in this comparison. More's
content appears earlier, but background data work still produces later gaps.
These results do not establish smooth rendering everywhere. The harness measures
animation callback intervals and first DOM-content detection; it does not claim
to measure the exact time pixels reach the screen.

## Verification and reproduction

The browser navigation harness verifies selection without measured indicators,
rapid-navigation ownership and record-count preservation. The analytics browser
flow covers file, HTTP and HTTPS subpath hosting, selecting statistics, switching
libraries, reloading and mobile layout. Mobile assertions check a single column,
non-overlapping records and the absence of coordinate transitions.

Unit coverage checks that the combined read loads summaries once, bounds detail
reads, preserves history order, resists caller mutation, observes deletion, and
keeps default light reads detail-free. Additional regressions cover one scroller
update and deferred chart work while its content panel is hidden. Desktop and
mobile screenshots were inspected. All 943 JavaScript tests pass, including the
19 PDF launch guard cases. All 18 generated bundles are current. Packaged
navigation with 1,000 records passes full-detail and annotation reads, exports,
filters and bounded history rendering (30 initial nodes, 20 at the bottom),
with no page errors. The keyboard/reduced-motion rendering fixture passes.
Full-reset and suite-practice browser flows also pass. The reading audit passes
239/239 static exercises and 12/12 browser samples. The suite-practice flow
still logs one previously observed `ERR_FILE_NOT_FOUND` resource while its
submission, replay, read-only and record-preservation assertions pass.

Run from the repository root:

```powershell
$env:RECORDS = '1000'
$env:CPU_RATE = '4'
node developer/tests/e2e/navigation_frames.node.js
node developer/tests/e2e/emoji_nav_render.node.js
node developer/tests/e2e/reading_analytics.node.js
```

`SNAPSHOT_ROOT` points the frame harness at a baseline tree containing its
`index.html`, `css/`, `js/bundles/` and generated diagnostics. `TRACE=1` writes
DevTools timeline and CPU-profile artifacts to the ignored reports directory;
traced timings are diagnostic and were excluded from the table above.

The aggregate static suite has three previously documented failure categories:
the folder-sync CSS checklist, folder-sync interaction targets and V2 architecture
references. The architecture findings remain 11 source and 34 test references, with no
bundle or HTML findings. This follow-up does not relax those guards.
