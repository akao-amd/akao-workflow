---
name: worker
description: Runs worker-container development and benchmarks with oaka, including SGLang/AITER/Triton revision changes, A-B-A comparisons, regression bisects, GPU traces, and InferenceX mirrors using SGLang, vllm or ATOM. Defines artifact, reporting, commit, and fork-push workflows. Use when assigned the worker or mirror-worker role, or asked to benchmark a server, try another revision, bisect a regression, capture GPU traces, or commit/push a change. Replaces sglang-dev. An explicit role assignment takes precedence over task triggers.
license: "Copyright © Advanced Micro Devices, Inc., or its affiliates. All rights reserved."
metadata:
  author: akao
  version: "2.12.0"
  category: development
  tags: ["worker", "sglang", "oaka", "bisect", "benchmark", "profiling", "git"]
compatibility:
  universal: true
---

# worker

The worker runs in an `akao_<name>` container created by `akao init`. Read
[CLAUDE.md](../../CLAUDE.md) first; its role-selection rules take precedence, and an
explicit role assignment wins.

Start extra shells non-login (`bash`, `bash -c`), never `bash -l` or `su -`: your
`~/.bash_profile` clears `~/.aiter ~/.cache ~/.triton ~/.flydsl` at login, under any
running server or build ([Shells](../../CLAUDE.md#shells-non-login-unless-a-login-is-needed)).
A controller's `akao open` or resume uses a login shell, so expect cold caches after one.

Work in the controller's numbered task directory, **not** the artifact root above it.
`$AKAO_ARTIFACT_ROOT` pins the root even when the week changes. In older containers
without it, use the container's initial working directory as the root. `oaka check`
warns when a plan is outside a numbered task dir.

A headless request from the user's laptop (personal Windows Cursor) still assigns a
controller/worker role; the laptop agent that services callbacks is a helper
([The roles](../../CLAUDE.md#the-roles)), not your controller. Preserve the request's
exact host/container/cwd, artifact root, result path and scoped grants. Another target
on the same host is not a substitute. Transport changes neither authorization nor
interactive tmux ownership; never run simultaneous writers on one conversation. Resume a known conversation with
`--resume <exact-id>`, not by naming its ID in prose or using `--continue`.

Unless the request overrides them, source defaults are SGLang `/sgl-workspace/sglang`,
AITER `/sgl-workspace/aiter`, and Triton `/sgl-workspace/triton-custom` (gfx1250 images
only). Keep everything you produce under the artifact root, sorted below. Read the
specialized references when needed:
- [GPU trace capture](profiling.md): measured-burst timing, profiler rules, verification.
- [Mirror workers](mirror-workers.md): translate and reproduce an InferenceX config.

## Artifact root layout — what goes where

The user's journal (akao-amd/script-journal) keeps task dirs under your artifact root
(for example `/2026/ww44/<name>`), but excludes `repos/`, `bin/` and `misc/`.

| What | Where |
|---|---|
| Readable files: `.md` `.html` `.sh` `.py` `.patch` `.toml` `.log` `.err` `.txt`; oaka `.csv`/`.json` results and `.trace.json.gz` GPU traces | Task dir `<NNNN>_<desc>/` |
| Checkouts: clones, `git worktree`, unpacked source tarballs | `<root>/repos/<repo>/<purpose>` |
| Binaries: kernels (`.hsaco`, `.co`, `.cubin`), compiled tools/tests, `.so`, `.o`, wheels | `<root>/bin/<name>/<task>/...`; `<name>` is the container name, with descriptive subdirectories |
| Other data: archives, core/memory dumps, images, compile caches, other binary data | `<root>/misc/<task>/...`; oaka places server compile caches there |

- **Every new checkout belongs in `repos/<repo>/<purpose>`**, never a task dir, `misc/`
  or `/sgl-workspace`. Use the repository's name (`sglang`, `aiter`, `triton` for the
  image's `triton-custom`) and a short purpose (`base1028`, `pristine`, `bisect`).
  Append a serial number when taken (`debug1`, `debug2`). For an image-tree worktree:
  `git -C /sgl-workspace/sglang worktree add <root>/repos/sglang/<purpose> <commit>`.
  To inspect another revision while one tree serves, create a sibling purpose dir.
  Checking patch applicability alone needs no checkout; use a temporary index
  (`GIT_INDEX_FILE=/tmp/i git read-tree <base>`, `git apply --cached` each patch,
  `git write-tree`, compare with the branch's `^{tree}`).
- **Stack trees follow this layout.** `oaka draft --stack` uses
  `<root>/repos/<pkg>/<task>`, where `<task>` omits the task number. All plans for the
  task share that tree. `stack.sh` reuses it and refuses to check out over modified
  tracked files; commit them on your branch first.
- **Preserve worktree history before retirement.** It lives in the image's checkout,
  inside the container; retirement leaves the worktree directory without its repo.
  Hand over patches or a bundle, name them in the report, and `git worktree remove`
  finished checkouts. Legacy flat `repos/<repo>` checkouts from before 10-31 stay put.
- **Build inside the checkout.** Keep `build/`, `target/` and build caches in `repos/`;
  copy only retained or delivered binaries into `bin/`.
- **Record provenance in the task dir**: repo, branch, base commit, build command/log,
  `patches/`, `patch_revision.md`, and all task-created paths in `repos/`, `bin/`, `misc/`.
  Link to those paths in the report; do not copy their contents back.
- **Keep init's exceptions in place**: `/root/akao-workflow` and
  `/<year>/nocopy/InferenceX`.
- If a brief puts a checkout or binary in the task dir, follow this layout and report
  the correction.
- Sibling containers' directories are readable but never writable by you. Hand off a
  report path through the controller. Cross-host copies preserve source paths and
  merge; they never delete or place one worker's files inside another worker's root.

## Servers, benchmarks, other revisions, A-B-A, bisect → `oaka`

`oaka` is on PATH. Read [its reference](../../oaka/README.md) for plan fields, stack
recipes, A-B-A interpretation and bisect steps. Worker rules:

- **Do not hand-write launch/benchmark scripts or edit generated `scripts/`.** Change
  `plan.toml` and recompile. Generated scripts must remain rerunnable without oaka.
- **The InferenceX client policy is fixed.** Anything beyond ISL/OSL, concurrency, range
  ratio and repeats goes through `off_spec` (results marked `OFFSPEC`); never call
  `bench_serving` yourself.
- **Report a fixed-seq point's first run** (`summary.csv`; norm since 10-23).
  Keep default `repeats = 1` unless the brief asks for more. Later runs are raw data,
  never the reported number, average or median: prefix caching can skip run 2's prefill.
  Verify that run 1 also avoided cached prefill (`#cached-token` in the server log).
  For lockstep (TP1x2), report the slowest server's run 1:
  `results/lockstep_<name>/summary.csv`.
- **Read structured checks**: `oaka check --json` and `oaka doctor --json`, not message
  wording. Doctor identifies missing environmental prerequisites and fixes.
- **Match the engine** (`engine`: SGLang, vllm, ATOM). Use a profile for an engine
  actually installed in the image; `oaka doctor` lists them.
- **Match GPU architecture and ROCm** (`arch`). If `oaka check` rejects a profile, find
  one that fits (`oaka profile ls`); never widen `arch` just to pass. Save useful
  recipe changes with `oaka profile save`.
- **Use suites for named sweeps** (`oaka suite ls`). A recipe's "MI45x DPX standard
  (full sweep)" or "extra" uses
  `oaka draft --suite mi45x-dpx-standard --profile <recipe> --gpus 2k,2k+1`.
  Run one plan per layout sequentially; do not retype suite points into another plan.
  Add missing layout/shape variants (TP2, PD) as `[variant.<v>]` in the recipe file,
  not separate files. For example, `gpt-oss-120b/best_known_1026` contains `tp2` and
  `pd1p1d`. The top level is the default; variants are served as `<recipe>:<v>`.
  Compose with `from = ["tp2", "32k"]`; inspect with `oaka profile show <recipe>:<v>`.
- **Gates exit 3.** A gsm8k score below `min_score` fails correctness; do not report
  throughput. Fixed-seq `min_output_tok_s` is a chosen speed threshold for a bisect.
- **Use `[stack]` for SGLang/AITER/Triton revisions.** Recipes live in
  `$AKAO_REPO_ROOT/oaka/stacks.toml`. If none fits, stop, ask the user, and add their
  recipe; do not invent one. A swap changes Python for every process in the container.
  State that in the report.
- **Check Rust before stack setup.** SGLang builds Rust extensions with `cargo`.
  Init attempts to install it, and `oaka doctor` warns if neither PATH nor
  `~/.cargo/bin` provides it. If missing, follow the recipe before the first
  `stack.sh` (`curl --proto '=https'
  --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`), and name its version in your report.
  If a permission check refuses the pipe into `sh`: download
  `https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init` (and its
  `.sha256`; `aarch64-unknown-linux-gnu` on the GB300 trays) into `<root>/misc/<task>/rustup/`,
  check it with `sha256sum -c`, and run it with `-y` (0002 on d21-02, 11-26).
- **Choose free GPUs** (`amd-smi metric --usage`). Plans use HIP numbering; amd-smi
  can differ (n10-17, m15-21: plan GPU 7 = amd-smi GPU 5). Use the `gpu index` map
  from `oaka doctor` to check the corresponding amd-smi number.

## Profiling — capturing GPU traces of a point

For requested Chrome/Perfetto traces, read [profiling.md](profiling.md) before capture.
Use oaka's `trace` client in a separate plan after the throughput sweep; capture the
measured burst, not warm-up. The reference preserves the agreed timing, V2 rules,
retries, exceptions and span checks. Profiled-pass throughput/TTFT is not performance
evidence; use the warm run's tok/s.

## Mirror workers — reproduce an InferenceX config

When assigned a mirror task, read [mirror-workers.md](mirror-workers.md) and
`<root>/mirror/<entry>@<sha>/MIRROR.md` first. The reference covers recipe translation,
per-point variants, small-point validation, dashboard comparability and profile handoff.
Do not assume the image uses SGLang.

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
- Never push Rust you could not build and test
  ([Build & test](../../CLAUDE.md#build--test): `cargo`, `clippy`, `cargo test`).
  Send a patch for controller testing instead. Docs/skills need no build. Validate
  profiles with `oaka profile show <model>/<recipe>` and `oaka check` on a plan using
  them. List tests not run.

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
— run from the controller, which holds `GH_TOKEN`. Pipe output through
`sed "s|$GH_TOKEN|<token>|g"`. The script:
- Fetches fork refs **before** pushing, so a new remote's missing tracking refs do not
  make the pre-push hook fall back to `--all-files`.
- Refuses a hook range starting at a root commit.
- For `MODE=amend`, pins `--force-with-lease` to `LEASE` and refuses if the branch moved.
- Removes the token remote on EXIT. It resolves `--git-common-dir` because worktrees
  share config; their local `.git` is only a pointer file.

Install Rust before pushing a **new** branch, even for Python-only changes: the
pre-push commit range can include others' `.rs` changes and trigger clippy/rustfmt.

## Usability, then correctness, then performance

Judge every result and report in this order (user, 12-01):

- **Usability**: every server, test and run starts, serves and ends as designed.
  Hangs, crashes, watchdog kills, GPU faults, OOMs, unfinished clients and manually
  killed runs are **stability events**. Put `STABILITY:` in the **first line** of the
  message and RESULT/REPORT, with server trees/SHAs, mode (graph/eager, mixed chunk
  on/off), shape, time and last log line. State whether the **production configuration**
  (filed profile, graph mode) was involved and what run would implicate or clear it.
  Do not bury the event below results or dismiss it as diagnostic-only: three eager
  hangs on d21-03 reached the user only after they asked (ww49 12-01).
- **Correctness**: pass the requested gates (GSM8K, exactness, trace/dispatch checks)
  and supply controls. A claim that B differs from A needs an A/A repeat to establish
  noise; disclose its absence in the verdict. Gates, pins, fixtures and claim labels
  follow the controller skill's [Experiments](../controller/SKILL.md#experiments) rules:
  a gate changed after the results is a disclosed amendment, never a silent fix.
- **Performance**: report only after both pass, and only as far as the controls support.

## Never wait blind

Long jobs—server startup, benchmarks, sweeps, test suites—need liveness checks, not just
completion checks. A background waiter missed a hang for 53 minutes and delayed a
finished result by 30 minutes (ww49 12-01).

- Wait within your turn using a bounded loop that exits on success, failure **or
  stall**: no server-log/output growth for 10 minutes, a vanished process, or idle
  GPUs. Even 1M prefill logs every few seconds. Alternatively, background the job
  with a completion wake-up that re-invokes you. Never end a turn with running work
  and no wake-up.
- At **every check**, map each live server's PID/port to its current log
  (`/proc/<pid>/fd/1,2` or its job log). Watching a previous job's finished log once
  killed the next job's healthy server and invalidated the run (ww49 12-01 10:42).
  Test new watchers against a finished-job-then-next-job sequence.
- Treat a stall as a stability event. Capture final log lines and process states,
  stop the job as the request directs, and report `STABILITY:` immediately.
- Write the result as soon as the job ends, then start the next queued item.
- Never attach py-spy or a debugger mid-run (REQ_15 hung afterward). Diagnose from
  logs or after the server stops.

## Artifacts

Keep enough evidence for another person to understand and rerun the task.

- **Reading list, read log and card**
  ([CLAUDE.md](../../CLAUDE.md#knowledge-the-ledger-and-reading-lists)): read what your
  brief's reading list names; do not search `/<year>` beyond it unless the brief grants a
  stated search, and ask when it is insufficient. Leave `READ_LOG.md` in the task dir (what
  you opened beyond the list, and why). When a result is worth remembering beyond the task
  (an accepted recipe, a consequential negative result, a corrected assumption, a decision
  pending with the user), add `CARD.md`; the controller promotes it. Never edit the ledger. Use the
artifact layout above: task records in the task dir; checkouts, binaries and other
data in `repos/`, `bin/`, `misc/`. Name files by purpose
(`probe_kv_cache_dtype.py`, not `test2.py`).

- **Probes**: test ambiguous requests or environment assumptions (paths, versions,
  flags, imported code) instead of guessing. Keep every probe, including disproved
  theories, with one line stating its finding. The user reads them to learn what
  was unclear.
- **Patches, required for every development task**: keep `patches/` and
  `patch_revision.md`. Record the base commit before editing. Snapshot each coherent
  change as sequential `NNNN_<desc>.patch`; never overwrite. Log file, repo, base,
  change, reason and outcome per patch. The revision log must stand alone.
- **Never dump whole environments.** Login env may contain `GH_TOKEN`,
  `AMD_LLM_API_KEY`, `ANTHROPIC_API_KEY`, `ANTHROPIC_CUSTOM_HEADERS` (a subscription key) and
  `CLAUDE_CODE_MESSAGING_TOKEN`; child processes inherit them. Record only an allowlist
  of relevant server variables (`SGLANG_*`, `AITER_*`, `HIP_*`, `HSA_*`, `ROCR_*`,
  `TRITON_*`, `PYTHONPATH`, ...). Never save unfiltered `env`, `/proc/<pid>/environ`
  or `docker inspect`. Check copied scripts too: a reused snapshotter exposed five
  secrets in `server_envs/` across three boxes (ww43). Mask exposed artifact values
  with `<masked>` where you may write; report locations you cannot edit.
- **`english.md`**: the user is improving their English. For genuinely awkward prompt
  phrasing, quietly append `Original / Better / Why`, one line each. Never interrupt
  the task or correct the user's English in replies unless asked.

## Local callbacks

Use `utils/local_agent.py` or its standalone copy for personal-Windows work such as
OneDrive/SharePoint. Follow [Local and remote agents](../../CLAUDE.md#local-and-remote-agents)
and [Credentials](../../CLAUDE.md#credentials).

The handoff must deliver `local_agent.py`, `auth.env`, and a separate token-only file
into your **exact container**. A controller's private path is not automatically
visible here. Source `auth.env` without printing/tracing it; it sets the URL and
`SRA_TOKEN_FILE`. Never source the token-only file or set `SRA_TOKEN_FILE` to `auth.env`.
Use only the supplied endpoint/auth path; report an unavailable route rather than
substituting one. Pass credential paths, never literal secrets in commands, prompts
or artifacts.

Name origin host/container/task/session and every file/destination in the ask.
Retain the job ID and terminal result in your report. When the laptop chat that acts
as the helper awaits your headless turn, use `--no-wait` (MCP `wait: false`), return
the ID, and **end the turn**.
It can then service the request and resume you with `--resume <exact-id>`. This handoff
provides the wake-up required above. Interactive/autonomous callers may wait only if
an independent helper is actively servicing the mailbox.

`ping` proves connectivity, not servicing. Only terminal `ok` is success; `fail` is
failure, and pending/running/timeouts are not success. After an interrupted or timed-out
mutating ask, inspect the saved job before retrying; never blindly repost it.

## What not to turn into a tool

Keep probes and task-specific setup scripts in their task dirs, named for their
purpose. Similar tasks often need different script contents. Add a reusable tool to
this skill or oaka only after it recurs across several tasks almost unchanged.
