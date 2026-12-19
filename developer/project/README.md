# Unified project operations

The [public Project](https://github.com/users/k-undurkhaan-2/projects/11) is the development view. [PROJECT.md](PROJECT.md) describes the roadmap and lifecycle; [roadmap.json](roadmap.json) records stable scope and dependency keys. Live dates, ownership, evidence and status belong to GitHub.

## Requirements and commands

Use Python 3.12+ and an authenticated local `gh` with repository issue write and user Project write access. The tool uses argument lists and JSON stdin, never shell interpolation or stored credentials. Read-only audit requires only read access. From the repository root:

```sh
python developer/project/projectctl.py bootstrap
python developer/project/projectctl.py audit
python -m unittest discover -s developer/project -p 'test_*.py' -v
```

`bootstrap` reuses Project 11, issues with stable `<!-- evo-project:KEY -->` markers, phase milestones and native relationships. It fills missing fields without resetting manual status, dates or ownership. It does not start a phase. It refuses ambiguous markers rather than creating duplicates. Existing repository issues and PRs are imported, including those predating automatic collection. Never change a stable key to rename an issue.

P1 and P2 milestones are seeded. P1 records the actual historical branch acceptance; P2 remains Todo, without invented dates. Review the named acceptance report before changing the historical record. The management issue is a cross-phase exception to the product milestone rule.

To prepare a later phase, add reviewed delivery definitions and dependencies to `roadmap.json` and run `bootstrap`. Each task needs a unique key, title, acceptance list and `depends_on` list. This creates planned tasks, not permission to begin implementation.

## Start a phase

After the operator has selected actual dates and an owner:

```sh
python developer/project/projectctl.py start-phase P2 --start YYYY-MM-DD --target YYYY-MM-DD --owner GITHUB_LOGIN
```

Replace the placeholders with the agreed values. The command validates the predecessor, reviewed native child breakdown, Project membership, blocking health and existing bindings before writes. It then creates/reuses the milestone, binds all deliveries, assigns otherwise unassigned work, records dates and reads them back. Only after successful readback does the phase enter Ready. Delivery items remain Todo until dispatched. Existing conflicting schedules/ownership must be reconciled explicitly.

GitHub's UI does not enforce this gate: `audit` detects manual bypasses. A failed API write is not automatically retried. Re-run the same operation after reading its state; successful earlier steps are reused and lifecycle changes happen last.

Accepted predecessors and completed phases are rechecked against their mandatory and additional deliveries, evidence, blockers and open PRs. A manually closed parent and milestone cannot hide unaccepted work.

## Accept delivery and close a phase

Update a delivery's body with its real evidence before closing it as completed and setting its Project status to Done:

```markdown
<!-- evo-acceptance -->
Acceptance evidence:
- https://github.com/OWNER/REPOSITORY/actions/runs/ACTUAL_RUN_ID
- https://github.com/OWNER/REPOSITORY/pull/ACTUAL_PR_NUMBER
```

Evidence must support the acceptance criteria, including post-integration checks when required. The tool validates references and state, not the truth of a linked report. Review remains a human/agent responsibility.

For deferred work, record the approved scope change, update the versioned mandatory task registry, reparent the delivery to its destination phase, change its Phase and milestone (or clear the milestone while that destination is still unstarted). Keep traceable links in both phase bodies. Cancelled required tasks do not satisfy completion.

Once the phase is In Review and every mandatory delivery has completed acceptance:

```sh
python developer/project/projectctl.py close-phase P2 --evidence https://github.com/OWNER/REPOSITORY/blob/COMMIT/PATH_TO_ACCEPTANCE_REPORT
```

The command checks registered and additional phase/milestone work, completed reasons, evidence, health and open PRs. It records phase evidence, closes the parent as completed, sets Done and closes the milestone. Partial closure is detected by audit and can be resumed. It never merges PRs.

## Views and native automation

| View | Layout and filter | Configuration |
| --- | --- | --- |
| Overview | Table; all items | Group by Phase; disable nested hierarchy display so every level remains visible; show Status, Phase, Workstream, Priority, Health, Assignees, Milestone and dates |
| Delivery Board | Board; exclude `kind:roadmap` and `kind:phase` | Group by Status |
| Roadmap | Roadmap; `label:"kind:phase"` | Start date / Target date; retain undated phases in the unscheduled list |
| Review Queue | Table; `status:"In Review"` | Show ownership, milestone, health and linked PRs |
| Risks & Blockers | Table; `health:"At risk",Blocked` | Show phase, status, owner and target date |

Public APIs create layouts and filters. Configure grouping, displayed fields, roadmap dates and built-in workflows through the Project UI when not exposed by the API. Preserve saved human customization on subsequent bootstrap runs.

Enable repository auto-add with `is:issue,pr`, Item added → Todo, Pull request merged → Done, and auto-add sub-issues. Disable Item closed → Done, Auto-close issue, Pull request linked → In Progress, automatic archive and issue-status sync. Do not enable automations that promote unaccepted work.

Also disable **Auto-close issues with merged linked pull requests** under repository Settings → General → Issues. This independent repository setting allows native Development links and the Linked pull requests field without treating a merge as issue acceptance. Link PRs to their delivery issue from the Development sidebar, then accept the issue separately after integration checks. See [GitHub's repository auto-close documentation](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/managing-auto-closing-issues).

## Weekly read-only review

The current Codex task hosts the Friday 18:00 Asia/Shanghai heartbeat. Keep the host online and the app running. The saved prompt identifies this Project, repository, operation branch and management code so it remains usable while the tooling PR is awaiting separately authorized merge.

`audit` emits JSON and returns 0 with no structural errors, 1 with audit errors, or 2 on an API/configuration failure. It makes only read requests and does not write a baseline into the repository. Compare findings and workflow results with the previous task report; ignore timestamps alone and do not repeat unchanged warnings. A stale issue timestamp is a signal to inspect Project activity, not proof that development stopped.

Report meaningful changes, new failures, completion and required decisions in the current task. Never post local environment incidents or unauthorized comments to GitHub. Do not automatically repair state, start a phase, close a milestone, archive the task or merge a PR.
