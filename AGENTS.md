# EVO-in-Android project operations

These repository-specific instructions supplement inherited instructions. Read
[project operations](developer/project/README.md), the
[lifecycle](developer/project/PROJECT.md), and the applicable definitions in
[roadmap.json](developer/project/roadmap.json) before changing delivery tracking.

## Project identity and sources of truth

- Repository: `k-undurkhaan-2/EVO-in-Android`.
- Project: [EVO-in-Android — Unified Development](https://github.com/users/k-undurkhaan-2/projects/11),
  owned by `k-undurkhaan-2`, number `11`.
- The versioned roadmap owns stable task keys, scope, acceptance criteria and
  dependencies. GitHub owns current status, assignees, dates, milestones and
  acceptance evidence. Historical deployment reports are snapshots.
- Before an operation, read the affected issue, phase parent, native dependencies,
  related PRs and Project items. Find an existing issue by its stable
  `<!-- evo-project:KEY -->` marker and scope before creating another. Preserve
  stable keys when renaming work.
- Resolve Project, item, field and single-select option IDs from current API
  responses. Use the exact field and option names below; do not invent IDs or
  silently rename a field to satisfy a command. Resolve ambiguous mappings first.

## Lifecycle updates

| Status | Issues and phases | Pull requests |
| --- | --- | --- |
| `Backlog` | Collected but not dispatched; assignee and dates may be unset. | Tracked but not yet dispatched. |
| `Todo` | Scope, acceptance, owner and required associations are ready; implementation has not begun. | Ready to start, with an owner and related work identified. |
| `In Progress` | Implementation has actually started; a phase may have only some deliveries underway. | Implementation or revisions are underway, including working drafts. |
| `In Review` | Submitted for review or acceptance with appropriate evidence. | Ready for review with the relevant validation results. |
| `Done` | Accepted, with evidence in the body, and closed as `completed`. | Confirmed merged. |
| `Cancelled` | Explicitly cancelled and closed as `not_planned`; earns no delivery credit. | Closed without merging. |

Creating an issue, adding it to the Project, linking a PR or merging one PR does
not dispatch or accept its issue or phase. After a PR merges, accept the delivery
separately, including integration checks where required. Judge an issue with
multiple PRs against its complete acceptance criteria. Return work to
`In Progress` when implementation resumes after review; derive reopened work's
status from its actual progress.

Use `Health` (`On track`, `At risk`, `Blocked`) for risks and impediments while
retaining the lifecycle state. Use native blocked-by relationships for concrete
dependencies. Do not dispatch a delivery until its required dependencies are
accepted and its owner, Project membership, Phase and milestone are verified.

Prepare a phase with `projectctl.py start-phase`: verify the predecessor's
acceptance, reviewed breakdown, native relationships, phase owner, actual start
date and milestone bindings before setting the phase to `Todo`. A target date is
optional until agreed. If present, the Project target date and milestone due
date must match; both absent is valid, but a one-sided or conflicting date is not.
Keep existing schedules unless their change is part of the task.

Dispatch only the selected deliveries. Keep other deliveries in `Backlog` and
preserve their existing metadata; do not assign every delivery at phase kickoff.
Move the phase to `In Progress` when implementation begins. For a phase already
underway, dispatch subsequent deliveries individually without rerunning kickoff
or resetting the phase. Enter phase review when its required scope is ready for
final acceptance, rather than when any one PR becomes reviewable.

Before marking an issue `Done`, record real acceptance URLs after
`<!-- evo-acceptance -->` in its body, verify the criteria and required checks,
then close it as completed and update its Project status. Use `close-phase` for
phase acceptance. Partial startup does not reduce the mandatory or additional
delivery scope: all required work must be accepted, blockers resolved and phase
PRs closed before the milestone closes. Record an approved scope transfer in the
roadmap, native hierarchy, Phase and milestone before deferring mandatory work.
Count accepted delivery leaves only, not parents or PRs.

## Assignees, labels and fields

- Preserve existing assignees. At dispatch, use the explicitly selected owner;
  an unassigned delivery may inherit its clearly identified phase owner, and an
  unassigned PR may inherit its primary issue's assignees. Resolve missing or
  conflicting ownership before dispatch. Never infer ownership from the current
  authenticated account. `bootstrap` does not assign planned work.
- Give each managed issue one role label: `kind:roadmap` for the overall roadmap,
  `kind:phase` for a phase parent, `kind:delivery` for product delivery work, or
  `kind:governance` for cross-phase project operations.
- Add applicable existing content labels such as `bug`, `enhancement`,
  `documentation` or `accessibility` based on the actual work. Preserve unrelated
  manual labels and add only the missing labels; do not replace the entire set.
  Resolve conflicting role labels instead of accumulating them. A new label
  taxonomy requires an explicit decision.
- Label PRs for their own changes and delivery/governance role. Do not copy
  `kind:roadmap` or `kind:phase` from a parent. Labels that indicate cancellation,
  duplication or community participation require that disposition to be known.
- Add every managed issue and PR to Project 11. Product work belongs to its
  reviewed Phase, Workstream and phase milestone; create/reuse the milestone
  before dispatch. Later unstarted phases may await milestone creation at kickoff.
  Align a PR's Phase, Workstream and milestone with its primary delivery issue.
  Resolve cross-phase ambiguity before assigning those fields.
- Cross-phase governance uses Phase `Unscheduled`, Workstream `Governance`, and
  no product milestone. Maintain `Priority` (`P0`, `P1`, `P2`) in the Project;
  preserve the chosen priority or inherit the applicable roadmap/primary issue
  value. Do not add labels that duplicate Status, Phase or Priority.

## Development and native relationships

Link a product PR to the delivery issues it actually implements; link a governance
PR to its governance issue. Native parent/sub-issue relationships, blocked-by
dependencies and Development links serve different purposes and must be maintained
independently.

After establishing a Development link, read back the PR's linked issues and
confirm the issue's Development/Linked pull requests relationship. A body reference
such as `Refs #6` does not prove that a native link exists. When the public API or
CLI cannot create a manual PR link, use GitHub's Development sidebar and verify the
result afterward. Follow [GitHub's linking instructions](https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/linking-a-pull-request-to-an-issue).

For new task branches, follow `phase<number>/<feature>` from the current remote
`main` and establish the native issue branch association, for example with
`gh issue develop`. Inspect and reuse existing branches and links; do not create
a replacement branch just to establish an association.

Keep repository linked-PR auto-closing disabled and maintain the Project workflows
documented in project operations. Native links must coexist with independent
issue acceptance; do not use closing keywords as a shortcut for verifying links.

## Operation checkpoints

1. Read the current scope, state, metadata and relationships. For read-only audits,
   report findings without repairing them.
2. Compute the smallest changes needed for the current task. Preserve unrelated
   labels, assignments, dates, evidence, Project customization and other work.
3. Create/reuse the required issue, Project item, native relationships and milestone;
   update assignees, labels and fields before advancing lifecycle state.
4. Read back the prerequisite bindings. Record acceptance evidence before closing
   accepted work. Advance only the affected items to the justified status.
5. Read back the final state and associations. On partial failure, inspect the
   successful writes before retrying; reuse them without duplicate items, links or
   repeated evidence blocks. Report any unresolved mismatch accurately.

Use the existing `bootstrap`, `start-phase`, `close-phase` and read-only `audit`
commands for their documented purposes. Routine task maintenance is not a reason
to rerun bootstrap, reset the board or dispatch unrelated work. Treat a mismatch
between live settings and these rules as a finding to resolve, not permission to
silently rewrite remote configuration.
