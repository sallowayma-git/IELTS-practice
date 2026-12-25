# EVO-in-Android

A native, offline Android reading client for IELTS EVO. The curated pack provides twelve passages (160 scored question slots), drafts, a foreground-only practice timer, answer review and local history. All reading and question interfaces use Jetpack Compose. The [approved content coverage](developer/tests/android/COVERAGE.md) retains the original six-passage Phase 1 selection and adds six validated inputs.

The upstream content and scoring baseline is [IELTS-practice at ca4f15bd497aa5deb17316b5e580ffe456582a87](https://github.com/sallowayma-git/IELTS-practice/tree/ca4f15bd497aa5deb17316b5e580ffe456582a87). The Android application is independently buildable and stores its own versioned Room database.

- [Android build and installation](apps/android/README.md)
- [Stable reading backup and recovery guide](apps/android/RECOVERY.md)
- [Content conversion and scoring compatibility](developer/tests/android/COMPATIBILITY.md)
- [Automated acceptance checks](developer/tests/android/README.md)
- [Phase 1 acceptance report and screenshots](developer/tests/android/reports/phase-1/README.md)
- [Later upstream contribution](developer/tests/android/CONTRIBUTING_UPSTREAM.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

The accepted Phase 1 baseline is preserved on `codex/android-phase-1`; main integration is tracked by [P2-01](https://github.com/k-undurkhaan-2/EVO-in-Android/issues/6). The existing publication workflow below forwards original signed commits from this repository's `main` to Base's `EVO-in-Android` branch. A later product contribution to the separately requested `EVO-in-Andriod` target remains follow-up work and requires its own review and merge authorization.

## Development tracking

The [Unified Development Project](https://github.com/users/k-undurkhaan-2/projects/11)
tracks the complete Android roadmap, phase delivery, milestones and acceptance.
See the [roadmap](developer/project/PROJECT.md) and
[project operations](developer/project/README.md) for kickoff, acceptance and weekly review.
Development branches use `phase<number>/<feature>` and pull-request merges require
separate explicit authorization. Phase 1's development-branch acceptance and the P2
main integration delivery are tracked separately.

## Original commit publishing

Signed commits pushed to `main` are automatically published to the
[`EVO-in-Android` branch in Base](https://github.com/sallowayma-git/IELTS-practice/tree/EVO-in-Android)
by [Publish original commits to Base](.github/workflows/publish-original-commit.yml).
Source is `k-undurkhaan-2/EVO-in-Android`.

The workflow transfers the original Git objects over HTTPS using Git and the
GitHub CLI credential helper. The commit SHA, tree, parents, author, committer,
message, timestamps, and signature remain unchanged. It does not create a new
commit or merge pull requests.

Both branches start from the same signed initial commit,
`675edce1612dffdf731265a02d41f6a04bda585e`, independently of Base's other branches.
Keep all changes on Source's `main`; Base's `EVO-in-Android` branch receives
fast-forward updates only.

### Credentials

Configure the Actions secret `BASE_REPO_TOKEN` in **Source** with a credential
that can write to `sallowayma-git/IELTS-practice`. It must allow writing repository
contents and workflow files because the original commit includes this workflow.
A classic personal access token needs `repo` and `workflow` scopes. A token issued
by Base's owner can instead be restricted to the Base repository with **Contents:
Read and write** and **Workflows: Read and write** permissions. GitHub's current
fine-grained token limitations do not support writing as an outside repository
collaborator. The built-in `GITHUB_TOKEN` only verifies signatures in Source and
cannot push to a different repository.

Store the credential only as an encrypted Actions secret. The runner never needs
the commit-signing private key. Sign commits locally using a key GitHub recognizes:

```sh
git add <files>
git commit -S -m "feat: describe the change"
git push origin main
```

### Verification and retries

Every new commit in the complete history being published must have a valid
signature verified by GitHub, including commits introduced through merge parents.
An unsigned or unverified commit stops publishing before Base is updated. The
workflow then pushes the exact Source SHA and checks Base's SHA and signature.

Runs are serialized. Retrying an already published commit is a successful no-op
when Base remains on Source's history. Use **Run workflow** on `main` to retry after
fixing credentials or a transient failure. Concurrent newer pushes include all
intermediate commits, even if GitHub replaces a queued run.

The workflow fails if the histories diverge or the requested commit is no longer
on Source's `main`. It never force-pushes or deletes a branch. Resolve such history
changes explicitly before retrying. The copy of the workflow in Base is inactive
because the publishing job is restricted to Source's repository and `main` branch.
