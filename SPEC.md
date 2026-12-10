
# akao-workflow

Two CLI tools reduce the routine work of running LLM experiments in containers on remote
Linux boxes, including boxes reached through SSH hops. The local console controls workers
directly; the host remains a transport and resource layer. Deterministic CLI operations
provide reproducible execution, while an agent handles task-specific judgment.

Both tools are written in Rust for `x86_64-unknown-linux-gnu`. `oaka` also has static musl
builds for x86_64 and aarch64 (the ARM64 GB300 trays), so it can run across worker images.

Documentation ownership: [README.md](README.md) covers akao usage;
[oaka/README.md](oaka/README.md) covers oaka; [DEVELOPMENT.md](DEVELOPMENT.md) covers code
changes and implementation invariants; [TEST.md](TEST.md) covers tests.
[CLAUDE.md](CLAUDE.md) (also `AGENTS.md`) provides orientation and shared rules, with
role-specific practice in `skills/<role>/SKILL.md`. This file records intent, decisions,
reasons and open designs, not operating instructions.

## Status

- Milestone 1 — servers and clients: `draft`, `check`, `compile`, `run`, `profile`,
  `doctor`.  Done in ww41; verified on gfx950 with real sglang and InferenceX.
- Milestone 2 — the stack, A-B-A and bisect: `[stack.<package>]`, the library's
  `stacks.toml`, `commits` and `bisect` plans, `draft --stack`, `doctor` checks.  Built in
  ww42 with hermetic tests (a stand-in package in a scratch git repo).  `stacks.toml` has
  recipes for SGLang, AITER (gfx942/gfx950 and gfx1250) and Triton (gfx1250 only). Each
  was built and served once on gfx950, with Triton manually keyed for gfx950 (TEST.md, layer 2).
- Mirror and engines (ww42 weekend): `akao mirror`, profiles for vllm and ATOM, pinned
  artifact roots.  Hermetic tests (stand-in vllm/ATOM servers, a scratch InferenceX repo,
  stand-in ssh/docker/curl).  First real mirror 2026-10-13: `--dashboard` brought up the
  dashboard's gpt-oss-120b MI355X vllm run on n10-17 (vllm/vllm-openai-rocm:v0.22.0; it
  needed the entrypoint override). As of 2026-10-24, no plan was recorded as having run in
  a mirror; the console's `/2026` held none.
- Clients and shapes (ww43): `lockstep` fixed-seq clients and `trace` clients (2026-10-19),
  prefill-decode disaggregation profiles (`[pd]`, 10-22; first one
  `gpt-oss-120b/base1021-tp2-pdd`).  Hermetic tests with stand-in schedulers and routers.
- NVIDIA and the controller's commands (2026-10-24): oaka on NVIDIA GPUs (nvidia-smi,
  `gpt-oss-120b/gb300`), `akao init` setting NVIDIA workers up fully with an aarch64 oaka for
  the GB300 trays; `akao task`, `akao open`, `akao rm` around a worker.

## Local driver: `akao`

Git/docker-style subcommands; the console reaches a worker through SSH to its host's Docker.

### Decisions on bringing up a worker (`akao init`)

- **A worker is a container named `akao_<name>`**, with a brief purpose-based name, not
  a Docker-generated name.
- **What differs between boxes is one row of `hosts.tsv`**: model path, docker socket, host
  home, and extra `docker run` arguments (`rest`, appended to the fixed skeleton, never
  replacing it).  Why: the boxes' specs differ (models on various drives, docker storage
  moved for space), and a shared account (`amd`, `root`) may use a manually exported
  home directory. Connection details (hostnames, keys, logins) stay in the config root's
  `.ssh/config`.
- **The image is required**, with no default per host or global (ww42): a default image goes
  stale silently, and a worker brought up on an old image costs a debug session.  An existing
  worker keeps the image it runs.
- **Every worker uses the same paths**: `/model`, `/var/run/docker.sock`,
  `/<year>` from `<host home>/<year>`, and `/root` from a home template copied once.
  The Docker socket lets workers control other host containers. Why: the journal and
  existing scripts already use year roots such as `/2026`; consistent paths keep briefs,
  scripts and habits portable across workers and boxes.
- **The container only waits** (`--entrypoint sleep <image> infinity`, with `--init`);
  work runs through `docker exec`. Why: image entrypoints are not worker startup commands.
  vllm's `vllm serve` entrypoint interpreted `sleep` as a model, exited, and let `--rm`
  remove the container. `--init` reaps orphaned worker processes; `sleep` alone cannot.
- **Init starts no resident agent or tmux inside the container** (2026-10-31). The
  interactive worker runs in the console's tmux (`akao open`), where user and controller
  can see the workers together. The former in-container `claude` was unused and unwatched;
  its tmux also exited 127 when an image shadowed system libtinfo
  (rocm/sgl-dev:v0.5.23-rocm724-mi35x-20261031). Headless print-mode delegations remain
  separate requests, not resident agents.
- **An NVIDIA box gets the same worker** (2026-10-13; fully set up 10-24, for the GB300
  trays): only the `docker run` skeleton differs, `--gpus all` and the flags of a hand-run
  GB300 container (known to work there), plus the host network; mounts, setup steps and oaka
  are the same.  Why: agents and plans should not care which vendor a box has.
- **Init is idempotent**: every step checks what exists and reuses it.  Why: re-running init
  resumes a half-done worker, and refreshing one (a new clone, a new oaka) is just init again.
- **InferenceX is shared per box at `/<year>/nocopy/InferenceX` and normally refreshed
  to origin's latest `main` at init**, including mirror. Why: clone-once behavior left
  boxes silently running different benchmark clients. Uncommitted changes or local-only
  `main` commits prevent the refresh and produce a warning. `--keep-infx` preserves an
  existing checkout for other workers' ongoing measurements.

### Decisions on reaching boxes and moving files

- **tar over ssh, not rsync.**  Why: rsync is not installed on every box; tar and ssh are.
  Every write is owned `root:root`, as the (root) worker containers write.
- **Merge, never mirror**: nothing is ever deleted at the destination (no `--delete`).  Why:
  each box's `/<year>` is a subset of the console's superset; a delete would wipe the work of
  other boxes.
- **A copy keeps its source path** (`akao cp <src> <nick>:`, the normal form).  Why: every
  box's `/<year>` is rsync'd into one superset; a copy at another path nests inside another
  worker's dir there instead of merging with its original.
- **Host reads and writes use root when available: `sudo -n`, else a Docker helper.**
  Root containers and Docker-created bind sources leave `/<year>` and worker homes
  root-owned. A non-root login therefore uses passwordless sudo, then a Docker-group
  helper (GB300 trays, e21-13), otherwise its own permissions with explicit failures;
  commands never pause for a password. The helper mounts only `<host_home>`, at the same
  path. Why: login-owned writes failed once workers created root-owned paths
  (03-f3, ww45); Docker-group membership already grants root-equivalent access.
  `ubuntu:24.04` supplies a small, multi-arch image with GNU tar.
- **docker reaches the boxes through an `ssh` wrapper on PATH.**  Why: docker's `ssh://`
  contexts run plain `ssh` from PATH and cannot be given `-F`; with akao's own config
  directory docker would silently read `~/.ssh/config` (wrong login, unknown hosts), and a
  shell alias is invisible to it.
- **A host entry may be a login shell, which akao turns off for its own commands**
  (`RemoteCommand=none`, no tty; f19-11's exports `HOME=/root/akao` for the shared root
  account).  Why: ssh refuses a command alongside a `RemoteCommand`.  The commands then run
  with the account's own `HOME`, so remote scripts take every host path from `hosts.tsv`'s
  `host_home`, never `$HOME` or `~`.

### Decisions on local Cursor and remote agents

The shared contract lives in [CLAUDE.md, "Local and remote agents"](CLAUDE.md#local-and-remote-agents);
role skills keep only role-specific practice.

- **Location is not a permission boundary; one role is bound to it.** The personal
  Windows Cursor counterpart may initiate remote controller/worker work. Existing scoped
  grants travel with the task; transport grants nothing new and adds no approval gate.
  Why: relocating authorized work must not silently broaden or block it.
- **The helper (2026-12-10, the user's decision).** An agent on the user's laptop that
  serves agents here through a reverse-tunnelled port is a helper, a fourth role; it is
  not an engineer. Only that agent can be a helper. It answers to the user, follows the
  bridge manual and is sent jobs, not briefs. Why: the user: "an agent on my laptop
  offering service through a port here is not a engineer, but a helper"; engineers are
  console agents in a controller's team record, briefed and integrated by it.
- **A target and a conversation are explicit.** Headless SSH/docker print-mode work
  names host, container and cwd; continuity uses an exact session ID with `--resume`.
  It does not substitute a same-host target or the latest conversation, and never writes
  concurrently with an interactive agent to the same conversation. Why: shared hosts
  and user-owned tmux windows do not imply shared task ownership.
- **Callbacks are natural-language jobs, not folder uploads.** They preserve multiple
  files/destinations and origin host/container/task/session. A headless caller awaited by
  its own local servicing conversation yields after posting the job, then is resumed
  after local completion. Why: waiting in both directions deadlocks; a live pipe is not
  an active agent, and a pending job or timeout is not a successful result.
- **One bridge, one standalone callback client.** The sibling
  `nocopy/cursor_with_remote_agent/SKILL.md` and `scripts/cwra.py` unify outbound requests
  and serving. Its `scripts/local_agent.py` is distributed as this repo's
  `utils/local_agent.py`, still delivered with committed skills by `akao init`, never by
  refreshing measuring workers. Why: workers need only Python 3.10+ and the stdlib, not
  the local bridge installation; deployment and artifact rules stay unchanged.

## Worker-side plan generator and script compiler: `oaka`

`oaka` runs inside a worker, driven by its agent or by hand. It extracts deterministic
execution from the former `sglang-dev` skill (now `skills/worker`, which covers the
remaining judgment): an agent or human writes a plan; `oaka` compiles it into readable,
standalone scripts that run without `oaka`. This avoids rebuilding launch/benchmark
scripts per task and prevents silent drift in fixed criteria such as InferenceX policy.

Three parts of the work: **launching servers** (model + recipe, under a GPU/port
restriction), **clients** (accuracy and throughput, by fixed criteria), and **the
source/dependency stack** (swap sglang/aiter/triton revisions, clean caches, bisect).

Commands and plan/profile fields belong in [oaka/README.md](oaka/README.md), implementation
invariants in [DEVELOPMENT.md](DEVELOPMENT.md), and test procedures in [TEST.md](TEST.md).

### Decisions

- **Plan → scripts, and the scripts are the product.**  `run` only compiles and execs
  `run_all.sh`; it never interprets the plan itself.  Why: what oaka ran and what a human
  reruns must be the same thing, and a work directory must be rerunnable without oaka.
- **Draft, edit, run.**  `draft` guesses (an agent with more context passes hints), the
  human or agent edits, `check` names every missing or wrong field.  Why: keep the agent's
  flexibility where it helps and the determinism where it matters.
- **Client policy is not a plan knob.**  `fixed-seq` calls InferenceX's own client; the plan
  picks only ISL/OSL, concurrency, range ratio and repeats, and anything else goes through
  `off_spec`, which marks results `OFFSPEC`.  Why: in ww41 three scripts calling themselves
  "InferenceX methodology" used 4x vs 10x prompts per concurrency and range ratios 0.8 vs
  1.0; templates an agent cannot edit end that drift.
- **Every server starts on empty compile caches of its own** (Triton, XDG, the engine's),
  unless the plan or profile points them elsewhere. Why: InferenceX warms each point with
  one repeated prompt, leaving random-length requests to compile kernels during measurement.
  Its runners give each job empty `TRITON_CACHE_DIR`/`XDG_CACHE_HOME`. In ww42
  (1016 update_bench), a shared `SGLANG_CACHE_DIR` let TP1x2 reuse the preceding TP1's kernels
  and appear 26% faster at 8k/1k c4, invalidating the comparison. Cold caches are the common
  baseline; warm caches must be an explicit plan choice.
- **A fixed-seq point runs once by default, and its number is its first run** (`repeats` > 1
  keeps later runs in the results as raw data only; never an average or median).  Why (the
  user's norm, 10-23): run 1 is the window InferenceX publishes, one scored burst after its
  in-client warmup with a full prefill, the same workload on every box.  A later run is not
  one measurement across settings: with SGLang's prefix cache on it re-sends run 1's seeded
  prompts and skips their prefill (ww43 m12-33, MI355X: 23 of 30 points, 70000/300 3-4x), with
  it off it is a warmer compile (ww43 h13-17: 14-44% faster at conc 4).  Replaces the 10-22
  norm (repeats 2, report run 2), which that cache made incomparable.  A lockstep (TP1x2: two
  TP1 servers measured under each other's load) reports per point its slowest server's run 1
  (`results/lockstep_<name>/summary.csv`), not their sum or mean.
- **Profiles are named `<model>/<recipe>` (`<model>` alone = `<model>/base`), `<model>` being
  the model family as the user names it; the GPU arch is a multiple-choice field in the
  file, not part of the name.**  Recipes overlay one another (`extends`; `false` removes),
  and `profile save` writes a plan's tweaks as such an overlay.  Why: consolidating an
  experiment into a profile should be one command.
- **A profile is a file; its variants live in it** (user, 12-01). Layout, shape, trace and
  PD customizations use `[variant.<name>]`, served as `<recipe>:<name>`, composed with
  `from` and inherited by name through `extends`. Conflicting composed values require
  explicit resolution in the composing variant. Why: separate variants grew to 99
  gpt-oss files, copying a recipe's two-line delta into eight parallel files.
  Inheritance bypassed recipe-level changes: a v3 1M profile
  missed v3's FP8 switches. Legacy `<recipe>-<variant>` names still resolve for plans and
  briefs already on the boxes.
- **Profile inheritance stays inside the library; provenance is prose, not a dependency.**
  `extends` is the only reference a profile may make to another profile, and resolves
  inside the library; evidence and history belong in `#` comments.
  Why: boxes receive the library without the console's `ww*` directories.
  In ww41 an `origin = "/2026/ww41/..."` field pointed at nothing on h21-17; that field
  is now rejected.
- **The oaka library is the single home of server recipes.**  The sglang-dev skill's
  `profiles/*.sh` were converted into it (ww41) and are retired from the skill; recipe
  changes go into the library only.  Why: two stores of the same recipes drift.
- **Profiles declare GPU/ROCm targets; `oaka check` and standalone `server.sh` enforce them.**
  `arch` accepts (GPU arch, ROCm version) pairs and `*`; legacy arch strings still mean
  any ROCm version. Why: a ROCm 10.0 defect fixed in 10.1 can require different recipes
  for the same model, so a mismatched image must fail before serving. `.info/version`
  supplies ROCm's version: HIP reports its own (e.g. 7.15 on ROCm 10.0).
- **Plans own task resources; oaka owns the corresponding flags and environment.**
  Plans select GPUs, port and any model-path override. Profiles may supply model defaults
  and pin TP, which the GPU allocation must satisfy; neither profile nor plan arguments
  may bypass oaka's model/TP/port flags or visible-device variables. Ports are chosen in
  29900-30100 (excluding 30000) and locked for reproducible recompilation.
- **Ports are picked per plan, not claimed box-wide (ww43).**  The pick sees only the ports
  listening now, so workers sharing a box's network can pick the same one before either
  server starts; their briefs pin ports instead.  Why not a claim registry under `/<year>`:
  compile writes the lock last (a claim-then-lock race), stale claims cannot be told safely
  from live ones, and kept locks would exhaust the 200 ports.
- **Servers are stopped by identity, never by a bare PID or group ID (ww43).** The
  bootstrap records PID, start time, UID, session and group before engine startup, then
  waits for step registration. Teardown uses pidfds: TERM the leader; after 60 s, KILL
  surviving owned members, even if the leader died first; allow another 60 s for exit.
  Unverified cleanup fails the step (exit 1 unless a gate already failed) and retains
  caches for diagnosis. Why: the GPT-OSS serving review exposed PID/PGID reuse and
  unowned survivors in bare-PID/negative-PGID teardown. A late signal could reach someone
  else's process; a survivor could overlap the next install or measurement. The post-KILL
  allowance avoids rejecting good runs while a GPU process remains in D state during
  device release.
- **The stack is verified by where the module imports from and the tree's git HEAD**, not
  by `__version__` (setuptools_scm's string misleads across a fetch).  Every server script
  also prints `pip show` for the record.
- **Delivery, not deployment.**  The "deployment helper" role was dropped: a static (musl)
  binary (x86_64, and aarch64 for the GB300 trays) is built into the repo's `oaka/bin` by its
  post-commit hook, and `akao init` ships the one for the worker's arch into its clone.  Why: worker images vary in glibc; akao already
  ships the repo to every worker.
- **Environment checks are `doctor` subcommands**, not cargo tests. Why: checks must
  run wherever the deployed binary runs, even without a Rust toolchain. A worker
  checkout alone is not enough to run `cargo test`.
- **GSM8K through `sgl-eval`, never `sglang[test]`**, which pulls PyPI sglang over the
  image's.
- **Servers measured under each other's load are a `lockstep` of fixed-seq clients**
  (2026-10-19), each run of each point started on all of them together.  Why: clients ran
  in plan order, so a TP1x2 layout measured one idle-neighbour server at a time; two
  workers then built it two different ways around oaka (a patch, a hand-copied step).
- **GPU traces are a client kind, `trace`, with fixed capture policy** (2026-10-19).
  A live profiler-V2 probe checks assumptions; each point then gets a warm run
  and cache-flushed profiled passes, armed at 50%-85% completion. The original target
  was one clean decode capture and 10 prefill steps; plans can select step counts,
  including decode-only capture. oaka owns `SGLANG_PROFILE_V2=1`, as it owns visible
  devices. Why: the ww42 practice (1014_prof_mi355, 3029-3032) required 500 copied driver
  lines per task, coupled to changing InferenceX internals and profiler rules; strict
  adherence to a profile also prevented workers setting the required env. The probe
  and `doctor` trace check turn incompatibility into an explicit stop.
  The warm run may be skipped only as an `off_spec` (`skip_warm = true`, 2026-11-30, pr53784
  0001): a 1M-token point's warm run took ~2 h of a hang hunt that needs only the captures; the
  results are named OFFSPEC because the point then has no number.

- **Suites name a benchmark matrix; drafts expand it into ordinary plans** (ww44,
  10-26). The user's "MI45x DPX standard full sweep" (TP1, TP1x2, TP2 on one physical GPU
  x 1k/1k, 8k/1k, 70k/300 x conc 4-64) had drifted as agents retyped it for each recipe
  and box. A suite fixes that matrix once in `suites/<name>.toml`;
  `oaka draft --suite <name>` expands it. The name distinguishes it from an ad-hoc
  sweep, a generic matrix, or a "hyper-profile": profiles define what is served; suites
  define what is measured. Each layout becomes a plan because layouts use GPUs differently
  and plans are already the checked, compiled, standalone rerun unit. Recipe differences
  (TP2 all-reduce, PD) belong in profile variants, not suite patches; legacy profile
  suffixes remain compatible.

### Decisions on the stack (milestone 2)

- **One stack per plan, from `stacks.toml` in the library.**  A container has one venv, so
  every server of a plan shares the stack and a plan names each package once
  (`[stack.<package>]`: tree, revision, clean policy).  `stacks.toml` says how to install
  a package (repo, recipe, module to verify, files the recipe edits, caches) and travels
  with the library like profiles.  Why: the recipe is the hard-won part (install_tree.sh's
  traps); the plan only says which tree and revision.
- **`clean` covers disposable caches; install mechanics belong in the recipe.** The
  first design put eggs and `easy-install.pth` lines under clean, but removing an egg
  without rebuilding breaks imports. Recipes therefore purge them during rebuilds.
  Tree globs remove only ignored paths containing no tracked files: `git clean -X` with
  a glob pathspec also deleted an unrelated ignored `build/`.
- **Recipes follow rocm.Dockerfile's architecture-specific builds.** Compile selects
  the plan GPUs' recipe; a missing arch key means unsupported (Triton's only source
  recipe is gfx1250). `stack.sh` also checks `GPU_ARCH_LIST`. Why: AITER flags and Triton
  sources differ by arch; the wrong recipe can silently build the wrong package.
  `stacks.toml` records deliberate deviations: AITER JIT-builds the same kernels instead
  of spending hours prebuilding on each bisect step, and image patches tied to one AITER
  commit are not reapplied to arbitrary revisions. Install order follows dependencies:
  Triton, AITER, SGLang.
- **A package the image puts on PYTHONPATH gets the tree first on the servers'
  PYTHONPATH** (`pythonpath` in stacks.toml).  Why: `/etc/bash.bashrc` exports
  `/sgl-workspace/aiter`, which beats any install for everything started from a shell;
  the verify imports with the servers' PYTHONPATH, so a shadowed install fails loudly.
- **A tree's files are never reset before an install.**  install_tree.sh's blanket
  `git checkout -- .` destroys a user's patch silently; now a modified tracked file blocks a
  checkout, and only the files the recipe itself edits (`restore`) are put back after it.
- **Revisions are never fetched**: an unknown revision fails with a hint.  Why:
  determinism, and no network surprise in the middle of a bisect.
- **The stack never changes under a running server** (`stack.sh` refuses).  Why: the server
  imports lazily and JIT-builds from the venv being replaced.
- **A-B-A is a plan run once per revision** (`commits = [A, B, A]`, `clean = never`), and a
  failed step does not stop the run.  Why: a cache that survived the swap shows up only as
  A2 not returning to A1, and losing A2 because B failed its gate defeats the point.
- **Bisect verdicts come only from the plan's gates** (gsm8k `min_score`, fixed-seq
  `min_output_tok_s`); other failures are skips. Every commit's numbers are recorded,
  not just its verdict (ww40: a bimodal column supports a single-step regression);
  failure to record them stops the bisect. Installing the bad endpoint first proves
  the recipe works. Reinstalling after `git bisect reset` realigns editable Python and
  built kernels; interruption leaves that recovery to the caller.

### Decisions on artifact roots, engines and mirror (ww42)

- **One artifact root per agent, pinned where the agent lives.**  A worker's root is chosen
  at `akao init` and pinned into its container (`$AKAO_ARTIFACT_ROOT`, working directory);
  the console's variable is the controller's own and never feeds a worker's.  Why: the root
  was re-derived from *today's* week everywhere, so a worker used across a week boundary had
  two candidate roots, and the derived ISO week did not even match the user's own week label
  (ww41 vs ww42 on 2026-10-09).  An existing container's root wins over a derived one; one
  from another year is refused (it mounts only its own `/<year>`).
- **A named controller keeps its own record (ww48).** Its root is
  `/<year>/<week>/controller/<name>`; unnamed controllers retain the weekly shared root,
  and `$AKAO_ARTIFACT_ROOT` overrides both. Why: two controllers repeatedly collided on
  record numbers 133, 150, 151, 160 and 161 in one night, despite choosing numbers
  immediately before writing. Per-controller directories remove that race while keeping
  records together in the journal and searchable with `controller/{,*/}`. Names are plain
  path components, not all digits, to distinguish them from record numbers.
- **An artifact root is sorted by kind (ww44).** Task directories hold readable artifacts
  (`.md`, `.html`, `.sh`, `.py`, `.patch`, `.toml`, `.log`, `.err`, `.txt`, oaka `.csv`/`.json`
  results, and `.trace.json.gz` GPU traces as logs); checkouts use
  `<root>/repos/<repo>/<purpose>`, kept binaries use `<root>/bin/<name>/...`, and other
  material uses `<root>/misc/`. Why: akao-amd/script-journal keeps task directories;
  clones, worktrees and built kernels made those directories impractical to retain.
  **Checkouts are per purpose, not one per repo** (10-31): one checkout cannot hold two
  revisions or move while serving. The former branch-only rule forced three extra
  worktrees into `misc/` (fix_e21, 10-30). The replacement follows the user's
  `/sgl-workspace/sglang/debug1` pattern under the artifact root, with serials for name
  collisions. `oaka draft --stack` uses `<root>/repos/<pkg>/<task>` (before ww44,
  `/root/trees/<pkg>-<task>`). Per-container roots avoid the cross-worker collisions
  previously seen under `/<year>/nocopy`.
- **Servers' compile caches go to `<root>/misc/`** (11-01), mirroring the plan directory's
  path; before that they used `logs/cache_<name>/`. Starts still empty them, and verified
  teardown deletes them unless `keep_caches = true`. Why: caches polluted journal task
  directories during runs and survived killed steps (650 MB in one mono_e21 bracket).
  B4 scans also required manual copies from running servers. `misc/` fits disposable
  intermediates; `bin/` is for binaries intentionally retained or handed over.
- **Init validates an existing container before touching the host.** Why: adopting its
  root later left unused host directories; rerunning a mirror must not deliver an image-B
  brief into an image-A container.
- **oaka serves with SGLang, vllm or ATOM; the profile says which (`engine`).**  Only the
  command, the spelling of oaka's model/tp/port flags and the readiness signal differ;
  overlays, targets, plans, clients and teardown stay engine-neutral.  Readiness for vllm and
  ATOM is `GET /health`, as InferenceX waits; SGLang keeps its log line (after warmup).
  Why: a mirrored InferenceX image may have no SGLang at all, and its recipe is the thing
  being studied.
- **Prefill-decode disaggregation is a profile shape, not a plan shape (ww43).**  A `[pd]`
  profile turns one plan server into SGLang prefill and decode servers plus a router on the
  server's port; the plan still names one server and its GPUs, and its clients reach it
  through the router unchanged.  Why: a PD deployment is a recipe (counts, transfer backend,
  per-role flags) that should be saved and compared like any other, and keeping it one plan
  server leaves clients, lockstep, stacks and gates untouched.  Each prefill and decode server
  is its own script and process (`server_<name>.prefill0.sh`, ...), so readiness and the
  TERM-then-group-KILL teardown are the ones every server already has; the router starts
  after them and is ready when a one-token generation goes through it (its `/health` can
  answer before its servers are registered).
- **A mirror is a worker plus a brief, not an automatic translation.**  `akao mirror` reads
  one InferenceX entry at a git revision (retired entries stay reachable), refuses what one
  container cannot hold (multinode, non-AMD runners, frameworks without an engine, a box with
  another GPU arch, a same-named container with another image) before touching the box, and
  ships the entry and its recipe files with a MIRROR.md that labels what oaka cannot
  reproduce (chat-templated prompts, client flags, data parallelism, per-point overrides,
  setup scripts).  The worker agent writes the profile.  Why: InferenceX recipes come in two
  eras (bash scripts, srt YAML with zip overrides and setup scripts); translating them is
  judgment, and a number oaka's client cannot measure the same way must be labelled, not
  silently compared with the dashboard.

- **A mirror can start from the dashboard (`--dashboard`) rather than a revision.** The
  public API supplies the curve's latest run, actual image, InferenceX commit and stored
  server logs; GitHub supplies the commit as a tarball. Why: reproducing a visible point
  requires its measured provenance. A retired entry's revision is otherwise guesswork,
  PR commits may be absent from main clones, config images may differ from actual images,
  and only logs establish the served arguments. One mirror represents one run: a curve
  may combine sequences' latest runs, but one container has one image.

## Decisions on the repo as the control plane (ww42)

- **The skills and the agents' orientation live in this repo and are read in place from a
  checkout (`$AKAO_REPO_ROOT`), not copied under `/<year>`.**  Why: they change with the
  tools, need the same review and history, and a copy is one more thing to drift.  The
  orientation is the repo's own `CLAUDE.md` (no `year/` layer, no `/<year>/CLAUDE.md`):
  the control plane is not split between the repo and `/<year>`.  A worker starts outside
  the repo, so the controller's first message names `$AKAO_REPO_ROOT/CLAUDE.md`;
  `AGENTS.md` is a symlink to it, identical by construction.
- **Every worker gets its own clone of the repo, shipped as a git bundle.**  Why: workers
  are developers too (a bug found in a task is fixed where it is found), one clone per
  worker means no two edit the same checkout, the console's commits are often unpushed and
  boxes may have no network, and a fetch into `console/*` never moves a worker's own work.
- **A worker's default handoff is a patch in its task directory, reviewed and applied by
  the controller with `git am`.** Why: review precedes delivery, the patch stays with task
  evidence, and offline boxes can participate. Direct publication is also supported when
  the user requests it (2026-10-16: doc/profile changes without a controller round trip;
  workers already had `GH_TOKEN` for fork pushes). A direct-main handoff is rebased and
  fast-forward-only, with no unbuilt or untested Rust; the controller then pulls instead
  of applying the patch. An explicit PR request selects the PR workflow, not direct main.
- **oaka's library is the repo's `oaka/` directory** (`profiles/`, `stacks.toml` tracked;
  `bin/` git-ignored, built by the hook).  Why: a saved profile is then a change in the
  saving worker's clone and travels like any fix (commit, patch, `git am`), with review and
  history; the old box libraries had no way back and were silently overwritten by init.
  oaka falls back to `/<year>/oaka` only in a container without its clone.
- **akao's state lives in the console's checkout, `.state/` (git-ignored), by default**
  (2026-11-11; `AKAO_CONFIG_ROOT` still overrides it).  Why: the state (hosts, ssh config and
  keys, the home template) belongs to the console as the checkout does, one default path
  means no variable to forget in a tmux window or a non-login shell (the `ssh` wrapper falls
  back to the same path), and `/<year>/nocopy` is year-scoped work space, not configuration.
  The keys sit in a git work tree: `/.state/` is ignored, and init ships commits only.
- **Credentials from the environment or private runtime token-only files, never
  recorded literals.** A bridge handoff delivers a token-only file and an `auth.env`
  script setting its `SRA_TOKEN_FILE` path into each exact recipient container;
  an environment script is not itself a bearer token. Configs hold command/session
  placeholders, not credentials. Why: private paths need not be shared between
  controller/worker containers. A GitHub token once entered in a command was saved as
  plain text in `.claude/settings.local.json`; `.claude/` is now git-ignored.

## Decisions on roles (ww50)

- **Three roles: controller, worker, engineer** (user, 2026-12-09).  The controller always
  coordinates; workers and engineers are subordinates of the controller that briefed them.
  Why: from ww48 to ww50, ten team briefs had a controller coordinating two to five console
  agents (Claude and Codex), each in its own tmux window, as "developers" and "reviewers".
  The briefs repeated the same structure (owner per assignment, review ring, requests and
  results, board, check-in clock, pings, rules), but no skill defined it. Engineer replaces
  developer and reviewer: the same agent often does both.
- **Roles are not named by location.** "Local" and "remote" mean different things from
  different points of view: the Cursor bridge calls a console controller a remote agent;
  the user's laptop helper serves controllers over a reverse tunnel; controllers also run
  in containers. A worker is defined by GPU and task deployment, not by where it runs.
  The helper is the one role defined by place: the laptop, behind a port.
- **No new word for the coordinator.** "Controller" already appears in tools, paths,
  environment variables and hundreds of records. Renaming would break the archive's
  continuity, and a made-up word means nothing to a fresh agent.
- **A role grants nothing beyond its skill's defaults.** ww50 teams gave engineers their own
  containers and GPUs through a team helper script, while earlier teams had none. Access
  follows the brief's explicit grants.
- **One tmux session per team, apart from the user's session.** Why: the user's session
  stays for the agents the user talks to; subordinates avoid synchronized input and
  accidental typing, and a team retires as one session.

## Decisions on knowledge (ww50)

- **A curated ledger beside the archive** (user, 2026-12-07..09): `2026/ledger/` in the
  journal holds claims with scope, status, evidence and supersession, plus the user's
  decisions in their words; `/<year>` stays the archive, read as cold evidence. Why: agents
  over-weighted old artifacts and spent tokens rediscovering context. A grep for one model
  name returned ~350 KB of matching lines in ww43-50, while hand-written summaries already
  carried the current state in a few KB; supersession existed but was hard to retrieve.
- **Instruction-level reading lists, built by the controller without approval; daily digest.**
  Why: the user wants explicit context without new approval gates. Mount-level isolation is
  possible later (akao mounts the whole `/<year>` and the Docker socket) if read logs show leaks.
- **Git-hosted pages in the journal, no database or wiki server.** Why: files work offline on
  every host and container, agents edit Markdown natively, git diffs are the user's review
  surface, and pages render on GitHub. A database is the likely next step only for structured
  benchmark results, on measured need. Similarity search ranks by likeness, not authority.
- **One route to the laptop: git.** Controllers commit only under `2026/ledger/` in a sparse
  clone at `/root/script-journal` (user's choice) and push daily; the laptop pulls before a
  bump. Why: rsync and git delivering the same files would conflict; disjoint paths rebase cleanly.
- **Self-contained `.html` reports are journal artifacts** (12-10, user: "augment akao-workflow so that html can be
  checked in"). Why: per-kernel tables and charts read better in a browser than in Markdown. One file with inline
  CSS/SVG and no fetched scripts, fonts or images keeps it readable offline, reviewable as text and safe to share;
  the journal's `.gitignore` tracks `*.html` from script-journal's commit of the same day.
- **The journal excludes `repos/`, `bin/` and `misc/`** (script-journal b640ff0, 1750a63). The
  controller named `misc` in ww49 is kept, so controllers must not be named `repos`, `bin` or `misc`.

## Open designs

- **Recover profiles saved before the library moved into the repo.** Old
  `/<year>/oaka/profiles` directories are not shipped back automatically. Recovery must
  retain those recipes in the repo before removing old copies: use `akao cp` to bring
  them back, then commit them. A proposed
  `akao lib pull <nick>` would identify missing profiles and their `extends` closure;
  it is worth implementing only if manual recovery proves substantial.
