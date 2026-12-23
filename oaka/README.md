# oaka — worker reference

This directory contains oaka's source and **library**. Each worker container has
its own akao-workflow clone (`$AKAO_REPO_ROOT`, default `/root/akao-workflow`).
`akao init` delivers the hook-built, git-ignored static `oaka/bin/oaka` and links
it onto PATH.

This reference covers commands, generated artifacts and field semantics. The
[worker procedure](../skills/worker/SKILL.md#servers-benchmarks-other-revisions-a-b-a-bisect--oaka)
defines agent responsibilities, including what not to hand-write and when to ask.
[Shared rules](../CLAUDE.md#where-you-are) define artifact ownership and layout;
[developer invariants](../DEVELOPMENT.md#oaka-invariants) govern implementation changes.
Design reasons are in [SPEC](../SPEC.md#measurements).

```
$AKAO_REPO_ROOT/oaka/
  bin/oaka                          static binary (git-ignored; the hook builds it, init ships it)
  profiles/<model>/<recipe>.toml    server launch recipes, self-contained (see Profiles)
  suites/<name>.toml                named benchmark matrices applied to a profile (see Suites)
  stacks.toml                       packages a plan may install from a git tree (see Stack)
```

## Workflow

A **Work Directory** holds `plan.toml` and its generated scripts, logs and results.
Run commands there, or select it with `-C <dir>`:

```bash
oaka draft --profile <model>/<recipe> --gpus 6,7 --client gsm8k --client fixed-seq [--stack sglang]
# edit plan.toml
oaka check      # every error names the field to fix; --json for agents
oaka compile    # -> scripts/ (+ plan.lock.toml)
oaka run        # compile, then scripts/run_all.sh
oaka doctor     # this worker: GPU arch, ROCm version, prerequisites; --json for agents
                # (`gpu index`: plan GPU = amd-smi GPU, where amd-smi numbers them differently)
oaka profile ls | show <p> | diff <a> <b> | save <server> --as <model>/<recipe>
oaka suite ls | show <s>
oaka draft --suite <s> --profile <model>/<recipe> --gpus 4,5 [--thinking] [--port N] [--stack <pkg>@<commit>]
                # one plan per layout: <dir>/<layout>/plan.toml (see Suites)
```

- `draft` uses supplied hints and detected machine data: GPU architecture,
  compatible profiles and models under `/model`. A single server gets all
  `--gpus`; multiple servers take their pinned `tp` (or 1) GPUs each, in order.
  Each `--client` applies to every server. Each `--stack` adds a
  `[stack.<package>]` block; `<package>@<commit>` also sets its commit.
  `--thinking` sets gsm8k clients' `thinking` for reasoning models such as gpt-oss.
- Use a numbered task directory under the worker's artifact root
  (`AKAO_ARTIFACT_ROOT`, pinned by `akao init`). `check` warns if the Work
  Directory is outside that root or is the root itself.
- `check --json` returns `ok: true` with `machine`, `servers`, `clients`, `stack`,
  `vary` and `warnings`; every server includes `engine`. Failure returns
  `ok: false` and `error` with exit 1. `doctor --json` returns `ok` and `checks`;
  each check has `status` (`ok`, `warn` or `fail`), `check` and `detail`.
  JSON mode preserves the normal exit codes.
- `compile` writes `scripts/` and removes previously generated scripts no longer
  needed by the plan. Do not edit generated scripts: change the plan and
  recompile, or copy a script for an experiment.

### Generated scripts

| Script | Purpose |
|---|---|
| `server_<name>.sh` | Run one foreground server with its own compile caches. A [PD profile](#prefill-decode-disaggregation) instead produces `server_<name>.prefill<i>.sh`, `server_<name>.decode<i>.sh` and `server_<name>.router.sh`. |
| `client_<NN>_<kind>_<server>.sh` | Run one client against its running server. |
| `step.sh [<label>]` | Start servers, wait for readiness, run clients in plan order, then stop servers, including on failure or Ctrl-C. |
| `server_processes.py` | Stdlib ownership helper for `step.sh`; validate process identities and signal owned processes through Linux pidfds. |
| `run_all.sh` | Execute the complete plan; this is what `oaka run` executes. |
| `stack.sh`, `install_<package>.sh` | Install and verify packages for plans with `[stack]`. |
| `bisect_step.sh`, `metrics.py` | Support varying-stack plans: execute a bisect step and extract step metrics. |

Server startup empties `TRITON_CACHE_DIR`, `XDG_CACHE_HOME` and the engine cache
(SGLang's `SGLANG_CACHE_DIR`, vllm's `VLLM_CACHE_ROOT`). Their default location is
`<artifact root>/misc/<plan directory's path under the root>/cache_<name>/`,
keeping built intermediates out of task directories. Outside the artifact root,
or without `AKAO_ARTIFACT_ROOT`, use the step's `logs/cache_<name>/`.
`step.sh` removes caches after stopping servers unless `keep_caches = true`,
for example to inspect generated kernels. Plan or profile environment entries
can redirect caches, including to a shared warm cache.
See the [cache rationale](../SPEC.md#measurements).
See [cache contamination](../accident_story.md#ww42-shared-compile-caches) and
[journal caches](../accident_story.md#1101-journal-caches).

Readiness means SGLang's ready log line, HTTP 200 from `GET /health` for vllm/ATOM,
or HTTP 200 from a one-token `POST /generate` through a PD router. Routers start
after their servers. A crash marker, exit or 30-minute startup timeout in the
component being awaited or a previously started server fails the step.

Before server exec, the ownership helper records the leader's PID, start time,
UID, session and group. It sends TERM only to the validated leader, then KILL
after 60 s to surviving owned group members, including children of a dead leader.
It allows up to 60 s more for exit: 120 s total, with survivors named. Linux
Python pidfd APIs are required (`oaka doctor`'s `pidfd` check). Unknown ownership
fails the step and retains caches and `logs/.server_ownership.*`.
See the [ownership rationale](../SPEC.md#measurements).
See [unsafe teardown](../accident_story.md#ww43-unsafe-teardown).

### Output and exit codes

Output goes to `logs/` and `results/<NN>_<kind>_<server>/`. A labeled step uses
`logs/<label>/` and `results/<label>/`, emptied before that step. Reruns overwrite
same-named points. A fixed-seq client's `summary.csv` has one row per point from
that run, using its [first repeat](#fixed-sequence-throughput); every repeat's
JSON and log remain beside it.

`run_all.sh`/`step.sh` exit codes are 0 for success, 3 for a failed gate (gsm8k
score, fixed-seq throughput below its minimum, or incomplete trace capture),
2 for single-run stack-install failure,
1 for other failures, and 130 for Ctrl-C. A per-revision plan exits 1 if any
step failed; a bisect exits 0 when it identifies a single first bad commit.

## Plan (`plan.toml`)

```toml
# keep_caches = true       # keep the servers' compile caches after the step (in misc/; see server_<name>.sh)

[[server]]
name = "quant"
profile = "gpt-oss-120b"     # = gpt-oss-120b/base
gpus = [7]                 # required; --tp = their count unless the profile pins tp
# port = 29911             # default: random free port in 29900-30100 (not 30000), kept in plan.lock.toml
# model = "/model/..."     # default: the profile's model
[server.env]               # overlays the profile; NAME = false drops the profile's (see [env] below)
SGLANG_USE_AITER_MOE_GU_ITLV = "0"
[server.args]              # overlays the profile; flag = false drops
page-size = 64

[[client]]
kind = "gsm8k"             # accuracy gate: the run stops when score < min_score
server = "quant"
thinking = false
min_score = 0.90
# num_examples = 20         # smoke subset of N questions; default all (the full gate)

[[client]]
kind = "fixed-seq"         # InferenceX fixed-sequence-length throughput
server = "quant"
isl_osl = [[1024, 1024], [8192, 1024]]
conc = [4, 8, 16, 32, 64]
range_ratio = 0.8
repeats = 1                # default; the first run is the point's number (see below)
# off_spec = { prompts_per_conc = 4 }   # results get OFFSPEC in their names
# min_output_tok_s = 3000  # gate: each point's output tok/s (its first run) must reach it
# lockstep = "pair"        # run with the other fixed-seq clients named "pair" (see below)

[[client]]
kind = "trace"             # SGLang GPU traces of these points' steady state (see below)
server = "quant"
isl_osl = [[1024, 1024]]
conc = [16]
range_ratio = 0.8
# decode_steps = 20        # DECODE steps of the clean decode capture (default 10, 2..1000)
# prefill_steps = 0        # EXTEND steps the prefill captures total (default 10); 0 = decode traces only
# off_spec = { skip_warm = true }   # no warm run: hang hunts, long contexts; results OFFSPEC, no number

[stack.sglang]             # optional: install a package of stacks.toml first (see Stack)
tree = "/2026/ww44/me/repos/sglang/kv_sweep"
commit = "aa5551d9b6"
```

Client policy is fixed; the plan exposes only supported variations.

### Fixed-sequence throughput

`fixed-seq` runs InferenceX's `python3 -m infx.bench fixed-seq point` with backend
`vllm`, tokenizer set to the model path, model set to the served name, and
10 prompts per concurrency. Warmups, `--ignore-eos`, request rate and percentiles
follow InferenceX policy.
See [client-policy drift](../accident_story.md#ww41-client-policy-drift).

Each point runs `repeats` times (default 1), consecutively on the same server.
**The first run is the reported measurement** in `summary.csv`, the gate and
`compare.csv`; never substitute a later repeat, average or median. It matches
InferenceX's published window: one scored burst after in-client warmup, including
full prefill.

Later repeats remain raw data: seeded prompts can reuse prefix/radix cache and
skip prefill, or benefit from kernels compiled on run 1
([first-run](../accident_story.md#ww43-first-run)).

### Accuracy gate

Use `sgl-eval`, never `sglang[test]`, which can install PyPI SGLang over the image's.
`gsm8k` runs `sgl-eval run gsm8k` with temperature 1.0, top-p 1.0, seed 42,
8192 maximum tokens and 64 threads. `num_examples = N` limits it to N questions
(`--num-examples`) for start-up smoke checks of flag variants; such a score is a
smoke result, not the full gate.
See the [measurement rationale](../SPEC.md#measurements).

### Lockstep clients

Clients normally run sequentially in plan order. To measure concurrent server
load, such as two TP1 servers on one remote host, give their fixed-seq clients
the same `lockstep` name. At the first such client's position in the plan,
`step.sh` starts the group together and synchronizes every repeat of every point.
Clients wait in `logs/lockstep_<name>/`; a faster server idles until the slowest
run ends.
See [idle-neighbour measurements](../accident_story.md#1019-idle-neighbour).

Use one client per server with identical `isl_osl`, `conc` and `repeats`.
If one fails, the others stop before their next run. Each retains its own
results and `summary.csv`. The additional
`results/lockstep_<name>/summary.csv` contains, per point, the slowest server's
row (lowest first-run output tok/s), representing throughput every server in
that group sustained. A client script run directly does not synchronize.

### GPU traces

A `trace` client captures steady-state SGLang GPU traces for Chrome/Perfetto,
one file per TP rank. Capture policy is fixed; the
[profiling procedure](../skills/worker/profiling.md#standard-capture)
explains its rationale and verification.
Former copied drivers: [trace drivers](../accident_story.md#ww42-trace-drivers).

- Only SGLang servers are supported. oaka sets `SGLANG_PROFILE_V2=1` so captures
  respect stages; V1's by-stage profiler ignores `profile_stages` and can overwrite a prefill trace
  ([V1 overwrite](../accident_story.md#profiler-v1-overwrite)). It also
  sets `SGLANG_ADMIN_API_KEY=oaka-trace-local`, sent by the driver and probe as
  `Authorization: Bearer`. Since
  [SGLang change 52929](https://github.com/sgl-project/sglang/pull/52929),
  `/start_profile` returns 403 without an admin key. This fixed local value is
  not a credential. Conflicting plan/profile values for either variable are
  rejected. `check` flags fixed-seq measurements from the same server; use the
  trace client's own warm run as its reported throughput.
- Once per client, `scripts/trace_probe.py` checks live profiler behavior using
  throwaway requests: captures end at the next stage change, `num_steps = 9`
  records 10 steps, and traces contain GPU kernels. On torch 2.12 / ROCm 10.1,
  traces contain CPU events only unless SGLang includes
  [change 44292](https://github.com/sgl-project/sglang/pull/44292)
  ([CPU-only traces](../accident_story.md#ww43-cpu-only-traces)). Probe failure
  stops the client before any benchmark run (exit 1).
- Each point gets a warm run of the compiled InferenceX fixed-seq point
  (10 prompts per concurrency), then up to three profiled passes driven by
  `scripts/trace_point.py`, each preceded by `POST /flush_cache`. Passes use
  InferenceX's client with `--profile`; its hook marks the end of warmups.
  Captures are armed one at a time while 50–85% of measured requests are complete.
  First obtain one clean decode capture with `decode_steps` `DECODE` steps
  (default 10) at `bs = conc`; then collect `prefill_steps` `EXTEND` steps
  in total (default 10). With `prefill_steps = 0`, neither the passes nor the
  probe arm prefill captures; probe prefill check A is skipped. Any capture
  still armed at burst end is triggered by a throwaway request and marked unused.
- The only trace `off_spec`, `off_spec = { skip_warm = true }`, skips the warm
  run but preserves probing, flushing and capture policy. Results use
  `<point>_OFFSPEC` and contain no `warm.json`, so no throughput measurement
  is available. This supports hang investigations and long contexts
  ([long warm run](../accident_story.md#1130-long-warm-run)).
- Point artifacts are `<client>/<point>/warm.json` (the throughput to quote),
  `traces/`, `pass<N>/` (profiled results/logs), `state.json` (capture files,
  steps, bs, toks and whether used), and `record.json` (events with completion
  counts). Client-level artifacts include `<client>/probe/` and `captures.csv`
  across points. Profiled passes stall the scheduler; their throughput is not
  the point's measurement. An incomplete point after the final pass gives
  exit 3, while remaining points still run.
- `oaka doctor`'s `trace` check verifies the InferenceX interfaces used by the
  driver: `fixed_seq.Point`/`client_argv`, `ASYNC_REQUEST_FUNCS` and the
  `--profile` hook.

## Stack (`[stack.<package>]`, `stacks.toml`)

The **stack** selects the source trees of Python packages imported by servers.
The worker container has one venv: stack changes are plan-wide and affect every
process in that container. `stack.sh` refuses to run while a SGLang, vllm or
ATOM server is running. Packages omitted from the plan remain unchanged.
See the [stack rationale](../SPEC.md#source-stacks).

```toml
[stack.sglang]
tree = "/2026/ww44/me/repos/sglang/kv_sweep"   # required: a git worktree of the package's repo;
                                               # created (git worktree add --detach) when missing
commit = "aa5551d9b6"     # install this revision.  No commit: the tree as it is (local patches)
# commits = ["<A>", "<B>", "<A>"]     # instead: the whole plan once per revision
# bisect = { good = "<A>", bad = "<B>" }   # instead: git bisect run, gates decide
# clean = "never"         # or "before-install": delete stacks.toml's clean paths first.
                          # Default: before-install for bisect, never otherwise
```

Keep stack trees at `$AKAO_ARTIFACT_ROOT/repos/<pkg>/<purpose>`, following the
[shared artifact layout](../CLAUDE.md#where-you-are), not inside task directories.
`oaka draft` uses the task name without its numeric prefix as `<purpose>` so
plans in one task share a tree. Commit edits on a branch: `stack.sh` refuses
to check out a revision over modified tracked files. The worktree is registered
in the container's checkout and lives under that worker's own root.

Specify at most one of `commit`, `commits` and `bisect`; omitting all three
installs an existing tree as it is. Creating a missing tree requires a revision.
Only one package may vary across steps (`commits` or `bisect`). The tree cannot
be the source repo itself because image checkouts carry build edits. Revisions
are never fetched; an unknown revision fails with a `git fetch` hint.

For each package, in `stacks.toml` order, `stack.sh`:
1. Creates the worktree if needed and refuses a revision checkout over modified
   tracked files. Commit/stash them, or omit `commit` to install the current tree.
2. Cleans selected caches, or lists the caches retained.
3. Runs `install_<package>.sh` in the tree.
4. Restores files listed in `restore`, including on failure and Ctrl-C.
5. Verifies the requested git commit and that `import <module>` resolves inside
   the tree.

Verify import path and git HEAD rather than `__version__`; setuptools_scm can
mislead across a fetch. Every server script prints `pip show` for the record.

Installation always runs; there is no "already installed" shortcut.

### Revision comparisons

With `commits`, each step installs one revision and runs `step.sh <n>_<sha>`.
Failed steps are recorded without skipping later revisions. At the end,
`results/compare.csv` is printed and records each step's gsm8k scores and
first-run fixed-seq measurements.

An **A-B-A comparison**, `commits = [A, B, A]` with `clean = "never"`, tests
whether B changes the measurement. The table adds B/A1 (the effect) and A2/A1
(the return control). A2/A1 should return to about 1; otherwise investigate
state retained across the swap, such as a JIT cache or installation.
Trust B/A1 only when it exceeds run-to-run noise (about 1–2%; measure it for the run); use more steps
(A-B-A-B-A) to confirm a small effect. Within-server repeats further warm caches
and do not replace that control. Each step starts with empty compile caches and
uses InferenceX's in-client warmup so compilation cost is treated consistently.

### Bisect

`bisect = { good, bad }` identifies the first regressing commit:
1. Get endpoint commits from the two runs' server logs (`[server ...] pip` lines).
2. Measure both endpoints with a `commits` plan using one inexpensive,
   high-contrast point.
3. Set a gate midway between their measurements: fixed-seq `min_output_tok_s`,
   or gsm8k `min_score` for an accuracy regression.
4. Confirm candidate X with `commits = ["X^", "X", "X^"]`.

`run_all.sh` first installs the bad endpoint, creating the tree, then runs
`git bisect run scripts/bisect_step.sh`. Each step reports good when gates pass,
bad when a gate fails, or skip when installation, server startup or a client
fails; infrastructure failures are not regression verdicts. Measurements go to
`results/bisect/bisect.csv`; inability to write them stops the bisect. Git's log
goes to `results/bisect/bisect.log`. At completion, the bisect is reset and the
resulting tree reinstalled so the venv matches it. After Ctrl-C, the recovery
command is printed instead.
See [recorded measurements](../accident_story.md#ww40-bisect-measurements).

### Stack toolchain

SGLang builds Rust extensions with cargo. Init attempts to install it, and
`oaka doctor` warns if neither PATH nor `~/.cargo/bin` provides it. If missing,
follow the recipe before the first `stack.sh` and report the version:
`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`.
If a permission check refuses the pipe into sh, download rustup-init and its
`.sha256` from `https://static.rust-lang.org/rustup/dist/<target>/` into
`<root>/misc/<task>/rustup/`, verify with `sha256sum -c`, and run with `-y`.
Targets are `x86_64-unknown-linux-gnu` or `aarch64-unknown-linux-gnu` on GB300.
This changes neither the brief's grants nor the recipe approval requirement (ww48).

### Package recipes

The library's `stacks.toml` defines each package:

```toml
# provenance and lessons as comments, as in profiles
[sglang]
description = "one line"
repo = "/sgl-workspace/sglang"     # trees are worktrees of it
module = "sglang"                  # must import from inside the tree after the install
restore = ["python/pyproject.toml"]   # tracked files the recipe edits in place
# pythonpath = "."                 # put this tree dir first on the servers' PYTHONPATH
install = '''
# bash, run with set -euo pipefail in the tree; given TREE, SP (site-packages),
# STATE (per-package dir for markers), GPU_ARCH (of the plan's GPUs, e.g. gfx950)
'''
# or, where the build differs per GPU arch, one recipe per arch instead:
# [sglang.install]
# "gfx942 gfx950" = ''' ... '''
# gfx1250 = ''' ... '''

[sglang.clean]            # only what is safe to delete any time: caches, not install state
paths = ["~/.cache/sglang/jit"]    # absolute or ~/; globs allowed below the first dirs
tree = ["**/__pycache__"]          # globs in the tree; only paths git ignores, with no
                                   # tracked file inside, are removed
```

Operations required on every install, such as purging stale eggs or moving a
shadowing directory, belong in `install`, not `clean`. File order is dependency
order: `triton`, then `aiter` (built against that Triton), then `sglang`.
See [install-state cleaning](../accident_story.md#stack-install-state).

Per-architecture recipes are selected by the plan's GPUs. `oaka check` fails if
no recipe matches, such as `[stack.triton]` on gfx950. `stack.sh` also refuses
an image whose `GPU_ARCH_LIST` names another architecture.

- `sglang`: AOT `sgl_kernel`, rebuilt only when its sources change, plus an
  editable package.
- `aiter`: separate gfx942/gfx950 and gfx1250 recipes following
  `rocm.Dockerfile`. Reuse submodules from the image checkout, install
  `requirements.txt`, run `build_ext --inplace`, then install editable. Kernels
  JIT-build into the tree on first use rather than being prebuilt. The image's
  `/etc/bash.bashrc` adds `/sgl-workspace/aiter` to PYTHONPATH, overriding an
  installed package, so `pythonpath = "."` puts the selected tree first.
  Image AITER patches are not reapplied; commit required patches in your tree.
  See [prebuilding](../accident_story.md#aiter-prebuild).
- `triton`: gfx1250-only source build following its image. gfx942/gfx950 images
  supply a wheel without a source tree, so no recipe is provided. The build
  needs network access; the image's version is recorded in package state.
- `clean = "before-install"` removes SGLang's `~/.cache` and `~/.tilelang`;
  AITER's `~/.aiter`, `~/.flydsl` and in-tree JIT builds; Triton's `~/.triton`
  and `~/.cache`; and `__pycache__` in every tree.

## Suites (`suites/<name>.toml`)

A **suite** names a benchmark matrix: server/GPU layouts, ISL/OSL pairs,
concurrencies and an optional gsm8k gate. A profile defines what is served;
a suite defines what is measured, keeping named suites consistent across remote
hosts and recipes.
See the [suite rationale](../SPEC.md#recipes-and-mirrors).
See [matrix drift](../accident_story.md#1026-suite-drift).

`oaka draft --suite <s> --profile <p> --gpus <...>` writes one ordinary plan per
layout at `<dir>/<layout>/plan.toml`. Check, compile and run layouts sequentially
with `oaka -C <dir>/<layout> run`. Each server gets gsm8k first when the suite
defines a gate, then fixed-seq over its points under the
[first-run policy](#fixed-sequence-throughput). With `client = "trace"`, it gets
a [trace client](#gpu-traces) instead; that plan's purpose is trace collection,
not a throughput sweep.

```toml
# provenance and reasons as comments, as in profiles
description = "one line"
arch = ["gfx1250"]               # what it is for; the draft refuses another machine's arch
extends = "<suite>"              # optional: its fields, overridden; its layouts, then these
gpus = 2                         # how many GPUs --gpus must give
partitions_of_one_gpu = true     # they are one physical GPU's partitions: --gpus 2k,2k+1 (DPX)
isl_osl = [[1024, 1024], [8192, 1024], [70000, 300]]
conc = [4, 8, 16, 32, 64]
# points = [[1024, 1024, 64], [70000, 300, 4]]   # or exact [isl, osl, conc] points instead of the
                                 # matrix: one client per concurrency, in the order listed
# client = "trace"               # default "fixed-seq"; trace layouts take no lockstep
# decode_steps = 20              # trace suites only: each trace client's decode_steps (default 10)
# prefill_steps = 0              # trace suites only: each trace client's prefill_steps (0: decode only)
range_ratio = 0.8                # default 0.8
gsm8k = { min_score = 0.93 }     # optional: a gate per server

[env]                            # optional: every server's [server.env] in the plans (false drops)
SGLANG_ALLOW_OVERWRITE_LONGER_CONTEXT_LEN = "1"
[args]                           # optional: every server's [server.args]: what the points need of any
context-length = 1049088         # recipe; a child suite's entries override its parent's by name
max-running-requests = false

[[layout]]
name = "tp1x2"                   # the plan's directory; its servers are tp1x2_0, tp1x2_1 (one: tp1x2)
servers = [[0], [1]]             # one entry per server: positions in --gpus
lockstep = true                  # measure them together (their fixed-seq clients in lockstep)
# variant = "tp2"                # serve <profile>:tp2, the recipe's [variant.tp2] for this layout
# points = [[32768, 1024, 97]]   # this layout's own exact points, replacing the suite's (a TP1
                                 # server that cannot hold the suite's concurrency in its KV cache)
```

A layout selects recipe-specific settings through a variant: for example,
TP2's all-reduce flag, a shape's context length or PD's `[pd]` table.
`variant = "tp2"` serves `<profile>:tp2`; draft fails with the missing table's
name if it is absent. The legacy `profile_suffix = "-tp2"` remains supported.
`--port N` assigns server ports from N upward, reusing them across layouts;
PD bootstrap ports are still selected separately. Pin ports when workers share
the remote host's network.

| Suite | Layouts (on `--gpus 2k,2k+1`) | Points and gate |
|---|---|---|
| `mi45x-dpx-standard` | `tp1` (first partition, sibling idle), `tp1x2` (TP1 on each, in lockstep), `tp2` (`<profile>:tp2`) | 1024/1024, 8192/1024, 70000/300 x conc 4, 8, 16, 32, 64; gsm8k 0.93 |
| `mi45x-dpx-extra` | Standard layouts plus `pd1p1d` (TP1 prefill + TP1 decode, router; `<profile>:pd1p1d`) | Same points and gate as standard |
| `mi45x-dpx-ep` | Standard layouts plus `tp2ep2` (TP2 with `--ep-size 2`; `<profile>:tp2ep2`) | Same points and gate as standard |
| `trace-1101` | `tp1` (one GPU; on DPX select `2k`, leaving `2k+1` idle) | Traces (`client = "trace"`) of 1024/1024 c64, 8192/1024 c64, 70000/300 c4; gsm8k 0.93 |

## Profiles (`profiles/<model>/<recipe>.toml`)

The library is the single source of server recipes. Edit profiles directly or use
`oaka profile save`.
They are git-tracked changes in the worker's own clone; commit them and hand them
back under the [tool-fix rules](../CLAUDE.md#fixing-the-tools).
See the [recipe rationale](../SPEC.md#recipes-and-mirrors).
Former external libraries: [profile delivery](../accident_story.md#profile-library-delivery).

Profile names are `<model>/<recipe>`, with `<model>` shorthand for
`<model>/base`. A variant is `<model>/<recipe>:<variant>`. Mirror imports use
`<model>/infx-<entry>` with variants for per-point server settings.
`<model>` is the model family name, such as `gpt-oss-120b`; the `model` field
contains the actual filesystem path.

**Profiles are self-contained.** The library is delivered without the console's
`ww*` directories. Its only profile reference is `extends`, resolving another
library profile; no external provenance path is allowed. Record sources,
measurements and reasons for flags as `#` comments. `origin` is rejected.
See [external provenance](../accident_story.md#ww41-profile-provenance).

```toml
# <what this recipe is, where it came from, what it measured, why each flag is here>
description = "one line: what this recipe is"
arch = ["gfx950"]          # what it is for: GPU arch, or [arch, ROCm version]; absent = any
extends = "<model>/<recipe>"   # optional; [env]/[args] below overlay the parent
engine = "vllm"            # optional: sglang (default), vllm or atom; inherited through extends
model = "/model/<dir>"
tp = 1                     # optional pin

[env]
NAME = "value"             # NAME = false drops an inherited one

[args]                     # sglang.launch_server flags without --
flag = true                # --flag; false drops an inherited flag
key = 1                    # --key 1; a list gives --key v1 v2
```

`NAME = false` removes an inherited `export NAME=...` from `server_<name>.sh`;
it does not unset the variable. The server still inherits oaka's environment,
including image defaults such as `HIP_FORCE_DEV_KERNARG=1` in gfx1250 sgl-dev
images. To measure with the variable unset, use `env -u NAME oaka run`.

oaka derives model, TP and port flags from plan fields. Do not supply them as
profile or plan `[args]`, including engine aliases (`model-path`, `model`, `tp`,
`tp-size`, `tensor-parallel-size`, `port`, `server-port`) or argparse prefixes.
oaka also owns `HIP_VISIBLE_DEVICES`, or on NVIDIA `CUDA_VISIBLE_DEVICES` with
`CUDA_DEVICE_ORDER=PCI_BUS_ID`, so plan GPU n matches nvidia-smi GPU n.
Flag names contain only letters, digits, `-`, `_` and `.`; put values on the
right of `=`, not inside the name. `arch` and `description` are not inherited
through profile `extends`.

### base1222 with small-batch EP routing

`gpt-oss-120b/base1222-b3` extends `base1222`, preserving its arguments,
environment and shape variants, and adds `AITER_GPT_OSS_C8_FUSED_ROUTING=1`.
It requires the bundled two-file SGLang producer patch; selecting the profile
alone does not apply source changes. As with base1222, select the source tree
and revision through the plan's `[stack.sglang]`.

Prepare a clean SGLang worktree at
`e136f95bda0e8aba1f42aa5d5a975e712660aa0f`. With `OAKA_LIB` pointing to this
library and `B3_TREE` to that worktree, apply the patch and obtain its revision:

```bash
git -C "$B3_TREE" am "$OAKA_LIB/patches/sglang/gpt-oss-c8-routing.patch"
git -C "$B3_TREE" rev-parse HEAD
```

Set `[stack.sglang].tree` to that worktree and `.commit` to the printed revision;
keep `[stack.aiter].commit` at
`c0df11894fda657480a3e4272f96c811982f105d`. `oaka compile` then emits the normal
stack install and revision verification. The patch opts in for 1–16-row GPT-OSS
EP routing; the existing 17–256-row route and EP sort remain unchanged. The
profile exposes `tp2ep2-gluon-32k`, `tp2ep2-gluon-128k` and `tp2ep2-gluon-1m`
with the parent's settings.

### Engines

`engine` selects the server command; other profile behavior is shared:

| `engine` | command | oaka adds | ready when |
|---|---|---|---|
| `sglang` (default) | `python3 -m sglang.launch_server` | `--model-path M --tp N --port P` | its log says "The server is fired up and ready" |
| `vllm` | `vllm serve` | `M --tensor-parallel-size N --port P` | `GET /health` answers 200 |
| `atom` | `python3 -m atom.entrypoints.openai_server` | `--model M -tp N --server-port P` | `GET /health` answers 200 |

`[args]` entries become long flags (`key = v` → `--key v`). Write ATOM's
`--kv_cache_dtype fp8` as `kv_cache_dtype = "fp8"`. Represent structured vllm
flags such as `-cc.pass_config.fuse_rope_kvcache=True` as one JSON value:
`compilation-config = '{"pass_config": {"fuse_rope_kvcache": true}}'`.
Clients use the OpenAI API independently of the serving engine.
`stacks.toml` provides package recipes only for SGLang, AITER and Triton.

### Variants

**One recipe is one file, including its variants.** The top level defines the
default; `[variant.<name>]` tables overlay it like child profiles for layouts
or customizations: `tp2`, shapes such as `32k`, compositions such as `tp2-32k`,
`trace`, or PD. Select one as `<model>/<recipe>:<name>`:

```toml
description = "gpt-oss-120b base1130_v3 (TP1): ..."
arch = ["gfx1250"]
extends = "gpt-oss-120b/base1130_v1"   # variants are inherited by name (below)
[env]
SGLANG_32K_DENSE_FP8 = "1"

[variant.tp2]
description = "TP2: both partitions of one DPX GPU"
[variant.tp2.args]
disable-custom-all-reduce = false

[variant.32k]
[variant.32k.env]
SGLANG_AITER_HONOR_EXPLICIT_MEM_FRACTION = "1"

[variant.tp2-32k]
from = ["tp2", "32k"]          # compose: those first, in order, then this table
[variant.tp2-32k.args]
max-running-requests = 192     # what only TP2 at 32k needs

[variant.trace]
arch = []                      # optional: replaces the file's arch for this variant
[variant.trace.args]
enable-mixed-chunk = false
```

- **Inheritance by name.** Resolve `<child>:<v>` from `<parent>:<v>`, then
  overlay the child's top level and its `[variant.<v>]`, file by file from the
  root. Top-level recipe changes therefore reach all variants. A file exposes
  only variants it declares: add `[variant.tp2]` to expose `<child>:tp2`, empty
  if the parent's settings suffice. `oaka profile ls` lists variants under
  each file; `oaka profile show <p>:<v>` reports composition.
- **Conflict handling.** Variants composed through `from` cannot assign
  different values to the same environment key, flag, `tp`, `model`, `engine`,
  `arch` or `[pd]` key unless the composing variant resolves that key itself.
  Omitted `from` inherits the nearest parent's declaration; `from = []`
  composes nothing. A child's `from` replaces its parent's. Omitting a part
  composed by the parent produces a note in `profile show` and `check`,
  not an error.
- **Pinned inheritance.** `extends = "<model>/<recipe>:<v>"` extends that
  parent variant only; it does not expose the parent's other variants.
- **Backward-compatible names.** Before 2026-12-01, variants were separate
  files named `<recipe>-<variant>`. When no file with that name exists, it
  resolves to `<recipe>:<variant>` so existing plans, briefs and recipes keep
  working. Use `:` in new names.

`profile save` writes a server's plan overrides to a new profile extending its
original profile, including a selected variant (`extends = "<recipe>:<v>"`).
It copies `arch` unless overridden with `--arch` (`gfx950`, or `gfx950:10.1`
to include ROCm), and adds a dated history comment naming the task. Add the
supporting evidence manually.

### Prefill-decode disaggregation

A `[pd]` profile expands one plan server into SGLang prefill and decode
servers behind a router; other engines are unsupported. Prefer the
`sgl-router` binary on PATH, built from the tree's `sgl-router` crate
(for example, `maturin build --release`, then `pip install --no-deps` on the
wheel). Otherwise use older images' Python `sglang_router`:

```toml
extends = "gpt-oss-120b/base1021-tp2"
[args]                     # every prefill and decode server's (the profile's as usual)
disaggregation-transfer-backend = "mooncake"
[pd.prefill]
count = 1                  # default 1; a bare [pd] is one prefill + one decode server
[pd.prefill.args]          # only the prefill servers'; also [pd.prefill.env], and the same for decode
[pd.decode]
count = 1
[pd.decode.args]
mem-fraction-static = 0.8
[pd.router.args]           # router flags (either router: keep to ones both take); also [pd.router.env]
policy = "round_robin"
```

- oaka allocates plan `gpus` in order, `tp` per server: prefill first, then decode.
  One prefill plus one decode at TP2 requires four GPUs. Without pinned `tp`,
  oaka divides GPUs equally.
- Clients use the plan server's port, which belongs to the router. `trace`
  clients are unsupported because they profile one SGLang server. oaka gives each
  prefill/decode server its own port and each prefill server a bootstrap port;
  selected ports persist in `plan.lock.toml` as `<name>.prefill0`,
  `<name>.prefill0.bootstrap`, `<name>.decode0`, and so on.
- oaka owns `--disaggregation-mode`, `--disaggregation-bootstrap-port`, and
  router server/address arguments; profiles and plans cannot set them. The
  generated script tries routers in this order:
  - `sgl-router --model-id <model> [--tokenizer-path <model>/tokenizer.json] --worker-urls
    <prefill url> ... <decode url> ... --host 127.0.0.1 --port <port>`: it reads each server's
    PD role and bootstrap port from `/server_info`. It rejects the Python
    router's `--pd-disaggregation`/`--prefill`/`--decode` flags. Pass the tokenizer
    path when that file exists; without it the router fails with `load tokenizers`.
    `SGLANG_ROUTER_MAX_BODY_BYTES` defaults to 1 GiB because sgl-router's 32 MiB
    limit otherwise returns 413 for bench_one_batch's whole-batch input-ID request;
  - else `python3 -m sglang_router.launch_router --pd-disaggregation --prefill <url> <bootstrap>
    --decode <url> --host 127.0.0.1 --port <port>`.

  `OAKA_SGL_ROUTER` selects the binary (default `sgl-router`; explicit paths
  work). An empty value selects the Python router. The router log's `cmd` line
  records the command used.
- Profile `[env]`/`[args]` and plan `[server.env]`/`[server.args]` apply to every
  prefill/decode server. Role-specific entries overlay their profile's entries;
  `false` drops an entry. Later child-profile and plan overlays still override
  parent role entries. `[pd]` inherits through `extends`; child role tables
  overlay parent tables, and child `count` replaces the parent count.
- `oaka doctor` reports `pd router` (`sgl-router`, otherwise `sglang_router`)
  and `pd mooncake`, warning if a compatible PD profile needs a missing component.

### Target compatibility

`arch` lists supported targets: a GPU architecture string (any ROCm version)
or an `[arch, ROCm version]` pair. `*` matches any value in either position;
at least one target must match the server GPUs and container. ROCm versions
prefix-match: `"10.0"` matches 10.0.x, and components can be wildcards such as
`"10.*"`. For an issue in ROCm 10.0 fixed in 10.1, use two profiles:

```toml
arch = [["gfx950", "10.0"]]               # <model>/rocm10.0: the workaround
arch = [["gfx950", "10.1"], ["*", "11"]]   # <model>/base: without it
```

`oaka check`, and therefore `compile` and `run`, aborts if no target matches.
`oaka doctor` shows GPU architecture and ROCm version; the latter comes from
`.info/version` under `$ROCM_PATH`, `$ROCM_HOME` or `/opt/rocm`. A version-specific
target cannot match when the ROCm version is unavailable. Generated
`server_<name>.sh` repeats the check before launch because scripts can be rerun
in another container. `profile ls` marks incompatible profiles with `!`;
`draft` offers only compatible profiles. Plain architecture strings remain
supported alongside architecture/version pairs.

## Environment

| Variable | Meaning and default |
|---|---|
| `AKAO_REPO_ROOT` | Worker's akao-workflow clone; default `/root/akao-workflow`. Checked by `doctor`. |
| `AKAO_ARTIFACT_ROOT` | Worker's artifact root, pinned by `akao init` and shown by `doctor`. `check` warns when the Work Directory is not a task directory under it. Its year supplies `<year>` below, matching the container's mounted year; otherwise use today's ISO year. |
| `OAKA_LIB` | Library root; default `$AKAO_REPO_ROOT/oaka`, with legacy `/<year>/oaka` fallback in containers without the clone. |
| `OAKA_INFX` | InferenceX tree; default `/<year>/nocopy/InferenceX/inferencex-e2e`. |
| `OAKA_GPUS` | Comma-separated GPU architectures overriding detection: KFD topology on AMD, `nvidia-smi` on NVIDIA. NVIDIA uses compute-capability names `sm_*`; GB300's 10.3 is `sm_103`. Generated server compatibility checks honor this override. |
| `OAKA_ROCM` | ROCm-version override, also honored by generated server compatibility checks. |
| `OAKA_SGL_ROUTER` | PD router binary; default `sgl-router`. An empty value selects Python `sglang_router`. |
| `OAKA_STACK_STATE` | `stack.sh` lock and per-package markers; default `<site-packages>/.oaka-stack`. |
