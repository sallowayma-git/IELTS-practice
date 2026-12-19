# EVO-in-Android

## Development tracking

The [Unified Development Project](https://github.com/users/k-undurkhaan-2/projects/11)
tracks the complete Android roadmap, phase delivery, milestones and acceptance.
See the [roadmap](developer/project/PROJECT.md) and
[project operations](developer/project/README.md) for kickoff, acceptance and weekly review.
Development branches use `phase<number>/<feature>` and pull-request merges require
separate explicit authorization. Phase 1's accepted preview remains on its development
branch until the P2 integration delivery is accepted.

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
