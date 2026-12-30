# Accident stories

The incidents behind the rules in CLAUDE.md, the skills and the references. Rules state what to do and
keep a short tag (for example `(ww43)`) that points here; this file tells what happened. Read it on
demand: when a rule's reason matters, or before changing or dropping a rule.

One entry per incident: `### <tag>: <one-line title>`, then what happened, its cost, and the rules it
produced (with their file and section). Newest first within each section.

## Shared, controller and engineer (CLAUDE.md, skills/controller, skills/engineer)

<a id="modelos-codex-remote"></a>
### ww52 modelos_research R1: Codex engineers stalled on ssh and Docker

Codex engineers who needed the two GPU nodes or Docker saw hostname-resolution failures and
escalations. Their ww52 launch commands enabled network access and automatic approval review.
The initial transport failure's precise cause is unconfirmed. Compound calls (`set -e; helper …; cat …`)
were slow or refused by the automatic reviewer. The controller's ruling told the eval engineer to use
`docker --context default`, but the console has no Docker daemon: the "Docker 29.5" it had read was a
node's server seen through the console's current context, so the eval engineer stayed blocked.
Rule: controller launch, "Remote access and approvals".

WW52 modelos_new_manager (12-26): a Codex engineer's helper calls to one node failed with "Could not
resolve hostname" while calls to the other worked. The working node had a live ssh ControlMaster from
recent calls (ControlPersist 60 s), and the other's had expired. A persistent master per node did not stop it:
the root cause was that Codex sometimes ran the helper with a PATH lacking `~/.local/bin`, so Docker's ssh:// used
/usr/bin/ssh, which knows neither akao's host aliases nor its ControlMasters. Rule: the helper sets PATH itself.

<a id="yer-codex-62"></a>
### ww52 yer 010: Codex 6.2 sessions died

A Codex engineer on gpt-6.2-sol died three times in 45 minutes with
`invalid_encrypted_content`. A probe (yer 010) showed the 6.2 gateway URL alternating between two
backends, while 6.1 used one; other controllers' Codex sessions on clients 0.176 and 0.179 failed the
same way (yer 014), so not the client. Rule: controller "Engineers: your team", launch (gpt62sol only
while the probe names one deployment); user ruling 12-21. Recovery tool: `team.sh respawn`.
On 12-30 the URL still alternated (24:16 in 40 probes), and 4 of 37 runs of 4 consecutive probes
named one backend, so the rule's 4 probes became `probe_gateway.sh --stable` (12; user, 12-30).

<a id="yer-stale-key"></a>
### ww52 yer 004: a stale key in tmux

The controller checked only that `AMD_LLM_API_KEY` was *set* in the tmux server's environment; its
value was agent.sh's placeholder from `~/.bashrc`, so new engineer windows got 401s. The same
stale-environment failure happened in ww48 (096). Rules: controller "Engineers: your team" (windows
inherit the server's environment); `team.sh launch` compares the values (lengths only).

<a id="pr-renewer-pane"></a>
### ww52 pr_renewer 010: pings to another pane

A controller derived its own pane from a target-less `tmux display -p`, which answers with the pane
the user is viewing. For an hour the team's pings went to another controller. Rule: controller
"Engineers: your team" (your pane is `$TMUX_PANE`); pings now go to the team's inbox file.

<a id="modelos-context"></a>
### modelos_research: a multi-day team (context)

A research team run on ticks for days (12-16..19). Per the baseline, each rule in controller "Running
a team for days" cost GPU time once, and the kit rules in "Experiments" came from review findings and
lost GPU windows. Kits took 3–6 review rounds; their GPU windows lasted 1–15 minutes. The entries
below are the incidents the baseline names; it does not attribute every rule to one of them.

<a id="modelos-approvals"></a>
### modelos_research: hand-written approval lines

Four hand-written approval lines went wrong; one cost a GPU window. Rule: controller "Running a team
for days" (machine-read files are written by a validating helper).

<a id="modelos-inbox"></a>
### modelos_research: an inbox position skipped messages

A read position taken when writing notes, not from the lines shown, skipped two messages and lost a
45-minute GPU window. Rule: controller "Running a team for days" (`team.sh inbox` stores the
position from the lines it showed).

<a id="modelos-fixtures"></a>
### modelos_research: a scorer tested on synthetic fixtures

A predicate tested only on synthetic fixtures expected 1 operation per window; all 10,643 real
windows had 2. Rule: controller "Experiments" (rehearse on real output from the same build).

<a id="modelos-unpinned"></a>
### modelos_research: a kit ran unpinned code

A kit verified a path and then reopened or imported it, so the code that ran was not the pinned
code. Rule: controller "Experiments" (identify by content; check the bytes that execute).

<a id="modelos-profiler"></a>
### modelos_research: profiler overhead

`perf record` on a VM added 221% host cycles. Rule: controller "Experiments" (keep profiled
evidence apart from performance evidence).

<a id="aiter-review"></a>
### 12-07: an AITER maintainer's review

An AITER maintainer's review of our PRs produced the first three upstream rules: look for existing PRs
before writing a kernel, prefer extending an existing kernel, and add tests only for what nothing else
reaches. Rule: skills/upstream-pr.

<a id="ww50-team-briefs"></a>
### ww48–50: team briefs without a role

From ww48 to ww50, ten team briefs had a controller coordinating two to five console agents (Claude
and Codex), each in its own tmux window, as "developers" and "reviewers". The briefs repeated the
same structure (owner per assignment, review ring, requests and results, board, check-in clock,
pings, rules), but no skill defined it. Rules: CLAUDE.md "The roles" (engineer replaces developer and
reviewer) and skills/engineer.

<a id="ww50-engineer-gpus"></a>
### ww50: grants varied between teams

ww50 teams gave engineers their own containers and GPUs through a team helper script, while earlier
teams had none. Rule: CLAUDE.md "The roles" (a role grants nothing beyond its skill's defaults; access
follows the brief's explicit grants).

<a id="ww50-archive-grep"></a>
### ww43–50: grepping the archive for context

Agents over-weighted old artifacts and spent tokens rediscovering context. A grep for one model name
returned ~350 KB of matching lines in ww43–50, while hand-written summaries already carried the
current state in a few KB; supersession existed but was hard to retrieve. Rules: CLAUDE.md
"Knowledge" (the ledger, reading lists; never grep the archive broadly) and controller "The ledger".

<a id="ww49-misc-controller"></a>
### ww49: a controller named misc

A controller was named `misc` in ww49; the journal then excluded `repos/`, `bin/` and `misc/`
(script-journal b640ff0, 1750a63). That controller's records are kept. Rule: controller names must not be `repos`, `bin` or `misc` (akao rejects
them).

<a id="ww48-record-collisions"></a>
### ww48: controllers collided on record numbers

Two controllers sharing the weekly root collided on record numbers 133, 150, 151, 160 and 161 in one
night, despite choosing numbers immediately before writing. Rules: CLAUDE.md "Where you are" (a
named controller has its own root); `akao record` takes numbers under a lock.

<a id="ww49-pinned-model"></a>
### ww49: a pinned model name failed

A launch that pinned a model name failed at the gateway (opt_weekend 013). Rule: controller
"Engineers: your team" (use the default model unless the user names one).

<a id="ww43-hidden-results"></a>
### ww43: hidden results

Another config root (`AKAO_CONFIG_ROOT`) or host home, used to vary worker settings, hid 11.7 GB of
results. Rule: controller "Boxes and workers" (one state, one host home).

<a id="ww43-vendor-suite"></a>
### ww43: a vendor suite wedged a box

A vendor test suite run on shared GPUs wedged h21-5. Rule: controller "Briefs" (held resources and
exclusions).

<a id="ww43-brief-reviews"></a>
### ww43: brief reviews caught dead paths

Reviews of experiment briefs caught dead measurement paths and incorrect ratio rules. Rule: controller
"Briefs" (review experiment and risky-change briefs first).

<a id="ww43-box-spread"></a>
### ww43: box-to-box spread

A0 and B0 silicon differed, and even two B0 boxes differed by ~40%. Rules: controller "Experiments"
(choose the box first) and "Briefs" (silicon stepping).

<a id="ww43-restarts"></a>
### ww43: a study restarted twice

The arms and profiles to be filed or shipped changed after a study had started; it restarted twice.
Rule: controller "Experiments" (ask which arms and profiles will be filed first).

<a id="drift"></a>
### Drift within a box

Spreads of ~1% appear on one device within an hour. Rule: controller "Experiments" (a drift
control; a small effect must exceed A-to-A drift).

<a id="core-dump"></a>
### A core dump filled a disk

A 107 GB core dump filled a disk. Rule: controller "Briefs" (core dumps excluded, `ulimit -c 0`).

WW52 (modelos_new_manager, 12-26): a GPU memory fault wrote a 168 MB GPU core file into a container's `/tmp`.
The brief said `ulimit -c 0`, but the lane shell's default was unlimited, and ROCr's GPU core dump has its own switch.
Rule: set `HSA_DISABLE_COREDUMP_ON_EXCEPTION=1` as well, in the launcher rather than in each command.

<a id="token-in-settings"></a>
### A token saved in settings.local.json

A GitHub token typed in an approved command was saved verbatim by Claude Code in
`.claude/settings.local.json`. `.claude/` is now git-ignored. Rule: CLAUDE.md "Credentials".

<a id="own-goal-reviews"></a>
### Reviews that confirmed only our goal

Our own reviews of upstream PRs checked only our goal (one model, one arch); maintainers then found
bugs in other models and modes. Rule: skills/upstream-pr (review from the project's perspective;
blast radius) and engineer "Reviews".

The ww49 eager-server hangs and 20–53-minute monitoring delays behind controller "Stability first"
are told once, in [Worker and references](#ww49-stability-reporting) and
[monitoring delays](#ww49-monitoring-delays).

## Worker and references (skills/worker, README, oaka/README, DEVELOPMENT, TEST)

<a id="ww49-stability-reporting"></a>
### ww49: Eager-server hangs were obscured in reports

On December 1, 2026, three eager-server hangs were obscured in reporting. The user
required usability, correctness and performance to be judged in that order. The
baseline controller rule records the three hangs; it does not quantify their GPU
cost. Calling a failure diagnostic-only did not establish whether production
configuration was implicated.

Rules: `skills/worker/SKILL.md: Usability, then correctness, then performance` keeps
STABILITY in the first line, the server trees/SHAs, mode, shape, time and last log
line, production-configuration involvement, and the run needed to implicate or clear
it. The controller's stability-first rule covers the corresponding user update.

<a id="ww49-monitoring-delays"></a>
### ww49: Completion-only monitoring delayed intervention

Missed window and liveness checks delayed hangs, results and reviews by 20–53
minutes in ww49. Output files alone did not show whether a worker was active or
would wake up. The baseline does not assign each delay to a particular job.

Rules: `skills/worker/SKILL.md: Never wait blind` requires bounded checks that stop
on success, failure or stall, or a completion wake-up; no turn ends with unwatched
running work. Stalls are stability events and results are written immediately.
The controller checks a stalled worker after ten minutes.

<a id="ww49-stale-watcher"></a>
### ww49: A watcher followed the previous server's log

A watcher followed an old log after one job finished and the next started, and
killed the next healthy server. The worker rule retains the finished-job-then-next-job
test. The baseline gives ww49 as the incident tag, without a task path or elapsed cost.

Rule: `skills/worker/SKILL.md: Never wait blind` maps each live server's PID/port to
its current output at every check and tests that transition before trusting a watcher.

<a id="1130-long-warm-run"></a>
### 11-30: A long-context hang investigation spent two hours warming up

The November 30, 2026, 1M-token investigation recorded a warm run taking about two
hours before the captures needed for the hang investigation. Baseline SPEC (6bba593) identifies the
historical run as `pr53784 0001`; that locator is retained as provenance, not a grant
to open another archive directory.

Rules: `oaka/README.md: GPU traces` and `skills/worker/profiling.md: Use a trace client`
allow only the explicit `off_spec = { skip_warm = true }` exception. Probe, flushing
and capture policy still apply; artifacts are OFFSPEC and provide no throughput number.

<a id="ww45-root-owned-writes"></a>
### ww45: Login-owned writes failed against worker-created paths

On 03-f3, host writes failed after workers created root-owned paths. GB300 trays
and e21-13 supplied Docker-group access rather than passwordless sudo; the baseline
records no elapsed cost. Rules: `README.md: akao init` and `DEVELOPMENT.md: akao
design invariants` use noninteractive root/sudo/Docker-helper escalation, mount
only host_home in the helper, and fall back to the login's permissions with clear failures.

<a id="1101-journal-caches"></a>
### 11-01: Compile caches polluted journal records

Compile caches stored with task evidence polluted records and could survive killed
steps. The November 1 change placed them in misc, mirroring each plan path; the
baseline SPEC gives no size or elapsed cleanup cost. Rule: `oaka/README.md: Generated
scripts` and `DEVELOPMENT.md: Server ownership and caches` retain empty startup
caches and removal only after verified teardown, unless keep_caches is requested.

<a id="1031-resident-agent"></a>
### 10-31: An in-container agent was unwatched and tmux failed to start

The former resident Claude agent was unused and unwatched. Its tmux also exited
127 when `rocm/sgl-dev:v0.5.23-rocm724-mi35x-20261031` shadowed system libtinfo.
Rule: `README.md: akao init` starts no
resident agent; interactive workers run in console tmux and headless requests
remain separate conversations.

<a id="1026-suite-drift"></a>
### 10-26: Retyped benchmark matrices drifted across recipes and boxes

The user's standard sweep (TP1, TP1x2, TP2 on one physical GPU; 1k/1k, 8k/1k,
70k/300; concurrency 4–64) drifted as agents retyped it. The baseline records no
measured rework time. Rule: `oaka/README.md: Suites` fixes the matrix in a named
suite and expands one ordinary plan per layout; recipe differences live in variants.

<a id="ww43-first-run"></a>
### ww43: Later repeats measured cached or warmer work

The October 22 norm reported run 2. On m12-33 (MI355X), prefix caching skipped
prefill in 23 of 30 points; 70000/300 points were 3–4× faster. With prefix caching
off, h13-17 still ran 14–44% faster at concurrency 4 through warmer compilation.
The user replaced that norm on October 23, 2026. These are historical observations
from baseline SPEC (6bba593).

Rules: `skills/worker/SKILL.md: Servers, benchmarks, other revisions, A-B-A, bisect`
and `oaka/README.md: Fixed-sequence throughput` report the first run; later repeats
are raw data, never substitute means or medians. Check run 1 for cached prefill.
Lockstep reports the slowest server's first run.

<a id="ww43-secret-snapshot"></a>
### ww43: A reused environment snapshotter exposed five secrets

A copied snapshot script saved five inherited secrets in `server_envs/` across
three boxes. The worker skill names the possible variables: GH_TOKEN,
AMD_LLM_API_KEY, ANTHROPIC_API_KEY, ANTHROPIC_CUSTOM_HEADERS and
CLAUDE_CODE_MESSAGING_TOKEN. The baseline records exposure scope, without a
measured remediation time. No secret values belong in this story.

Rule: `skills/worker/SKILL.md: Artifacts` prohibits whole environment dumps, uses
an allowlist of relevant server variables, checks copied scripts, masks exposed
values where the worker may write, and reports locations it cannot edit. Shared
credential rules remain in CLAUDE.md.

<a id="ww43-cpu-only-traces"></a>
### ww43: Profiler output contained no GPU kernels

Runs 1042/1043 exposed CPU-only traces on Torch 2.12 / ROCm 10.1. The required
SGLang fix is sgl-project/sglang#44292: child processes inherit
`ROCPROFILER_REGISTER_LIBRARY`. A trace
file's existence did not establish that GPU work was captured.

Rules: `skills/worker/profiling.md: Profiler V2` and `oaka/README.md: GPU traces`
require a live profiler/GPU-kernel probe before any benchmark run; incompatible
behavior stops the client with exit 1. Version and fix requirements remain in
the reference rather than being hidden in this story.

<a id="ww43-cuda-span-counts"></a>
### ww43: One CUDA prefill step had 37 GPU spans

GB300 gpt-oss 8k prefill produced 37 GPU spans for one step in
`1024_trace_tp2/0001`. Counting GPU annotations as steps therefore overstated
capture completeness. The baseline gives ww43 and the run locator, with no
elapsed cost; the locator is not permission to read that archive path.

Rule: `skills/worker/profiling.md: Verify every trace` counts CPU
`user_annotation` step spans, independently spot-checks files, and forbids halving
a plain grep count. GPU spans remain one per step on ROCm but can split on CUDA.

<a id="ww43-unsafe-teardown"></a>
### ww43: Serving review exposed unsafe PID and process-group cleanup

The GPT-OSS serving review found PID/PGID reuse and unowned-survivor risks in
bare-PID/negative-PGID teardown. A late signal could hit another user's process;
survivors could overlap the next install or measurement. Baseline SPEC (6bba593) records review
findings, not evidence that those harms occurred. Rules: `oaka/README.md: Generated
scripts` and `DEVELOPMENT.md: Server ownership and caches` keep identity validation,
pidfds, owned-child cleanup, bounded grace and failure on unverified cleanup.

<a id="1019-idle-neighbour"></a>
### 10-19: Sequential clients missed concurrent server load

A TP1x2 layout measured one idle-neighbour server at a time. Two workers implemented
concurrent measurement differently around oaka, one with a patch and one with a
hand-copied step. Rule:
`oaka/README.md: Lockstep clients` starts each point/repeat together and reports the
slowest server's first run.

<a id="ww42-stack-smoke"></a>
### ww42: Stack smoke validated only the tested package and architecture

Historical smoke covered SGLang and AITER on gfx950. Triton's gfx950 trial was
manually keyed; it did not validate the shipped gfx1250-only source recipe on
gfx950. Baseline TEST.md (6bba593) retained no individual timing or throughput values.

Rule: `TEST.md: Stack smoke` keeps the disposable-container procedure and pass
checks. Historical results do not validate the current build; the shipped Triton
source recipe remains gfx1250-only.

<a id="ww42-trace-drivers"></a>
### ww42: Copied trace drivers coupled tasks to changing profiler internals

The `1014_prof_mi355` / `3029–3032` practice required about 500 copied driver lines
per task, coupled to changing InferenceX interfaces and profiler rules. Strict
profile adherence also blocked setting the required profiler environment. Rule:
`oaka/README.md: GPU traces` centralizes the client and live probe; oaka owns
SGLANG_PROFILE_V2, capture policy and the explicit incompatible-revision stop.

<a id="ww42-shared-compile-caches"></a>
### ww42: Layouts reused earlier kernels through shared caches

Shared compile caches let later layouts reuse earlier kernels, confounding
comparisons; random-length requests could still compile during measurement after
repeated-prompt warmup. Rule:
`oaka/README.md: Generated scripts` starts each server with empty private caches;
shared warm-cache reuse requires a plan/profile override.

<a id="1009-root-drift"></a>
### 10-09: Re-derived week roots disagreed with an existing worker

Roots re-derived from the current week gave a worker used across the boundary two
candidate roots; the derived ISO week also disagreed with the user's label
(ww41 versus ww42 on October 9, 2026). Rules:
`README.md: State` and `DEVELOPMENT.md: Runtime state` pin each worker's existing
root independently of the controller's variable and reject incompatible mounted years.

<a id="ww41-client-policy-drift"></a>
### ww41: Three InferenceX-labelled scripts used different client policies

Three scripts claiming InferenceX methodology used 4× versus 10× prompts per
concurrency and range ratios 0.8 versus 1.0. The baseline does not quantify their
throughput discrepancy. Rule: `oaka/README.md: Fixed-sequence throughput` and
`skills/worker/SKILL.md: Servers, benchmarks, other revisions, A-B-A, bisect` keep
the client's policy fixed and label explicit deviations OFFSPEC.

<a id="ww41-profile-provenance"></a>
### ww41: A profile's provenance path did not exist on another box

An `origin = "/2026/ww41/..."` field pointed at nothing on h21-17 because the library
was delivered without the console archive.
Rule: `oaka/README.md: Profiles` allows only library-internal extends references;
sources and history stay in comments, and origin fields are rejected.

<a id="image-entrypoint"></a>
### image-entrypoint: vllm interpreted sleep as a model and removed the worker

The image's vllm serve entrypoint interpreted sleep as a model, exited, and let
--rm remove the container. SPEC retains no date or elapsed cost. Rule:
`DEVELOPMENT.md: init.rs — worker setup` overrides the entrypoint with sleep infinity
and uses --init to reap orphans; actual work runs through exec.

<a id="infx-client-drift"></a>
### infx-client: Clone-once setup left different benchmark clients on boxes

Clone-once behavior silently left boxes running different InferenceX clients.
Rule: `README.md: akao init`
normally refreshes the shared checkout while preserving uncommitted/local-main work;
keep-infx verifies an existing checkout without changing another worker's measurement.

<a id="stack-install-state"></a>
### stack-install: Cleaning an egg without rebuilding broke imports

The first design treated eggs and easy-install.pth lines as disposable clean
state. Removing an egg without rebuilding broke imports. The baseline gives no
date or measured cost. Rule: `oaka/README.md: Package recipes` rebuilds installation
state inside install mechanics; clean covers disposable caches.

<a id="stack-clean-glob"></a>
### stack-clean: A glob pathspec removed an unrelated ignored build directory

Using git clean -X with a glob pathspec also removed an unrelated ignored build
directory. Rule:
`DEVELOPMENT.md: Traces, stacks and test isolation` bounds cache globs and deletes
only ignored tree paths containing no tracked file.

<a id="stack-blanket-reset"></a>
### stack-reset: The former install reset could silently erase a user patch

install_tree.sh used a blanket git checkout -- . before installation. That
operation removes user patches; SPEC gives no particular lost patch or elapsed
cost. Rule: `DEVELOPMENT.md: Traces, stacks and test isolation` prohibits resetting
tree files, blocks revision checkout over modified tracked files, and restores
only recipe-declared edits.

<a id="init-late-validation"></a>
### init-validation: Late root adoption left unused host directories

Adopting an existing container's root after host writes left unused directories.
An image-B mirror brief could also be delivered into an image-A container. The
baseline states the validation defect without a run locator or cost. Rule:
`README.md: akao init` validates existing image/root/mount compatibility before
host-side changes.

<a id="profile-library-delivery"></a>
### profile-library: External libraries had no handoff and init overwrote recipes

Old box-local libraries had no route back to the controller and could be silently
overwritten by init. The sglang-dev skill's profiles/*.sh were converted into the
library in ww41; those skill-local recipes were retired. The baseline gives no
count of lost recipes. Rules:
`oaka/README.md: Profiles` keeps recipes in the worker's versioned clone for normal
commit/patch handoff; `DEVELOPMENT.md: Backlog` retains recovery before deleting
legacy copies.

<a id="ww40-bisect-measurements"></a>
### ww40: A bimodal column supported a single-step regression

A bimodal measurement column supported identifying a single-step regression in
ww40. SPEC does not retain the values, run locator or elapsed cost. Rule:
`oaka/README.md: Bisect` records each commit's measurements as well as verdicts,
stops if recording fails, and uses gates rather than infrastructure failures.

<a id="aiter-prebuild"></a>
### aiter-prebuild: Prebuilding kernels made each revision install expensive

Baseline SPEC (6bba593) records that prebuilding AITER kernels could spend hours on each bisect step.
The recipe deliberately JIT-builds the same kernels instead and does not reapply
image patches tied to one commit to arbitrary revisions. No precise installation
timing or dated run is retained. Rule: `oaka/README.md: Package recipes` keeps those
deliberate deviations and architecture-specific dependency order in the recipe.

<a id="req15-midrun-debugger"></a>
### REQ_15: A run hung after debugger attachment

REQ_15 hung after py-spy or a debugger was attached mid-run.
Rule: `skills/worker/SKILL.md: Never wait blind` prohibits mid-run attachment;
diagnose from logs or after the server stops.

<a id="profiler-v1-overwrite"></a>
### profiler-v1: Stage classification could overwrite a prefill trace

V1's by-stage profiler ignored `profile_stages`. A prefill inside a decode capture
could make it write under the prefill name, overwriting that trace. The baseline
profiling procedure checked SGLang source at d1357bf87b; it retains no date or
quantified loss for this failure.

Rules: `skills/worker/profiling.md: Profiler V2` and `oaka/README.md: GPU traces`
require SGLANG_PROFILE_V2=1 and a live check of stage behavior and GPU kernels.
Capture counts, options, timing, retries and failure exits stay in those references.

<a id="claude-add-dir-trust"></a>
### claude-add-dir: Directory trust prompts repeated during worker launch

Claude Code 2.1.327 repeatedly showed "Adding a new directory" with `--add-dir`.

Rule: `README.md: akao open` documents the best-effort update to
`projects[<clone>].hasTrustDialogAccepted`, preserving other keys. The controller
still handles task-folder trust and the first message under window ownership rules.

<a id="runtime-group-term"></a>
### runtime-group-term: Group TERM looked like a scheduler crash

Historical runtime failures included group TERM: it reached SGLang's scheduler
before the leader and appeared as a crash. The baseline developer guide records
the failure class without a run locator, date or elapsed cost.

Rules: `DEVELOPMENT.md: Server ownership and caches` sends TERM only to the
validated leader, then KILL to surviving owned members after 60 seconds, including
children whose leader died, with another 60 seconds for driver cleanup. Runtime
stand-ins test generated Bash as required in `Runtime test lessons`.

<a id="runtime-ctrl-c-tee"></a>
### runtime-ctrl-c-tee: Ctrl-C and the logging pipe broke cleanup

The developer guide lists Ctrl-C/tee among prior runtime failures and identifies
SIGPIPE during cleanup as the failure the logging rule prevents. It records no
particular run, date or elapsed cost.

Rules: `DEVELOPMENT.md: Server ownership and caches` keeps tee ignoring INT;
`Runtime test lessons` requires generated-script tests and an interrupt test in
a process group with default SIGINT.

<a id="runtime-stale-summary"></a>
### runtime-stale-summary: Generated runs retained stale summary points

The developer guide lists stale summary points among prior runtime failures.
The baseline does not retain the run, exact stale rows, date or elapsed cost.

Rule: `DEVELOPMENT.md: Runtime test lessons` requires testing generated Bash and
extending runtime stand-ins for behavior changes. `oaka/README.md: Output and
exit codes` retains the rerun/overwrite and first-repeat summary semantics.

<a id="codex-exec-noop-loop"></a>
### codex-exec: Commentary instructions led to a no-op loop

gpt-5-codex imitated a newer model's request for commentary every 30 seconds by
repeating true, echo or sleep rather than completing the task. The baseline
recovery manual records this in `codex exec`, not the TUI, without a run date or
quantified delay. Shell output itself worked.

Rules: `skills/bring-codex-back/SKILL.md: Symptoms → cause` keeps the exec diagnosis;
`Optional: the true loop` requires user agreement before editing the model's
system prompt, a catalog backup, edits limited to that model, and daemon/TUI reload.
