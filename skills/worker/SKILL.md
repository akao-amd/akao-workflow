---
name: worker
description: Runs worker-container development, benchmarks, revision comparisons, bisects, GPU traces and InferenceX mirrors with oaka. Covers artifacts, reporting and tool handoffs. Use when assigned the worker or mirror-worker role, or asked to benchmark a server, try another revision, bisect a regression, capture GPU traces, or commit/push a change. An explicit role assignment takes precedence over task triggers.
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

Run in the controller's numbered task directory inside `akao_<name>`.
Read [CLAUDE.md](../../CLAUDE.md) first for roles, grants, non-login shells,
artifact ownership, reading lists and exact headless targets/sessions.
`akao open` or resume uses a login shell and clears this home's compile caches.

`AKAO_ARTIFACT_ROOT` pins the root across week changes; older containers use
their configured working directory. `oaka check` warns about plans outside a
numbered task dir. The task directory is your cwd, never the root above it.

Unless the request overrides them, source defaults are SGLang `/sgl-workspace/sglang`,
AITER `/sgl-workspace/aiter`, and Triton `/sgl-workspace/triton-custom` (gfx1250 images
only). Keep everything you produce under the artifact root, sorted below. Read the
specialized references when needed:
- [GPU trace capture](profiling.md): measured-burst timing, profiler rules, verification.
- [Mirror workers](mirror-workers.md): translate and reproduce an InferenceX config.

## Artifact root layout — what goes where

Follow the [shared artifact layout](../../CLAUDE.md#where-you-are):
readable task evidence in `<NNNN>_<desc>/`, checkouts in `repos/<repo>/<purpose>`,
retained binaries in `bin/<name>/<task>/`, other data in `misc/<task>/`.
`<name>` is the container name; oaka puts server compile caches in `misc/`.
The journal excludes repos/bin/misc. Worker specifics:

- Every new checkout, including stack/review trees, uses the repo's name and a
  short purpose; append a serial if taken. Use `triton` for `triton-custom`.
  For another revision while a tree serves, create a sibling purpose:
  `git -C /sgl-workspace/sglang worktree add <root>/repos/sglang/<purpose> <commit>`.
  Checking patch applicability needs only a temporary Git index: read the base,
  apply patches with `--cached`, write its tree and compare the branch's `^{tree}`.
- `oaka draft --stack` uses `<root>/repos/<pkg>/<task>` (without the task number).
  Plans in one task share it. `stack.sh` refuses revision checkout over modified
  tracked files; commit on your branch first.
- Preserve image-checkout worktree history before retirement: deliver patches
  or a bundle, name them in the report, then remove finished worktrees with Git.
  Retirement can leave the worktree without its container-side repository.
  Leave legacy flat `repos/<repo>` checkouts in place.
- Build inside the checkout. Retain/deliver binaries in `bin/`; record repo,
  branch, base, build command/log, patches and every task-created repos/bin/misc
  path in the task report. Link there; do not copy contents back into task dirs.
- Keep init's exceptions `/root/akao-workflow` and `/<year>/nocopy/InferenceX`.
  If a brief puts a checkout/binary in a task dir, follow this layout and report
  the correction. Read sibling worker roots, never write there. Controller handoffs
  preserve source paths and merge across hosts; they never delete or nest one
  worker's files in another's root.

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
- **Use named suites** (`oaka suite ls`) for standard/extra sweeps; do not retype
  their points. Draft one plan per layout and run sequentially. Keep layout/shape
  settings in the recipe's `[variant.<v>]` tables, selected as `<recipe>:<v>`;
  [the reference](../../oaka/README.md#suites-suitesnametoml) owns composition and examples.
- **Gates exit 3.** A gsm8k score below `min_score` fails correctness; do not report
  throughput. Fixed-seq `min_output_tok_s` is a chosen speed threshold for a bisect.
- **Use `[stack]` for SGLang/AITER/Triton revisions.** Recipes live in
  `$AKAO_REPO_ROOT/oaka/stacks.toml`. If none fits, stop, ask the user, and add their
  recipe; do not invent one. A swap changes Python for every process in the container.
  State that in the report.
- **Check Rust before stack setup.** Init attempts rustup; doctor warns if cargo
  is missing. Follow the [stack toolchain procedure](../../oaka/README.md#stack-toolchain)
  before the first install, and report the version.
- **Choose free GPUs** (`amd-smi metric --usage`). Plans use HIP numbering; amd-smi
  can differ. Use the `gpu index` map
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

Fix tool bugs in your private `$AKAO_REPO_ROOT` clone (default
`/root/akao-workflow`), following [the shared rule](../../CLAUDE.md#fixing-the-tools).
Before changes, commits or fork pushes, read [tool-changes.md](tool-changes.md)
for identity, pre-commit, patch ranges and delivery. **Push only when the user asks.**
Do not refresh a worker while it measures. Report small unrelated issues and continue.

- Never push Rust you could not build and test
  ([Build & test](../../CLAUDE.md#build--test): `cargo`, `clippy`, `cargo test`).
  Send a patch for controller testing instead. Docs/skills need no build. Validate
  profiles with `oaka profile show <model>/<recipe>` and `oaka check` on a plan using
  them. List tests not run.

## Commit + push safely — `scripts/commit_safely.sh`, `scripts/safe_push.sh`

For fork/PR branches, use the [commit and push procedure](tool-changes.md#commit--push-safely--scriptscommit_safelysh-scriptssafe_pushsh).
It defines identity, hook checks, creation/amendment and lease guards.

## Usability, then correctness, then performance

Judge every result and report in this order (user, 12-01):

- **Usability**: every server, test and run starts, serves and ends as designed.
  Hangs, crashes, watchdog kills, GPU faults, OOMs, unfinished clients and manually
  killed runs are **stability events**. Put `STABILITY:` in the **first line** of the
  message and RESULT/REPORT, with server trees/SHAs, mode (graph/eager, mixed chunk
  on/off), shape, time and last log line. State whether the **production configuration**
  (filed profile, graph mode) was involved and what run would implicate or clear it.
  Do not bury it below results or dismiss it as diagnostic-only (ww49).
- **Correctness**: pass the requested gates (GSM8K, exactness, trace/dispatch checks)
  and supply controls. A claim that B differs from A needs an A/A repeat to establish
  noise; disclose its absence in the verdict. Gates, pins, fixtures and claim labels
  follow the controller skill's [Experiments](../controller/SKILL.md#experiments) rules:
  a gate changed after the results is a disclosed amendment, never a silent fix.
- **Performance**: report only after both pass, and only as far as the controls support.

## Never wait blind

Long jobs—server startup, benchmarks, sweeps, test suites—need liveness checks, not just
completion checks (ww49).

- Wait within your turn using a bounded loop that exits on success, failure **or
  stall**: no server-log/output growth for 10 minutes, a vanished process, or idle
  GPUs. Even 1M prefill logs every few seconds. Alternatively, background the job
  with a completion wake-up that re-invokes you. Never end a turn with running work
  and no wake-up.
- At **every check**, map each live server's PID/port to its current log
  (`/proc/<pid>/fd/1,2` or its job log). Test new watchers against a finished-job-then-next-job
  sequence so they never follow an old log and kill the next healthy server (ww49).
- Treat a stall as a stability event. Capture final log lines and process states,
  stop the job as the request directs, and report `STABILITY:` immediately.
- Write the result as soon as the job ends, then start the next queued item.
- Never attach py-spy or a debugger mid-run (REQ_15 hung afterward). Diagnose from
  logs or after the server stops.

## Artifacts

Keep enough evidence for another person to understand and rerun the task.

- **Reading list, READ_LOG and CARD**: follow [CLAUDE.md](../../CLAUDE.md#knowledge-the-ledger-and-reading-lists).
  Save them in the task dir; only the controller promotes cards to the ledger.
  Name files by purpose (`probe_kv_cache_dtype.py`, not `test2.py`).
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

For personal-Windows work such as OneDrive/SharePoint, read [the callback contract](../../README.md#local-cursor-and-remote-agents)
and use the supplied `utils/local_agent.py` handoff in this exact container.
Return a no-wait job ID and end the turn when the servicing laptop awaits you;
that handoff supplies the wake-up required above. Keep the ID and terminal result
in your report. A ping proves transport, not servicing or job success.

## What not to turn into a tool

Keep probes and task-specific setup scripts in their task dirs, named for their
purpose. Similar tasks often need different script contents. Add a reusable tool to
this skill or oaka only after it recurs across several tasks almost unchanged.
