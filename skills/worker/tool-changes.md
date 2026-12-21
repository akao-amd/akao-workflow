# Worker tool changes and fork pushes

Read this before changing akao-workflow or committing/pushing a fork branch.
The [worker skill](SKILL.md) and [shared rules](../../CLAUDE.md#fixing-the-tools)
define your role and grants. A push still requires the user’s request.

## Fixing the tools — your clone of the repo

[Fixing the tools](../../CLAUDE.md#fixing-the-tools) defines when to fix the repo.
Your private clone is `$AKAO_REPO_ROOT` (default `/root/akao-workflow`), with GitHub
origin akao-amd/akao-workflow. Init fetches the console's committed branches as
`console/*` and fast-forwards only a clean, behind `main` already on `main`; it does not
ship uncommitted edits or move your work. Do not refresh a worker while it measures.

Follow an explicit branch/PR request; otherwise commit on `main`. Use
`Alan Kao <akao@amd.com>` and the repo's development/test instructions.
Hand over the change by one of the following routes, naming commits or patches in
the report. Small unrelated issues belong in the report, not a detour from the task.

**Push only when the user asks.** GitHub access requires `GH_TOKEN` in the environment
and `gh` as Git's credential helper. Never put the token on a command line.
For the default `main` workflow:

```bash
cd "$AKAO_REPO_ROOT"
gh auth setup-git                      # once per container: git asks gh, gh reads GH_TOKEN
git fetch origin
git rebase origin/main                 # others push too; your commits go on top
git log --oneline origin/main..main    # exactly your commits, nothing else
git push origin main                   # fast-forward only: never --force on main
```

- On conflicts, preserve others' wording and reapply your change. Stop and ask only
  when the conflicting meaning is unclear.
- If another push races yours, fetch, rebase and retry.
- The controller must pull `origin/main` on the console to receive your push. Report
  that the change is on GitHub and give commit IDs.
Validation requirements remain in the [worker skill](SKILL.md#fixing-the-tools--your-clone-of-the-repo).

**Otherwise send a patch:** when no push was requested or GitHub is unreachable,
write it into the task dir for controller application on the console:

```bash
git -C "$AKAO_REPO_ROOT" format-patch -o "$PWD" console/main..main   # into the task dir
```

Building/testing requires Rust (`cargo`); report its absence. After the controller
applies the patch and init updates `console/main`, `git rebase console/main` drops
the applied commits from your local work.

## Commit + push safely — `scripts/commit_safely.sh`, `scripts/safe_push.sh`

Use these scripts for commits on a fork/PR branch. SGLang runs the same pre-commit
hooks in CI.

- **Commit as `Alan Kao <akao@amd.com>`.** Fresh container homes lack Git identity and
  can otherwise produce `root` commits on the fork and PR.
- **pre-commit is mandatory** before anything leaves the box.

**`WT=<repo> bash scripts/commit_safely.sh`** installs commit and pre-push hooks.
It checks the branch's changed files with `--files`, never `--all-files`, and retries
up to four passes, folding rewrites into the commit with `--amend --no-edit`.
A valid pass exits 0 **and** changes nothing. The script refuses unset/root email
identity. A nonzero exit without file changes is a lint failure, not a rewrite.
Exhausting four passes can still return 0; that exit code alone is not a clean-pass
verdict.

> isort sorts digit runs numerically: `is_gfx95_supported` precedes
> `is_gfx1250_supported` (95 < 1250). Let the hook sort imports.

**`WT=<repo> BRANCH=<b> FORK=<owner/repo> MODE=new|amend [LEASE=<sha>] bash scripts/safe_push.sh`**
— run in the worker with GH_TOKEN in its environment and gh's credential helper.
The helper must use token-free remotes and mask its own retained output; no external
sed filter or token-bearing command line. It fetches fork refs before pushing,
rejects a root-commit hook range, and pins amendment `--force-with-lease` to LEASE.
Record the local/remote SHA and the reported result. It cleans temporary remote state
on failure as well as success; worktrees share config through `--git-common-dir`.

Install Rust before pushing a **new** branch, even for Python-only changes: the
pre-push commit range can include others' `.rs` changes and trigger clippy/rustfmt.
