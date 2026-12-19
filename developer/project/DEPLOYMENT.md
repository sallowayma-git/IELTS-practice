# Initial deployment verification

Verified on 2026-12-19. This is a deployment snapshot; GitHub remains the source of live delivery state.

Terminology note: the initial snapshot below used `Todo` for undispatched work
and `Ready` for prepared work. Current operations use `Backlog` and `Todo`,
respectively, and support individual delivery dispatch with optional phase target
dates. The original results, ownership and date requirements below describe that
historical deployment; they are not current-state assertions. See
[AGENTS.md](../../AGENTS.md) and [project operations](README.md) for the current
rules. Existing option IDs and historical acceptance evidence are preserved.

- [Public Project 11](https://github.com/users/k-undurkhaan-2/projects/11), linked to `k-undurkhaan-2/EVO-in-Android`.
- [Overall roadmap #1](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/1) and [management delivery #2](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/2).
- Seventeen registered issues: one roadmap, one management item, eight phase parents and seven delivery leaves.
- Nineteen native/custom fields and five saved views. Overview groups all levels by Phase; Delivery Board groups by Status; Roadmap uses Start date and Target date.

| Phase | Parent | Initial milestone and state |
| --- | --- | --- |
| P1 — Offline Reading MVP | [#3](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/3) | [Milestone 1](https://github.com/k-undurkhaan-2/EVO-in-Android/milestone/1), closed historical branch acceptance; one accepted delivery |
| P2 — Integrated Reading Beta | [#5](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/5) | [Milestone 2](https://github.com/k-undurkhaan-2/EVO-in-Android/milestone/2), open and unstarted; deliveries #6–#11 remain Todo |
| P3 — Stable Reading Release & Backup | [#12](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/12) | Todo; create milestone at kickoff |
| P4 — Study Tools & Vocabulary | [#13](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/13) | Todo; create milestone at kickoff |
| P5 — Listening Practice | [#14](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/14) | Todo; create milestone at kickoff |
| P6 — Writing & Optional AI | [#15](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/15) | Todo; create milestone at kickoff |
| P7 — Desktop Interoperability & Sync | [#16](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/16) | Todo; create milestone at kickoff |
| P8 — Product Hardening & Ongoing Delivery | [#17](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/17) | Todo; create milestone at kickoff |

No product start or target dates were invented. Native parent/sub-issue links, sequential phase dependencies and the P2 delivery dependency graph were read back successfully.

## Verification evidence

- Repeated `bootstrap` retained all seventeen issue node IDs, both milestone identities, Project field values and existing assignees. It created no duplicate issue or milestone.
- Twenty-one offline unit tests passed, including missing prerequisites, milestone-before-Ready ordering, binding readback failures, partial API failures/retry, acceptance requirements, cancellation, blocking deliveries, open PRs and manual kickoff/closure bypass detection.
- The initial read-only `audit` returned no findings. P1 counted 1/1 accepted delivery and P2 counted 0/6; parents and PRs received no delivery credit.
- The latest recorded [Android run](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50356874513) succeeded on the accepted development source `d823249abd136231cc89224feebe14288b76cb97`.
- The latest recorded [original-commit publishing run](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50340644791) succeeded for main `082501bfead9267b16fd8dcc6376b245c94db062`. The publishing workflow is unchanged by this management deployment.

## Automation configuration

Repository auto-add covers `is:issue,pr`; Item added assigns Todo; merged PRs can become Done; sub-issues are automatically collected. Item closed, Auto-close issue, PR-linked status promotion, issue-status sync and automatic archiving are disabled. The separate repository setting **Auto-close issues with merged linked pull requests** is also disabled so native PR links can coexist with explicit acceptance.

The current Codex task has active heartbeat `evo-in-android-weekly-delivery-review`, every Friday at 18:00 Asia/Shanghai. The host timezone was verified as UTC+08:00. Reviews are read-only, compare prior findings and notify only for meaningful changes, failures, completion or decisions. The host must be online and the app running. They never post GitHub comments or start/close phases.

Management changes use `phase2/unified-project`. Review and separately authorized PR integration remain tracked by #2; this deployment does not dispatch P2 product development.
