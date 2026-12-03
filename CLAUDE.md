# akao-workflow

Rust workspace with two CLI tools: `akao` (local driver) and `oaka` (worker-side plan
generator and script compiler).  Target: `x86_64-unknown-linux-gnu`; `oaka` is also built
static for `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` (the ARM64 GB300
trays) so it runs in any worker image.  The repo also holds
what agents read: this file and the role skills (`skills/`).  `AGENTS.md` is a symlink to
this file, so codex and claude read the same text.

Every agent, controller or worker, orients from this file at `$AKAO_REPO_ROOT/CLAUDE.md`
(a worker's working directory is outside the repo, so it is told to read it), then works
through the skill for its role.  The first part is the orientation; from "Build & test" on
it is the developer's guide: controllers and workers are developers too (below, "Fixing
the tools").

## The two roles

| Role | Runs on | Does | Manual |
|---|---|---|---|
| **Controller** | the console, where `akao` runs | brings up and briefs worker containers on remote boxes, hands artifacts between them | `$AKAO_REPO_ROOT/skills/controller/SKILL.md` |
| **Worker** | a worker container `akao_<name>` | does the jobs — sorted requests from the controller, sometimes ad hoc from the user | `$AKAO_REPO_ROOT/skills/worker/SKILL.md` |

The **local personal Windows Cursor agent** is a location and counterpart, not a third
akao role. It can delegate to remote controllers/workers and service their callbacks
(OneDrive is one example). The shared contract is below, "Local and remote agents";
the bridge's canonical manual is `nocopy/cursor_with_remote_agent/SKILL.md`.

**Identify yourself from the signal you were given** — check in order, stop at the first match:

1. The user told you directly — "you are a controller" / "you are a worker" (the former
   "syncer" is the controller). An explicit declaration always wins. A controller is
   usually given a **name** with it ("you are controller `opus1`", or `$AKAO_CONTROLLER`
   set at launch): it names your record (below).
2. You were asked to load the `controller` skill → **controller**.
3. Your opening message came from a controller and names your container (`akao_<name>`) →
   **worker**.
4. None matched and you cannot tell → **ask the user before doing anything.**

Then read your role's skill before the first task.

## Where you are

`/<year>` (e.g. `/2026`) is the work year's tree. Each box has its own (`<host home>/<year>`),
mounted as `/<year>` in its workers, so workers on different boxes do not see each other's
files.

```
/<year>/<work_week>/<container_name>/<NNNN>_<brief_description>/   a worker's task dirs
          ww40/        dsv4_exp/        0001_baseline/
/<year>/<work_week>/<container_name>/{repos,bin,misc}/              its checkouts, binaries, the rest
/<year>/<work_week>/controller/<name>/<NNN>_<desc>.sh               a named controller's record
/<year>/<work_week>/controller/<NNN>_<desc>.sh                      unnamed controllers' shared record
/<year>/<work_week>/local/<NNN>_<desc>.sh                           personal-machine serving agent's record
```

The directory holding an agent's numbered dirs is its **artifact root**. When
`$AKAO_ARTIFACT_ROOT` is set, that is it, whatever today's week is (`akao init` pins each
worker's into its container; a controller may be given its own). Unset: a worker's is its
container's working directory; a named controller's `/<year>/<work_week>/controller/<name>/`
(`$AKAO_CONTROLLER=<name>`, or the name the user gave you: then pass `AKAO_CONTROLLER=<name>`
to akao yourself); an unnamed one's the week's shared `/<year>/<work_week>/controller/`.

Everything an agent produces stays under its artifact root, sorted by what it is:

```
<artifact root>/                    e.g. /2026/ww44/dsv4_exp, /2026/ww44/controller
  <NNNN>_<desc>/                    what a person reads: .md .sh .py .patch .toml .log .err .txt
                                    (and oaka's .csv/.json results and .trace.json.gz traces)
  repos/<repo>/<purpose>            checkouts: clones, worktrees, unpacked source trees
  bin/<container_name>/<...>        binaries: built kernels, tools, .so, .o, wheels
  misc/<...>                        anything else (archives, dumps, images, ...)
```

Why: the artifact roots are part of the user's journal (akao-amd/script-journal, years of
it), which keeps the task dirs and leaves `repos/`, `bin/` and `misc/` out. A checkout or a
build in a task dir makes that journal hard to keep. Every checkout is
`repos/<repo>/<purpose>` and nowhere else: the repository's own name, then a short mnemonic of
what it is for, with a serial number when the name is taken (`repos/sglang/debug2`). Build
inside the checkout. The worker skill gives the details ("Artifact root
layout").

**Worker:** your working directory is the task dir `<NNNN>_<desc>`, *not* the container
dir above it. What you produce goes there, or into the root's `repos/`, `bin/`, `misc/`
as above. Sibling containers' dirs are visible —
never write into them; hand work off with a report file and let the controller pass the
path along.

The tools: `akao` (controller, on the console; `README.md`) brings workers up and moves
files between boxes; `oaka` (worker; `oaka/README.md`) launches servers, benchmarks them
(SGLang, vllm or ATOM servers), and swaps and bisects SGLang/AITER/Triton revisions.
`akao mirror` brings up a worker for one InferenceX benchmark config.

## The repo: `$AKAO_REPO_ROOT`

akao, oaka, the skills, `utils/` (agent.sh, install_gh.sh) and this file are one git repo
(akao-amd/akao-workflow), checked out at `$AKAO_REPO_ROOT` (default `/root/akao-workflow`).
On the console it is the checkout every commit is delivered from; in a worker it is the
worker's **own clone** under `/root`, which `akao init` ships from the console and
fast-forwards to the console's `main` (fetched as `console/main`) while the clone is on
`main`, clean and behind.  Nothing of it is copied under `/<year>`.

## Fixing the tools (every role)

When akao, oaka, a skill or this file is wrong or missing something you need — a bug, a
misleading message, a step a skill gets wrong — fix it in `$AKAO_REPO_ROOT` rather than
working around it, following the developer's guide below (how to change the code, the
tests to run before every commit). One focused commit per fix, on `main`, with its test.

- **Controller** (the console's checkout): commit; the post-commit hook delivers akao and
  oaka. Push only when the user asks.
- **Worker** (your clone): commit. Then hand the change over in one of two ways, and say in
  your report which one you used:
  - **Push it yourself**, only when the user asks and the box reaches GitHub. Rebase onto
    `origin/main`, then do a plain fast-forward `git push origin main` (never force). The
    worker skill, "Fixing the tools", gives the steps. Do not push Rust changes you could not
    build and test (`cargo` missing): hand those over as a patch.
  - **Otherwise, as a patch:** `git format-patch -1` (or `console/main..`) into your task dir.
    The controller reviews it and applies it with `git am` on the console. After the next
    `akao init`, `git rebase console/main` drops what was applied.
- **A recipe worth keeping** (`oaka profile save`): the library is the repo's `oaka/`, so a
  saved or edited profile is a change in your checkout; commit it like any other fix.
- Small and unrelated to the task? Note it in your report instead, and go on with the task.

## Credentials

Never put a literal token (`GH_TOKEN`, `AMD_LLM_API_KEY`, any key or password) in a
file, script, commit, test, brief, prompt, record, report or saved command. Claude Code saves
approved commands verbatim in `.claude/settings.local.json`; that once exposed a GitHub
token. Read credentials from the environment at use (`"$GH_TOKEN"`) and mask kept output.
For callbacks, use `SRA_URL` plus `SRA_TOKEN` from the environment, or `SRA_TOKEN_FILE`
pointing to a private **token-only** file. Bridge handoffs deliver `token` and an
`auth.env` script that sets the URL and token-file path; source the script without
printing/tracing it. Never set `SRA_TOKEN_FILE` to `auth.env`. Private runtime credential
files are the storage exception, not journal artifacts. Pass paths, never contents.
Bridge configs may contain command/session
placeholders, not credentials. If credentials are missing, ask; do not search the disk
for them. `.claude/` is git-ignored.

## Local and remote agents

This is the shared delegation/callback contract; role skills specialize it.
`nocopy/cursor_with_remote_agent/SKILL.md` is the canonical bridge manual;
`scripts/cwra.py` provides `ask`, `agents`, `mcp` and `serve <subcommand>` (the former
serving commands). Its `scripts/local_agent.py` is the standalone Python 3.10+,
stdlib-only callback client distributed here as `utils/local_agent.py`.

### Delegation and conversations

- The local Cursor agent can initiate headless SSH/docker print-mode requests addressed
  by **host + container + cwd**. Keep the requested target: another container or cwd on
  the same host is not a substitute. Include the role, task, artifact root, expected
  result/report path and scoped grants in the delegation.
- User/controller-scoped authorization persists across locations. Transport neither
  expands permission nor adds an approval gate; do not re-ask only because work moved.
  Existing artifact, user-permission and interactive-tmux handoff rules still apply.
- Headless requests are distinct from the user-owned interactive tmux agent. Never
  run simultaneous writers on one conversation. Retain the returned session ID;
  continuity requires **`--resume <exact-id>`** on the next request. Merely naming an ID
  does not resume it, and `--continue` chooses the latest conversation, not that ID.
  At the local bridge, use explicit `--session SID` or `--fresh` for delegations;
  the bridge translates `--session` to Claude's `--resume`.

### Callbacks to the local agent

A reverse-tunnelled mailbox may listen on the named box at `127.0.0.1:<port>`.
Requests are ordinary language, including every file and destination, renames, links
or other work; the pipe does not interpret them. Put the origin host, container,
task/cwd and remote conversation session ID in `--who` and/or the request text.
Use only the supplied endpoint/auth path; if unavailable, report it, not another route.
The local agent's `handoff --host H --container C --directory DIR` delivers the client,
`auth.env` and token-only file into that **exact container**. A controller's private
path is not automatically visible in workers; request a handoff for each recipient.

```bash
source /private/path/provided/by/bridge/auth.env  # no echo or shell tracing
python3 "$AKAO_REPO_ROOT/utils/local_agent.py" ping
python3 "$AKAO_REPO_ROOT/utils/local_agent.py" ask --no-wait \
  --who "host=<host> container=akao_<name> task=<task-dir> session=<session-id>" \
  --file ./REPORT.md --file ./summary.xlsx \
  "put REPORT.md in the GPU group's shared folder and summary.xlsx in the Q4 notes; return both links"
python3 "$AKAO_REPO_ROOT/utils/local_agent.py" job <saved-job-id>
```

`--file` and `--pull /absolute/remote/path` are repeatable; the latter is a fetch hint,
not an upload. The delivered `/private/path/provided/by/bridge/local_agent.py` also
works without a workflow checkout. MCP: `python3 "$AKAO_REPO_ROOT/utils/local_agent.py" mcp`,
same env.

**Avoid the callback deadlock:** when this headless request is being awaited by the
same local Cursor conversation that must service the callback, post with `--no-wait`
(MCP `wait: false`), return the job ID and end the remote turn. The local agent then
claims the job, reports progress, finishes it with `ok` or `fail`, and resumes the remote
agent using `--resume <exact-id>` with the result. Interactive/autonomous callers may
wait only when an independent local agent is actively servicing the mailbox.

`ping` proves only the pipe answers, not that an agent is servicing it. Only terminal
`ok` means success; `fail` is failure, and pending/running/timeouts are not success.
Save the job ID; after an interrupted or timed-out mutating ask, inspect that job before
retrying. Never blindly repost it.

## Hand-off between agents

A report file written into your task dir, its path passed along by the controller.

## Build & test

```bash
cargo build                    # dev build → target/debug/{akao,oaka}
cargo build --release          # release   → target/release/{akao,oaka}
cargo fmt                      # rustfmt.toml: max_width = 120
cargo clippy --all-targets -- -D warnings
cargo test                     # unit tests + oaka/tests/run_all.rs (~30 s, hermetic)
```

Before every commit: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`.
What each test layer covers, and the real-GPU / docker layers, are in **TEST.md**.
Never download model weights for a test without asking the user (gpt-oss-20b is the smoke
model; it is usually on the box already).

**Docs, one home each**: SPEC.md = intent, decisions with reasons, open designs (no
how-to); `oaka/README.md` = oaka user reference; README.md = akao usage; CLAUDE.md = how
to change the code, and first the orientation for every agent (roles, where things are,
fixing the tools, credentials); TEST.md = how to test; `skills/<role>/SKILL.md` = how a
role uses the tools.  When something ships, move its how-to out of
SPEC.md and leave the decision behind.

**Post-commit hook** (`.githooks/post-commit`, enable with `git config core.hooksPath
.githooks`): after every commit it rebuilds `target/release/akao` (the user runs it through
a `~/.local/bin/akao` symlink) and builds a musl `oaka` into `oaka/bin/oaka` and an aarch64
one into `oaka/bin/oaka.aarch64` (git-ignored; `$OAKA_LIB/bin/` if set; linked by rust-lld,
`.cargo/config.toml`), which `akao init` ships into each worker's clone.  Both binaries stamp their commit into `--version` (`build.rs`).  Setup and the
delivery path are in README.md, "Dev environment".
Needs `rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl`.

## Workspace layout

```
Cargo.toml            workspace root
rustfmt.toml          max_width = 120
CLAUDE.md             orientation for every agent, then the developer's guide
AGENTS.md             -> CLAUDE.md
skills/<name>/        role manuals (controller, worker) and bring-codex-back; read in place
                      from $AKAO_REPO_ROOT, which init clones into every worker
utils/                agent.sh (claude + codex via the AMD gateway), install_gh.sh (init step 9
                      runs both from the worker's clone), agent_greenhouse.sh (agent.sh on the ARM64
                      GB300 trays, which cannot resolve the gateway: tunnelled from the console),
                      controller/Dockerfile (console image),
                      ssh (the PATH wrapper docker's ssh transport goes through; see Design notes)
                      deploy.sh (a new box: unused NVMe -> RAID0 at /mnt/raid, docker/containerd
                      roots and models there; controller skill),
                      local_agent.py (standalone callback client from cursor_with_remote_agent;
                      "Local and remote agents")
TEST.md               test layers: cargo test, real GPU smoke, environment doctors
.state/               the console's akao state, git-ignored (Runtime state)
.githooks/post-commit builds akao (release) and a static oaka into oaka/bin
akao/
  Cargo.toml
  build.rs            stamps the git sha into the version
  src/
    main.rs           CLI entry point, subcommand dispatch
    exec.rs           Runner: subprocess execution, ssh helpers
    state.rs          State: config.toml + hosts.tsv + home template
    init.rs           `akao init` — 11-step container bring-up
    mirror.rs         `akao mirror` — InferenceX entry (git, serde_yaml) -> init + brief
    dashboard.rs      `akao mirror --dashboard` — the dashboard's API (curl, serde_json):
                      curve, run, commit snapshot, measured points, server logs
    cp.rs             `akao cp`  — cross-host path copy via tar | ssh
    task.rs           `akao task` — a worker's next numbered task dir, with its BRIEF.md
    open.rs           `akao open` — the worker's claude in a window of the console's tmux
    rm.rs             `akao rm`  — retire workers: stop, remove, wait; --home
    doctor.rs         `akao doctor` — console prerequisites (ssh wrapper, state, deploy,
                      controller: artifact root, tmux, claude, InferenceX clone)
  tests/cp.rs         akao cp between two scratch boxes (homes in a sandbox), stand-in ssh run locally
  tests/doctor.rs     akao doctor against a scratch AKAO_CONFIG_ROOT
  tests/mirror.rs     akao mirror --dry-run vs. a scratch InferenceX repo, stand-in ssh/docker;
                      --dashboard vs. a stand-in curl serving the API and a commit's tarball
oaka/
  Cargo.toml
  README.md           worker reference, next to the library it describes
  profiles/, suites/, stacks.toml  the library (OAKA_LIB default: $AKAO_REPO_ROOT/oaka); tracked
  .gitignore          /bin/: the hook's static oaka
  build.rs            stamps the git sha into the version
  templates/*.j2      script templates (minijinja), embedded with include_str!: bash, and
                      metrics.py, the trace driver and its probe in Python
  src/
    main.rs           CLI: draft [--suite], check, compile, run, profile ls|show|save|diff, suite ls|show
    sys.rs            work year, artifact root, GPU archs (KFD topology; nvidia-smi: sm_*), free ports, q()
    profile.rs        Library ($OAKA_LIB, $AKAO_REPO_ROOT/oaka, legacy /<year>/oaka), profiles and their variants,
                      extends, overlays, Engine
    plan.rs           plan.toml schema + validation (check), plan.lock.toml
    stack.rs          the library's stacks.toml: swappable packages, recipes, clean paths
    compile.rs        plan + library + templates -> scripts/
    draft.rs          plan.toml starter from hints + machine
    suite.rs          suites/<name>.toml (layouts x ISL/OSL x conc, or exact points; fixed-seq or trace),
                      `draft --suite`: one plan per layout
    doctor.rs         `oaka doctor` — worker prerequisites (library, GPUs, InferenceX, engines)
  tests/run_all.rs    real binary + compiled bash vs. stand-ins for sglang/vllm/ATOM/InferenceX/sgl-eval
                      and a stand-in package in a scratch git repo (stack, A-B-A, bisect)
```

## Runtime state

All state lives in the config root (`state::config_root()`): `$AKAO_CONFIG_ROOT` when set,
else `$AKAO_REPO_ROOT/.state`, the console checkout's git-ignored `.state/` (it holds private
keys: never commit it, never ship it).  Every subcommand fails clearly when it is not a
directory.

```
<config root>/        $AKAO_CONFIG_ROOT, else $AKAO_REPO_ROOT/.state
  config.toml         settings: deploy_src, deploy_paths (default: none),
                      infx_repo, infx_local, infx_dashboard, infx_snapshot
  hosts.tsv           one row per remote box (TSV, 4–5 cols)
  container_home/     home template, copied once per akao_<name>
    .local/bin/ssh    ssh wrapper adding -F <config root>/.ssh/config (utils/ssh; see Design notes)
  .ssh/config         -F'd to every ssh call when present; `akao doctor` requires it, a private
                      key beside it and every IdentityFile it names
```

Work year and week are always today's ISO values (`state::work_year()`, `state::work_week()`).
Never stored in config to avoid staleness.

**The repo** (`AKAO_REPO_ROOT`, `state::repo_root()`): the console's checkout of this repo,
default `/root/akao-workflow`; init ships its committed branches (step 8); `akao doctor`
checks it.  oaka's doctor checks the worker's clone.

**Artifact roots** (`AKAO_ARTIFACT_ROOT`): one per agent, the directory holding its numbered
dirs.  On the console it is the controller's (`state::artifact_root()`: the variable, else
`/<year>/<week>/controller/<name>` for a named controller, `$AKAO_CONTROLLER`, checked by
`state::check_controller_name`, else the shared `/<year>/<week>/controller`); it never feeds a worker's.  A worker's is chosen by init
(`--artifact-root`, else `/<year>/<week>/<name>`) and pinned into its container (`-e`, `-w`);
oaka reads it (`sys::artifact_root()`) and takes its work year from it (the container
mounts only that `/<year>`; the InferenceX path and the legacy `/<year>/oaka` follow).  An existing container's root always wins over a
derived one.

## Key modules

### exec.rs — `Runner`

Central primitive: wraps subprocess execution.  Every command is echoed before it runs.
Under `--dry-run`, mutating commands are printed only; probes (`?`) still run.

```rust
pub fn escalate(home) -> String  // prelude: "$S cmd" as root (sudo -n, else a docker helper); "$SI" with stdin
pub fn q(s: &str) -> String      // shell-quote one token
pub fn show(argv: &[String])     // shell-quote an argv for display

impl Runner {
    pub fn new(dry_run: bool) -> Result<Runner>
    //   reads $AKAO_SSH (verbatim) or builds "ssh <FAIL_FAST> [-F <config>]"
    pub fn ssh_argv(&self, nick, script) -> Vec<String>
    //   wraps `sh -c '<script>'` for ssh; display() pretty-prints as [nick] <script>
    pub fn run(argv)    // mutating; skipped under --dry-run
    pub fn input(argv, bytes) // mutating, already-read brief on stdin; skipped under --dry-run
    pub fn pipe(l, r)  // l | r; skipped under --dry-run
    pub fn probe(argv)  // read-only, also runs under --dry-run; None on non-zero exit
    pub fn query(argv)  // probe that errors on non-zero exit
}
```

**ssh -F**: `Runner::new()` appends `-F <config root>/.ssh/config` to the default
`ssh` when that file exists, after `FAIL_FAST` (connect timeout and keepalives: a dead box
fails a command instead of hanging it; no BatchMode, a login may need a password).
`AKAO_SSH` overrides the whole command (including -F).  Docker's own transport (the `ssh`
wrapper, Design notes) does not get `FAIL_FAST` yet: that needs `akao doctor`'s wrapper check
reworked (it compares `ssh -G` output) and a way to refresh installed copies.

### state.rs — `State` and `Host`

Loads and saves config and hosts.  `Host.validate()` enforces absolute, plain paths (no
`//`, `.`, `..`: init compares them with docker's normalized mount sources), no tabs, and
valid shlex for `rest`; join paths onto `Host::home()` (no trailing slash).  `state::parse_hosts` / `format_hosts` are the TSV codec.

Hosts TSV columns: `nick  model_path  docker_sock  host_home  rest` (no image: init's
`--image` names it, required for a new container, and a row in the old layout with an image second fails, saying so)
(`-` in any column means "use the default").

`Host.rest_args()` returns the extra `docker run` arguments as a `Vec<String>` via `shlex`;
they are appended after the fixed skeleton but before the image in `init`.

### init.rs — `akao init <nick> <name> [--image <tag>]`

Eleven ordered steps, each idempotent (checks before acting).  Unless `--skip-setup`, the
repo checkout (`$AKAO_REPO_ROOT`, `state::shippable_repo`) is checked before step 1.

1. Resolve nick via `ssh -G` (verifies ssh connectivity); the GPU vendor (`Gpu`) from the
   host's `/dev/kfd` (AMD) or `/dev/nvidiactl` (NVIDIA), neither fails; `docker -H ssh://<nick> version`
   (fails loudly: the `ssh` wrapper, see Design notes; a stopped daemon, from `systemctl
   is-active`, is named with its fix, never started); `ps -a` tells a missing container
   from an unreadable one; an existing `akao_<name>` is inspected (`Existing`: id, image,
   workdir, mounts, env): it keeps its image (taken when `--image` is omitted; a new container
   without one fails here) and artifact root (`adopt`), and anything it
   contradicts (mirror's image, `--week`, `--artifact-root`, another year, `/<year>` or
   `/root` mounted from elsewhere than hosts.tsv says, a mount of its own over the root)
   fails here, before the host is touched
2. `mkdir -p` the artifact root under `<host_home>` + `container_home` root
3. Deploy extra paths: `tar -h | ssh tar` as root (`escalate`), `root:root`, no delete:
   `deploy_paths` from `deploy_src` into `<host_home>/<year>` (none by default; nothing of
   the repo goes there)
4. Copy home template (skipped if container home already exists)
5. Create docker context `ssh://<nick>` (updates it if it points elsewhere), then `docker
   context use` it.  Relies on the
   `ssh` wrapper (see Design notes).
6. `docker run` the container (reuses if running; starts if stopped; fails on other states,
   and when its id is not the one step 1 judged: created, removed or replaced meanwhile)
7. Install apt packages (incl. git, which step 8 needs), skipped if all present
8. The worker's clone of this repo at `/root/akao-workflow` (`state::WORKER_REPO`; the
   container gets `AKAO_REPO_ROOT` pointing there): `git bundle create - --branches --tags`
   on the console piped into the container, then `repo_sync_script`: clone the first time
   (origin = the console repo's origin), later fetch into `refs/remotes/console/*` and
   fast-forward `main` only when on `main`, clean and behind; it never moves the worker's own
   work and is never fatal for it.  A bundle, not a GitHub clone: the console's commits may
   be unpushed and the box may have no network.  Only commits travel, plus the hook's
   git-ignored `oaka/bin/oaka` (`oaka.aarch64` for an aarch64 container), piped into the
   clone's `oaka/bin/oaka`.
9. From the clone's `utils/`: gh, the claude agent (and, where the container cannot resolve
   llm-api.amd.com, the console's `utils/agent_greenhouse.sh route`: the gateway through a
   tunnel from the console); then sgl-eval and rustup (cargo: the SGLang recipe builds Rust)
   (each skipped if already present; either failing only warns: mirrored images may refuse pip); link
   the clone's `oaka/bin/oaka` to `/usr/local/bin/oaka`
10. `/<year>/nocopy/InferenceX` (`infx_sync_script`): clone `infx_repo` the first time, later
   fetch and check out origin's latest `main` from any branch or commit, unless that would
   lose work (uncommitted changes, commits of a local `main` origin lacks: left, warned; a
    failed fetch only warns).  Not skipped by `--skip-setup`: oaka's benchmark client needs it.
    `--keep-infx` instead verifies the existing checkout and reports its HEAD without fetching
    or changing it, so another worker's measurements keep their shared benchmark client
11. Worker doctor: the clone's `oaka/bin/oaka doctor` (the legacy `/<year>/oaka/bin/oaka` in
    a container without one) in the container, report shown (GPU arch,
    ROCm version, prerequisites); read-only and never fatal

Steps 3, 7, 8 and 9 are skipped together by `--skip-setup`.  Init starts no agent in the container: the worker's
`claude` runs in a window of the console's tmux (`akao open`), so the container needs no tmux.

**docker run skeleton**: `--rm --init -d --privileged --ulimit nofile=1048576 --network=host
--device=/dev/kfd --device=/dev/dri --group-add video --cap-add=SYS_PTRACE
--security-opt seccomp=unconfined -e PYTHONPATH= -e LANG=C.UTF-8 -e LC_ALL=C.UTF-8
-e TERM=tmux-256color --ipc=host --shm-size=32g`.  On NVIDIA (`NVIDIA_RUN_SKELETON`, the
flags of a hand-run GB300 container, plus the host network): `--rm --init -d --gpus all
--network=host --ipc=host --shm-size=32g --ulimit memlock=-1 --ulimit stack=67108864 --cap-add
SYS_NICE` and the same four `-e`; mounts, workdir, env and steps 7-11 are the same (oaka reads
NVIDIA GPUs from nvidia-smi; step 7 retries apt over https: the trays close port 80).
Host's `rest` field appends after this, then `--entrypoint sleep <image> infinity`: the
container only waits for `docker exec`, whatever the image starts; `--init` reaps orphaned
worker processes (why both: SPEC.md).
Existing containers are reused with their original creation settings.

Mounts: `model_path:/model`, `docker_sock:/var/run/docker.sock`,
`host_home/<year>:/<year>`, `host_home/container_home/akao_<name>:/root`.
Workdir and `-e AKAO_ARTIFACT_ROOT`: the artifact root (`/<year>/<week>/<name>` or
`--artifact-root`, which must lie under `/<year>/`: the only persistent mount).  Also
`-e AKAO_REPO_ROOT=/root/akao-workflow` (the clone step 8 makes).
`init::run` returns the `Plan` with the root the container really has (mirror uses it).

### mirror.rs — `akao mirror [<nick> [<name>]] --conf <terms>`

Reads InferenceX through git at `--rev` in `infx_local` (`Repo`: `rev-parse`, `ls-tree`,
`show`; never the working tree), parses every `*master.yaml` under a `configs/` dir with
serde_yaml (`entries`), and picks one (`select`: prefix terms over name parts, runner,
framework, model prefix, precision, model basename; fewest name parts wins).  `Entry::problems`
refuses what one container + oaka cannot serve; the host's KFD arch must match the runner's
(known in `Entry::arch`; values are marked `OAKA_GFX=` so a login banner cannot pass for one);
then `init::run` with `Options.image` = the entry's image, and the brief
(`mirror/<entry>@<sha12>/`: MIRROR.md, entry.yaml, recipes/) goes into the artifact root by
`tar | ssh tar`.  `recipe_files` mirrors the runner launchers' script lookup per scenario
(`legacy_script`: the framework's script, then the GPU's default, in the scenario's dir incl.
`deprecated/`, else outside every scenario dir; never another scenario's) and ships the setup
scripts srt recipes name.  `recipe_facts` lists what oaka cannot reproduce; labelled, not refused:
the worker agent studies the recipe.  Git reads run directly (not `Runner`): local, read-only,
many.  Without a nick it prints the listing or the brief and changes nothing.

`--dashboard` swaps the source, not the tail (`Source`: tree, entry, image, evidence).
`dashboard::crawl` reads the dashboard's public API (`infx_dashboard`; `curl`, each URL printed,
read-only, so it runs under `--dry-run` too): `views/options` (display model of a model key),
`availability` (`Curve`s, named like entries), `benchmarks` (rows, grouped into `Run`s per GitHub
Actions run and image, newest first), `workflow-info` (the run's `head_sha`, changelog config keys
and PR), `server-log` (one per distinct server: the arguments it ran with).  The commit's tree is a
tarball (`infx_snapshot`, `{sha}`) extracted into a scratch dir, read by `Repo::snapshot`; the
entry is the changelog's config key, else the curve's own; the image is the one the run ran.
Row ids arrive as strings, numbers as either (`dashboard::n`).  Mid-2026 trees keep configs in
`.github/configs/` with `benchmarks/` at the top (`entry_root`).

### cp.rs — `akao cp <src> <dst>`

**Address format**: `nick:rel-path` (relative to `<host_home>/<year>`) or a bare path
(no colon = local filesystem of this machine).

**Semantics**: `cp -a` — source basename is placed *inside* the destination directory.
`akao cp m15-21:ww41/foo f19-11:ww41/bar` → `bar/foo/` on f19-11.  Always overwrites.
The user rsyncs every box's `/<year>` into one superset, so a copy should keep its source
path: a destination of `nick:` alone does (`same_path_parent`: the source's parent; a local
source must lie under `/<year>/`; the source's own box is refused, tar would read what it
overwrites), and `:` alone does on this machine (`/<year>/<parent>`, remote sources only).  That is the normal form; keep the texts (README, `--help`, controller skill)
leading with it.  An explicit path, `..` included, is passed through as given.

**Implementation**: `tar -C <src-parent> -czf - <src-base>  |  tar --owner=0 --group=0 -xzf - -C <dst>`.
Each side is wrapped in `ssh nick -- sh -c '...'` when remote, or `sh -c '...'` when local.
Both sides use `escalate` on remote, including reads of root-only worker artifacts;
local operations run without sudo (we are root in the container).

### task.rs, open.rs, rm.rs — around a worker

Each reaches the box's docker as `docker -H ssh://<nick>` (as init's step 1: no context
needed, the console's current one never changed).  `task` reads the root inside the
container and checks the number next to its `mkdir` (best effort: one controller drives a
worker; no lock).  `open` builds one shell command for `tmux new-window` (`window_command`;
`$AKAO_REPO_ROOT` stays for the worker's shell) and passes `-e AKAO_CONFIG_ROOT`.  `rm` works
by container id, treats a failed stop/rm as a possible race with `--rm` until `ps -a` proves
the container gone, and removes a home only after a census of every container's bind mounts.

## Design notes

The rules akao's code keeps; why each one is so is in SPEC.md ("Decisions on bringing up a
worker", "Decisions on reaching boxes and moving files").

- **tar over ssh, not rsync**; every write forced to `root:root` (`--owner=0 --group=0`).
- **Merge, never mirror**: no `--delete` anywhere.
- **Escalation**: host writes go through `escalate(host_home)`: `$S cmd` as root, `$SI cmd` the
  same with stdin (a tar stream; `$S` must not take it).  A root login runs it as is; else
  `sudo -n` when passwordless; else, when the login may use the box's docker (GB300 trays,
  e21-13), a throwaway `ubuntu:24.04` container (`--rm`, no network, no log) with only
  `host_home` mounted at its own path; else as the login, failing loudly where it does not own
  the path.  So every host path akao writes lies under `host_home`.
- **docker sees ssh only through PATH**: a wrapper named `ssh` in `~/.local/bin` (ahead of
  `/usr/bin`) execs `/usr/bin/ssh -F <config root>/.ssh/config "$@"` (plain ssh when that
  file is absent), with the config root's own default (`$AKAO_CONFIG_ROOT`, else
  `${AKAO_REPO_ROOT:-/root/akao-workflow}/.state`).  Its source is `utils/ssh`; install it as
  `container_home/.local/bin/ssh` and wherever akao itself runs.  Init step 1 (`docker -H
  ssh://<nick> version`) fails loudly without it; `akao doctor` checks it offline, and warns
  when an installed copy differs from `utils/ssh`.
- **A host entry may be a login shell** (`RemoteCommand`, `RequestTTY force`): akao's ssh
  (`exec::NO_LOGIN_SHELL`) and the wrapper, for every call with a command (docker's
  `dial-stdio`), add `-o RemoteCommand=none` and no tty.  So akao's remote scripts never rely
  on `$HOME` or `~`: every host path comes from hosts.tsv's `host_home`.  Keep it so.
- **Idempotent init**: every step checks what exists and reuses it.

## oaka

Runs inside a worker.  Intent and decisions (with reasons) are in SPEC.md; the user-facing
reference is `oaka/README.md`.  The invariants that code changes must keep:

- **The scripts are the product.**  `compile` writes stand-alone bash into
  `<workdir>/scripts/` that never calls oaka; `run` execs `scripts/run_all.sh` (exec, so
  Ctrl-C and exit codes are bash's).  Never make `run` interpret the plan itself.
- **Client policy is not a plan knob.**  `fixed-seq` delegates to InferenceX's own
  `python3 -m infx.bench fixed-seq point`; the plan exposes only isl/osl, conc, range ratio
  and repeats.  Anything else goes through `off_spec` and marks results `OFFSPEC`.
- **oaka owns** the model, tp and port flags and `HIP_VISIBLE_DEVICES` (on NVIDIA
  `CUDA_VISIBLE_DEVICES`, with `CUDA_DEVICE_ORDER=PCI_BUS_ID`: plans number GPUs as
  nvidia-smi does; `plan::Machine::visible_devices`); profiles and
  plans may not set them in any engine's spelling (`profile::RESERVED_ARGS` is the union).
  `--tp` = profile `tp` if pinned, else the number of plan GPUs.  On a server a `trace` client
  profiles it also sets `SGLANG_PROFILE_V2=1` (`plan::PROFILER_ENV`) and the local admin key
  `/start_profile` needs (`plan::TRACE_ADMIN_KEY`, sent by the trace driver); a plan or profile
  setting another value is refused.
- **Engines** (`profile::Engine`: sglang, vllm, atom; a profile's `engine`, inherited):
  each has its command, its spelling of oaka's three flags (`Engine::fixed_args`) and its
  readiness (SGLang's log line; the others `GET /health` = 200, as InferenceX waits).
  Everything else (overlays, targets, clients, ports, teardown) is engine-neutral; keep it
  so.  A new engine = an `Engine` variant (with its cache variable, `cache_env`), a stand-in in `oaka/tests/run_all.rs`, the
  stack guard's pattern in `stack.sh.j2`, and its row in `oaka/README.md`.
- **PD profiles** (`[pd]`, `profile::Pd`): one plan server = SGLang prefill and decode servers
  (`Server::pd_servers`, `<name>.prefill0`, ...: `.` is in no plan server's name) plus a router
  on the server's port (`router.sh.j2`); extra ports are lock slots (`Server::port_slots`).
  Roles are resolved alongside the profile (`Profile::overlay` reaches them), so a later
  child's or the plan's overlay wins over a parent's role.  oaka owns the disaggregation mode
  and bootstrap port (`PD_RESERVED_ARGS`) and the router's servers, host and port
  (`ROUTER_RESERVED_ARGS`), abbreviations included.  step.sh starts routers after their servers
  (`stages`) and waits for a one-token `POST /generate`; the stand-in router in
  `oaka/tests/run_all.rs` answers 503 until its servers listen.
- **Overlays**: `[env]`/`[args]` in a child profile or a plan overlay the parent, in order;
  `false` removes an inherited entry.  `profile save` writes exactly that delta.
- **A profile is a file with its variants** (`[variant.<name>]`, served as `<recipe>:<name>`,
  `Library::resolve`): per file from the root, the top level then the tables of the variants the
  asked one composes (`from`); variants are inherited by name, but a file serves only those it declares; composed variants may not set a key
  differently (`check_conflicts`).  `Library::find` keeps the old `<recipe>-<variant>` names
  resolving; keep it so (plans and briefs on boxes name profiles that way).
- **Library files are self-contained**: a profile may reference only another profile
  (`extends`), never a path outside the library; provenance is `#` comments.  The library
  reaches boxes without the console's `ww*`, so any other reference dangles there.
- **Ports** are chosen once (random free port in 29900-30100, never 30000) and kept in
  `plan.lock.toml`, even when busy at recompile: that is usually the plan's own server.
  The pick sees only ports listening now, so workers sharing a box's network can pick the same
  port before either server starts: their briefs pin ports (`port = ...`).  No box-wide claim
  registry (dropped in ww43; why: SPEC.md).
- **Stopping servers** (`step.sh`): TERM the server process only (a group TERM reaches
  sglang's scheduler first and reads as a crash), KILL the process group after 60 s.  The
  log `tee` ignores INT, or Ctrl-C kills it and the cleanup dies of SIGPIPE.
  `step.sh` records each leader's PID/start/UID/session/group before server exec and uses
  the generated stdlib `server_processes.py` to signal through pidfds. A dead leader's
  surviving group members remain owned; a reused leader or unknown identity fails cleanup
  without bare-PID/group signals. KILLed members get 60 s more to go (a GPU process can sit
  in D state), so teardown takes at most 120 s; survivors are named with their state. An
  otherwise successful step exits 1 and retains its compile caches and
  `logs/.server_ownership.*` if cleanup cannot be verified. The helper disables Python site
  hooks, validates its launching parent, bounds the pre-exec acknowledgement wait, and resets
  SIGPIPE/SIGXFSZ (Python ignores them, exec would pass that on) before exec. A bootstrap
  step.sh never acknowledged (`.go`) cannot exec: it is told `.stop` and reaped with `wait`
  (it stays the shell's job until acknowledged; `disown` comes after `.go`), else cleanup is
  unverified. Python's Linux pidfd APIs are required (`oaka doctor`'s `pidfd` line).
- sglang can hang on SIGTERM during startup, so the 60 s group KILL is load-bearing.
- **Compile caches**: `server.sh` empties its own (`TRITON_CACHE_DIR`, `XDG_CACHE_HOME`,
  `Engine::cache_env`) at every start, before the plan's env (which may override them), in
  `<root>/misc/<plan dir under the root>/cache_<name>/` (`compile::cache_dir`; the step's
  `logs/` outside a root): built intermediates never sit in a task dir.  `step.sh` removes
  them after stopping the servers, unless the plan sets `keep_caches = true`.
- `compile` removes only scripts whose second line carries the "Generated by oaka" marker.
- **Trace clients** (`kind = "trace"`): the capture practice is fixed in the templates
  `trace_point.py.j2` (the driver: InferenceX's client in-process, hook wrapped, captures armed
  from 50% to 85% done) and `trace_probe.py.j2` (profiler V2's rules on the live server), as
  fixed-seq's client policy is; the plan picks only points.  Python templates sit inside
  `{% raw %}`.  The stand-in sglang in `oaka/tests/run_all.rs` simulates a scheduler and V2's
  by-stage captures; a change to the practice gets a case there.
- **`--json`** (`check`, `doctor`) is the agents' interface: its field names are a contract
  (tested in `oaka/tests/run_all.rs`); add fields, do not rename them.  Messages may change.
- **Targets**: a profile's `arch` entries are `"gfx950"` or `[arch, rocm]` (`profile::Target`,
  `*` wildcards); old string entries must keep working.  `plan::Machine` (GPU archs + ROCm
  version, `sys::rocm()`) is what `check` judges them against; `server.sh` repeats the
  check in Python because scripts run without oaka.  Keep the three in step: `sys`,
  `Target::fits_*`, and the template's `fits()`.
- **Script roles**: `step.sh [label]` is one measurement (servers, clients, teardown);
  `run_all.sh` is the plan (stack, then one step, a step per revision, or `git bisect run
  bisect_step.sh`).  Exit codes are a contract: 0 ok, 3 a gate failed, 2 the stack did not
  install, 1 anything else, 130 Ctrl-C; `bisect_step.sh` maps them to git's 0/1/125
  and aborts the bisect (128) when it cannot record a commit's numbers.
- **The stack** (`stack.sh`) mutates the container's venv: it refuses while a server
  (SGLang, vllm, ATOM) runs, never resets a tree's files before an install (a modified tracked file
  blocks a checkout), restores only the recipe's `restore` files (also on exit), never
  fetches, and verifies import path + git HEAD.  `clean.paths` are `rm -rf`'d unquoted
  for globbing, so `stack::clean_path` bounds them; tree globs delete only paths git
  ignores that hold no tracked file.
- Tests that start servers hold `SERVERS` shared, tests that run `stack.sh` hold it
  exclusively (stack.sh would see the other tests' stand-in servers); `OAKA_STACK_STATE`
  keeps the stack's lock and markers out of the real venv.
- Templates: `{#` opens a Jinja comment, so write `${PIDS[*]}`-style bash, not `${#...}`.
- Environment knobs: `OAKA_LIB`, `OAKA_INFX`, `OAKA_GPUS`, `OAKA_ROCM`, `OAKA_STACK_STATE`, and
  `AKAO_ARTIFACT_ROOT` from akao (see `oaka/README.md`); tests remove it from the sandbox.

### Lessons from building it (ww41)

- Test the bash, not only the Rust: most real bugs were in `run_all.sh` behaviour (group
  TERM read as a crash, Ctrl-C killing `tee`, stale points in summaries).  New runtime
  behaviour gets a case in `oaka/tests/run_all.rs`, with the stand-in extended there.
- Parallel tests must not share ports: they use OS ephemeral ports (outside 29900-30100).
- Background jobs of a non-interactive shell start with SIGINT ignored, so `cmd &` cannot
  test Ctrl-C; spawn in a new process group with default SIGINT (as `run_all.rs` does).
- sglang flags drift between versions (e.g. `--cuda-graph-max-bs` became ambiguous); a
  profile that worked last month can fail argparse.  `run_all.sh` shows the log tail.
- On the console container, `docker` may default to a remote context (`h21-5`) and bind
  mounts name host paths, not this container's: use `--context default` and `docker cp`.

## Adding a subcommand

akao:
1. Add a `mod <name>;` in `main.rs` and a `Cmd::<Name> { ... }` variant.
2. Create `akao/src/<name>.rs`.  Use `Runner` from `exec.rs` for all subprocess calls.
3. Add a match arm in `run()` in `main.rs` that constructs a `Runner` and calls `<name>::run()`.
4. Unit-test in the module; tests that run the binary go in `akao/tests/`.

Either tool: a new prerequisite (env var, path, external tool) gets a `doctor` check and a
case in the doctor tests, so a misconfigured machine fails with its fix named.

oaka:
1. A new client kind = a `ClientSpec` variant (plan.rs, with validation in `check_plan`),
   a template in `oaka/templates/`, a render arm in `compile.rs`, and a `draft.rs` block.
   Keep the benchmark's own policy out of the plan; expose only what is meant to vary.
2. Unit-test rendering in `compile.rs` (`bash -n` every script); add a runtime case and a
   stand-in to `oaka/tests/run_all.rs`; document the plan fields in `oaka/README.md`.
3. A new swappable package is a `stacks.toml` entry in the library, not code: the recipe
   from the user or rocm.Dockerfile (never improvised; deviations as comments), an
   `[<pkg>.install]` table with one recipe per GPU arch where the build differs, `restore` for the files it edits, `pythonpath` if
   the image puts the package on PYTHONPATH, caches under `clean`; place it in dependency
   order.
