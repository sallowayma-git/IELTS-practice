# EVO-in-Android — Unified Development

[Public Project](https://github.com/users/k-undurkhaan-2/projects/11) · [Repository](https://github.com/k-undurkhaan-2/EVO-in-Android)

Deliver a stable reading product first, then expand the complete Android learning client. Dates are agreed at phase kickoff, not inferred from the roadmap order. The coordinator is @k-undurkhaan-2.

| Phase | Outcome | Predecessor |
| --- | --- | --- |
| P1 — Offline Reading MVP | Historical acceptance of the six-passage, 80-slot offline preview on the development branch. Main integration belongs to P2. | None |
| P2 — Integrated Reading Beta | Main integration, content coverage, native annotations, device improvements and accepted beta. | P1 |
| P3 — Stable Reading Release & Backup | Backup/restore, migration and upgrade evidence, stable reading distribution and recovery guide. | P2 |
| P4 — Study Tools & Vocabulary | Full reading practice, mistake review, vocabulary/lookup, dictation and learning statistics. | P3 |
| P5 — Listening Practice | Offline audio practice, interruption recovery, scoring and history. | P4 |
| P6 — Writing & Optional AI | Offline writing drafts/history and explicitly configured optional AI assessment. | P5 |
| P7 — Desktop Interoperability & Sync | Versioned exchange, stable identities, conflict handling and recovery across platform boundaries. | P6 |
| P8 — Product Hardening & Ongoing Delivery | Complete-product acceptance, release operations and an ongoing maintenance backlog. | P7 |

The versioned roadmap defines scope, dependencies and mandatory delivery keys. GitHub holds live status, assignees, dates, milestones and evidence. Use native parent/sub-issue and blocked-by relationships. Add every parent, delivery and PR to this Project.

## Phase lifecycle

`Todo → Ready → In Progress → In Review → Done`. Use `Cancelled` for work not delivered. Track blocking conditions in `Health` without losing the lifecycle state. Creating an issue or linking a PR does not start a phase.

Before `Ready`, accept the predecessor, review the delivery breakdown, create or reuse the phase milestone, bind every delivery, assign owners, and record start/target dates. Read back those bindings before advancing the phase. P1 is a retrospective acceptance record; P2 has a prepared milestone but has not started. Later milestones are created before their phase starts.

Move work to `In Progress` when implementation starts and `In Review` when it reaches review/acceptance. `Done` requires completed work, required checks, integration where applicable, and acceptance URLs in the issue body after `<!-- evo-acceptance -->`. PR merge alone does not accept its delivery or phase. Close the phase milestone only after mandatory delivery acceptance and resolution of blockers. Explicitly move approved deferred work and record the scope change before closing the former phase.

Count accepted delivery leaves only: parent issues and PRs do not add delivery credit. Cancelled work is not delivered. The native milestone percentage is a navigation aid, not the phase exit decision.

## Follow-up

The Project automatically includes repository issues and PRs. New items default to Todo; merged PRs can become Done. Issue closure, PR linking and issue-status synchronization do not bypass acceptance. Keep auto-close and automatic archive disabled.

A read-only review runs in the current Codex task every Friday at 18:00 Asia/Shanghai. It checks missing associations, kickoff prerequisites, blockers, overdue/stale work, acceptance evidence and Android/original-commit publishing results. It reports meaningful changes or decisions in that task and stays quiet when unchanged. It does not write GitHub comments, start phases or merge PRs.

## Repository workflow

Use `phase<number>/<feature>` branches from the current remote main, signed English conventional commits, English GitHub text and local gh over HTTPS. A PR merge needs separate explicit authorization. Preserve the Source-to-Base original-commit publication flow; application-data synchronization in P7 is a separate capability.

Management tooling is tracked by a cross-phase governance issue and has no product milestone. Product implementation is dispatched separately. Future phases require reviewed task breakdowns before kickoff; their roadmap entries are not implementation dispatches.
