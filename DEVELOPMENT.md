# Developer guide

Read [CLAUDE.md](CLAUDE.md) first for roles, artifact paths, permissions and
credentials. This guide covers implementation; load the sections relevant to
your change.

## Build & test

The workspace targets Linux. `akao` targets `x86_64-unknown-linux-gnu`;
worker delivery also builds static `oaka` binaries for
`x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` (ARM64 GB300 trays).

```bash
cargo build                    # target/debug/{akao,oaka}
cargo build --release          # target/release/{akao,oaka}
cargo fmt                      # rustfmt.toml: max_width = 120
cargo clippy --all-targets -- -D warnings
cargo test
```

Before every commit:
`cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`.
[TEST.md](TEST.md) defines the hermetic, real-GPU and environment checks,
including the standalone Python callback-client tests. Never download model
weights for a test without the user's permission; the smoke model is
gpt-oss-20b and is usually already available.

### Build delivery

Enable the build hooks once per clone:

```bash
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
git config core.hooksPath .githooks
```

The hooks after commits, `git am`, merges, pulls and rebases that replay commits
delegate to `.githooks/post-commit`. After `reset` or a rebase that only fast-forwards,
run it yourself. It builds release `akao` into `target/release/akao` and
static `oaka` into `oaka/bin/oaka` and `oaka/bin/oaka.aarch64` (git-ignored;
`$OAKA_LIB/bin/` when set). Musl linking uses rust-lld via
`.cargo/config.toml`. Each tool's `build.rs` stamps the commit into `--version`.
The console uses a `~/.local/bin/akao` symlink; `akao init` delivers the
architecture-appropriate `oaka` into the worker's clone and links it onto PATH.
See [console setup](README.md#dev-environment-the-console).

Init ships committed repository content plus the separately built binary, not
working-tree edits. Do not refresh a worker while it is measuring.

## Documentation ownership

Keep each instruction in one primary location and link to it elsewhere:

- [CLAUDE.md](CLAUDE.md): shared orientation and agent rules.
- This guide: implementation, invariants and extension points.
- [README.md](README.md): akao usage and controller deployment.
- [oaka/README.md](oaka/README.md): oaka commands, plans and library fields.
- [TEST.md](TEST.md): validation procedures and coverage.
- [SPEC.md](SPEC.md): short on-demand design rationale, not how-to.
- `skills/<role>/SKILL.md`: role-specific operating procedures.

When a design ships, move its how-to into the relevant reference and retain its
rationale in SPEC.md. Open work goes in [Backlog](#backlog).
`AGENTS.md` remains a symlink to `CLAUDE.md`.

## Workspace layout

The workspace has `akao/` and `oaka/` crates, with CLI dispatch in each
`src/main.rs`. Akao's modules own subprocess transport/state, init/repository
delivery, mirror/dashboard evidence, path-preserving copies and task/open/rm
lifecycle. Oaka's modules own machine/root detection, profiles/plans/stacks,
compilation/drafting, suites and doctor checks.

The oaka library is `profiles/`, `suites/`, `stacks.toml` and embedded
`templates/*.j2` (minijinja/include_str). Hook-built static binaries are in
`oaka/bin/`, ignored by Git. `utils/` contains agent/gateway/GitHub setup,
the SSH wrapper, RAID/Docker setup, controller Dockerfile and standalone callback
client. Role/recovery manuals are under `skills/`. Tests live in `akao/tests/`,
`oaka/tests/` and `tests/`; `.state/` is private console state, never shipped.

Both crates have a version-stamping `build.rs`. Detailed test ownership is in
[TEST.md](TEST.md); keep test coverage descriptions there.

## Runtime state

`state::config_root()` uses `$AKAO_CONFIG_ROOT`, otherwise
`$AKAO_REPO_ROOT/.state`. Commands fail clearly if this is not a directory.
Never commit or ship the console's state directory: it contains private keys.

The config root holds `config.toml`, `hosts.tsv`, the `container_home/` template
and `.ssh/`. Settings include `deploy_src`, `deploy_paths` (empty by default),
`infx_repo`, `infx_local`, `infx_dashboard` and `infx_snapshot`.
See [State](README.md#state) for their user-facing reference.

`state::work_year()` and `state::work_week()` derive the current ISO year/week;
they are not stored in config. This does not move an existing artifact root:

- The console's `state::artifact_root()` uses `$AKAO_ARTIFACT_ROOT`, otherwise
  `/<year>/<week>/controller/<name>` for `$AKAO_CONTROLLER`, otherwise the shared
  `/<year>/<week>/controller`. `state::check_controller_name` validates the name.
- Init selects each worker's root with `--artifact-root` or
  `/<year>/<week>/<name>`, then pins it with Docker `-e` and `-w`. The console's
  artifact-root variable never supplies a worker's root.
- An existing container's root wins over a derived one. Oaka uses
  `sys::artifact_root()` and derives its work year from that root; the
  InferenceX and legacy-library paths follow that year because only that year's
  tree is mounted.

Init checks a running worker for known serving/stack commands before host writes.
`--force` bypasses that advisory check; it does not prove measurements are idle.
Probe failures remain errors. The worker doctor names the procps remedy for missing
process inspection. Keep the operational no-refresh-during-measurement rule.

`state::repo_root()` uses `$AKAO_REPO_ROOT`, default `/root/akao-workflow`.
`state::shippable_repo` validates the console checkout; init sends its committed
branches. Each worker has its own clone, checked by `oaka doctor`.

## Key modules

### exec.rs — `Runner`

Use `Runner` for akao subprocesses. Commands are printed before execution;
under `--dry-run`, mutations are printed only, while read-only probes still run.

- `q(s)`: shell-quote one token; `show(argv)`: quote an argument vector for display.
- `Runner::new(dry_run)`: read `$AKAO_SSH` verbatim, or construct
  `ssh <FAIL_FAST> [-F <config>]`.
- `ssh_argv(nick, script)`: wrap `sh -c '<script>'` for SSH; display it as
  `[nick] <script>`.
- `run`, `input(argv, bytes)` and `pipe(left, right)`: mutations, skipped in dry
  runs. `input` sends an already-read brief on stdin.
- `probe`: read-only, including in dry runs; nonzero exit returns `None`.
  `query` is a probe that errors on nonzero exit.
- `escalate(home)`: host-side prelude defining `$S cmd` for root execution and
  `$SI cmd` for the same operation with stdin.

Default SSH appends `-F <config root>/.ssh/config` when present, after
`FAIL_FAST` (connect timeout and keepalives). Do not add BatchMode: a login may
need a password. `$AKAO_SSH` replaces the whole command, including these
options. Docker's PATH wrapper does not yet add `FAIL_FAST`; adding it requires
updating doctor's `ssh -G` comparison and refreshing installed wrapper copies.

### state.rs — `State` and `Host`

`Host.validate()` requires absolute, normalized paths (no `//`, `.` or `..`),
no tabs and valid shlex for `rest`. Init compares paths with Docker's normalized
mount sources. Join paths onto `Host::home()` without a trailing slash.

`parse_hosts` / `format_hosts` encode the TSV columns
`nick model_path docker_sock host_home rest`; `-` selects a default.
Images are not a column: old rows with an image second fail with a migration
message. `Host.rest_args()` parses extra Docker arguments with shlex; init
appends them after its fixed skeleton and before the image.

### init.rs — worker setup

The eleven ordered steps and flags are documented in
[the init reference](README.md#akao-init-nick-name---image-tag). Preserve these
implementation constraints:

- Unless `--skip-setup`, validate the shippable checkout before step 1.
  Probe SSH config, GPU vendor, Docker and container state before host mutation.
  No AMD `/dev/kfd` or NVIDIA `/dev/nvidiactl` means failure.
- Distinguish an absent container from an unreadable Docker daemon. Diagnose a
  definitely stopped daemon and print its start command; never start it.
- Inspect an existing container's ID, image, workdir, mounts and environment.
  Adopt its image/root only when compatible with the request. Reject image,
  week, artifact-root, year and mount conflicts before host writes, including
  mounts that cover the root.
- Step 5 creates or corrects the `ssh://<nick>` Docker context and selects it.
  Step 6 reuses a running container, starts a stopped one, and rejects other
  states or an ID changed since inspection.
- Step 8 pipes `git bundle create - --branches --tags` into the worker.
  `repo_sync_script` clones initially with the console's origin; later it fetches
  into `refs/remotes/console/*`. It fast-forwards only clean, behind `main`.
  Preserve worker commits, edits and other branches; inability to advance them
  is nonfatal. Bundles support unpushed console commits and offline boxes.
- The architecture-specific static binary is piped separately into the clone's
  `oaka/bin/oaka`. Step 9 runs setup from that clone, routes the gateway through
  `agent_greenhouse.sh` when needed, and links oaka. Missing sgl-eval or rustup
  installation only warns; mirrored images may reject pip.
- Step 10's `infx_sync_script` clones or fetches/checks out origin's latest
  `main`, from any branch or commit, unless uncommitted work or unique local
  `main` commits would be lost. A failed fetch warns. `--keep-infx` instead
  verifies an existing checkout and reports HEAD without changing it.
  This step is not skipped by `--skip-setup`.
- Step 11 runs the worker's doctor read-only and nonfatally, with a legacy
  `/<year>/oaka/bin/oaka` fallback if the worker has no clone.

`--skip-setup` skips steps 3, 7, 8 and 9. Init starts no agent or container tmux;
`akao open` starts the interactive worker in the console's tmux.

`DOCKER_RUN_SKELETON` defines AMD creation defaults:

```text
--rm --init -d --privileged --ulimit nofile=1048576 --network=host
--device=/dev/kfd --device=/dev/dri --group-add video --cap-add=SYS_PTRACE
--security-opt seccomp=unconfined -e PYTHONPATH= -e LANG=C.UTF-8 -e LC_ALL=C.UTF-8
-e TERM=tmux-256color --ipc=host --shm-size=32g
```

`NVIDIA_RUN_SKELETON` uses the GB300 creation defaults:

```text
--rm --init -d --gpus all --network=host --ipc=host --shm-size=32g
--ulimit memlock=-1 --ulimit stack=67108864 --cap-add SYS_NICE
-e PYTHONPATH= -e LANG=C.UTF-8 -e LC_ALL=C.UTF-8 -e TERM=tmux-256color
```

Host `rest` arguments append; `--entrypoint sleep <image> infinity` overrides
image entrypoints, and `--init` reaps orphans. Existing containers retain their
creation settings. Mounts, workdir, environment and setup steps 7–11 are shared.
See [entrypoint removal](accident_story.md#image-entrypoint).
On NVIDIA, step 7 retries apt over HTTPS because the trays block port 80.

Mount sources come from the host row: models to `/model`, the Docker socket to
`/var/run/docker.sock`, `<host_home>/<year>` to `/<year>` and the container home
to `/root`. The root must lie under the persistent `/<year>/` mount.
`AKAO_REPO_ROOT=/root/akao-workflow` names `state::WORKER_REPO`.
`init::run` returns the adopted root in its `Plan`, which mirror uses.

### mirror.rs and dashboard.rs — source selection and evidence

`Repo` reads local InferenceX content through git (`rev-parse`, `ls-tree`,
`show`) at `--rev`, never from the working tree. These numerous local,
read-only calls bypass `Runner`. `entries` parses `*master.yaml` under
`configs/`; `select` matches normalized prefix terms and prefers the unique
match with the fewest name parts.

`Entry::problems` rejects unsupported workloads. Host KFD architecture must
match `Entry::arch`; probe values carry `OAKA_GFX=` so login banners cannot
masquerade as topology. `init::run` gets the selected image, then mirror sends
`MIRROR.md`, `entry.yaml` and `recipes/` to
`mirror/<entry>@<sha12>/` under the actual artifact root.

`recipe_files` reproduces launcher lookup: scenario-specific framework script,
then GPU default, including `deprecated/`, then files outside all scenario
directories; never a different scenario. It includes setup scripts referenced
by srt recipes. `recipe_facts` labels unsupported translation details rather
than rejecting them: the worker interprets the recipe. Without a nick, mirror
only lists matches or prints the brief.

`--dashboard` replaces the source, not initialization/delivery.
`Source` carries the tree, entry, image and evidence. `dashboard::crawl` uses
curl and prints every public API URL; reads also run under `--dry-run`:

- `views/options`: model display names; `availability`: named curves.
- `benchmarks`: rows grouped into runs by GitHub Actions run and image, newest first.
- `workflow-info`: `head_sha`, changelog config keys and PR.
- `server-log`: actual arguments for each distinct server.

The selected commit's `{sha}` tarball (`infx_snapshot`) is extracted into a
scratch directory for `Repo::snapshot`. Use the changelog's config key, falling
back to the curve's, and the image that actually ran. Row IDs may be strings;
numeric values may be strings or numbers (`dashboard::n`). `entry_root`
supports mid-2026 `.github/configs/` trees with top-level `benchmarks/`.

### cp.rs — path-preserving copies

The [copy reference](README.md#akao-cp-src-dst) owns address syntax and examples.
Keep README, CLI help and the controller skill leading with `nick:` / `:`,
which preserve the source path. `same_path_parent` derives the parent;
same-host copies and local sources outside `/<year>/` are refused in this form.
Explicit destinations, including `..`, pass through unchanged.

Implementation is `tar -C <parent> -czf - <basename> | tar ... -xzf - -C <dst>`,
wrapped in SSH for remote sides. Remote reads and writes use `escalate`,
including root-only artifacts. Local operations do not use sudo. Extraction
overwrites files, never deletes other destination content, and places the
source basename inside the destination directory (`cp -a` semantics).

### task.rs, open.rs, rm.rs — worker lifecycle

These commands use `docker -H ssh://<nick>` without changing the current
context. `task` locks the worker-root directory while checking a number and
creating its directory. Bash keeps fd 9 open; Python's fcntl lock on that shared
open file description remains until the script exits. The separate preview is
not a reservation, so creation rejects a number taken since preview.

`open::window_command` builds one `tmux new-window` command and passes
`AKAO_CONFIG_ROOT`; `$AKAO_REPO_ROOT` remains for expansion in the worker shell.
Its read-only Python /proc probe compares canonical cwd for known live agents,
ignores Codex app-server daemons and returns only PIDs. Probe errors fail the
launch; `--force` skips that advisory check. This snapshot is not a writer lock.
`rm` acts by container ID, treats failed stop/remove as a possible `--rm` race
until `ps -a` proves absence, and removes a home only after checking every
container's bind mounts.

## akao design invariants

Reasons are in [SPEC.md](SPEC.md#artifacts-and-transport).

- Use tar over SSH, not rsync. Merge, never mirror: no `--delete`.
- Remote extraction requests `root:root`. Escalation uses root directly,
  otherwise passwordless `sudo -n`, otherwise a Docker-group helper, otherwise
  the login account (fail clearly when it lacks access). Never prompt for sudo.
- The helper is `ubuntu:24.04`, `--rm`, no network or logging, with only
  `host_home` mounted at its own path. All host write paths stay under
  `host_home`. `$S` must not consume stdin; `$SI` handles tar streams.
- Docker's SSH transport finds only `ssh` on PATH. `utils/ssh`, installed ahead
  of `/usr/bin`, supplies the same config-root resolution and `-F` as akao.
  Install it both on the console and in `container_home/.local/bin/ssh`.
  Doctor checks effective `ssh -G` output and warns about stale copies.
- SSH config may define a login shell (`RemoteCommand`, `RequestTTY force`).
  `exec::NO_LOGIN_SHELL` and the wrapper disable it for command calls, including
  Docker's `dial-stdio`. Remote paths use `hosts.tsv`'s `host_home`, never
  the login shell's `$HOME` or `~`.
- Every init step checks and reuses existing state.

<a id="oaka"></a>
## oaka invariants

[oaka/README.md](oaka/README.md) owns the user reference;
[SPEC.md](SPEC.md#measurements) owns rationale.

### Compilation and interfaces

- **Scripts are the product.** `compile` emits standalone scripts that never
  call oaka; `run` execs `scripts/run_all.sh`, preserving Bash signals and exit
  codes. Never interpret the plan inside `run`.
- Remove only scripts whose second line carries the `Generated by oaka` marker.
- `step.sh [label]` is one measurement; `run_all.sh` handles the plan, stack,
  per-revision steps or bisect. Exit codes remain 0 success, 3 gate failure,
  2 single-run stack install failure, 1 other failure, 130 Ctrl-C. Revision-list
  runs retain per-step statuses and exit 1 if any step fails. Incomplete trace
  capture is a gate failure; a hard profiler/probe failure is exit 1. `bisect_step.sh` maps
  results to git's 0/1/125 and aborts with 128 if numbers cannot be recorded.
- `check --json` and `doctor --json` field names are an agent-facing contract:
  add fields, do not rename them. Human-readable messages may change.
- Python templates use `{% raw %}`. `{#` starts a Jinja comment, so use Bash
  `${PIDS[*]}` forms rather than `${#...}`.

### Plans, profiles and servers

- Client policy is not a plan knob. `fixed-seq` calls InferenceX's own
  `python3 -m infx.bench fixed-seq point`; only ISL/OSL, concurrency, range ratio
  and repeats vary normally. Other changes require `off_spec` and `OFFSPEC`
  result names.
- Oaka owns model, TP and port flags in every engine's spelling
  (`RESERVED_ARGS`), plus `HIP_VISIBLE_DEVICES` or NVIDIA
  `CUDA_VISIBLE_DEVICES` / `CUDA_DEVICE_ORDER=PCI_BUS_ID`.
  `plan::Machine::visible_devices` follows nvidia-smi numbering.
  TP is the profile's pinned `tp`, otherwise the plan's GPU count.
- A traced server also gets `plan::PROFILER_ENV` (`SGLANG_PROFILE_V2=1`) and
  `TRACE_ADMIN_KEY` for `/start_profile`; conflicting plan/profile values fail.
- `Engine` (sglang, vllm, atom) owns command, fixed-argument spelling, cache
  variable and readiness: SGLang's log line, otherwise HTTP `/health` = 200.
  Keep overlays, targets, clients, ports and teardown engine-neutral.
  A new engine needs an `Engine` variant, runtime stand-in, `stack.sh.j2`
  guard pattern and reference documentation.
- A PD profile expands one plan server into SGLang prefill/decode processes
  and a router on the plan port. `Server::pd_servers` uses names such as
  `<name>.prefill0` (plan names exclude dots); `port_slots` reserves extra
  lockfile slots. Resolve roles alongside profiles so child and plan overlays
  win. Oaka owns `PD_RESERVED_ARGS` / `ROUTER_RESERVED_ARGS`, including
  abbreviations. `step.sh` starts routers after their servers and tests a
  one-token `POST /generate`, not merely router health.
- Child profiles and plans overlay `[env]` / `[args]` in order; `false` removes
  inherited entries. `profile save` writes only that delta.
- A recipe file owns its `[variant.<name>]` tables, selected as `<recipe>:<name>`.
  `Library::resolve` applies each ancestor's top level and composed variant
  tables (`from`); variants inherit by name, but a file serves only those it
  declares. `check_conflicts` rejects conflicting composed keys unless the
  composing variant explicitly resolves them. Preserve
  `Library::find` support for legacy `<recipe>-<variant>` names.
- Library files are self-contained: profile references use `extends` within
  the library; provenance is comments, never external-path dependencies.
- Profile `arch` targets accept legacy strings or `[arch, rocm]` pairs with
  `*` wildcards. Keep `sys::rocm`, `Target::fits_*` and the standalone
  `server.sh` Python `fits()` check consistent.
- Ports are random free selections in 29900–30100 excluding 30000, then pinned
  in `plan.lock.toml`, even if busy at recompile. Selection sees listeners, not
  future plans; briefs must pin distinct ports for workers sharing a host.
  There is no host-wide claim registry.

### Server ownership and caches

- `step.sh` records PID/start time/UID/session/group before server exec.
  The generated stdlib `server_processes.py` validates ownership and signals
  through pidfds, never unverified PIDs or process-group IDs.
- TERM only the validated leader: group TERM reaches SGLang's scheduler first and
  appears as a crash ([group TERM](accident_story.md#runtime-group-term)).
  After 60 seconds, KILL surviving owned group members,
  including children whose leader has died; allow another 60 seconds for GPU
  driver cleanup in D state. SGLang can ignore TERM during startup, so the
  timed KILL is necessary.
- Reused or unknown identities fail cleanup without bare-PID/group signals.
  Name survivors and their states. Unverified cleanup fails an otherwise
  successful step with exit 1 and retains caches and `logs/.server_ownership.*`.
- The helper disables Python site hooks, validates its launching parent,
  bounds pre-exec acknowledgement, and restores default SIGPIPE/SIGXFSZ before
  exec. A bootstrap without `.go` cannot exec: send `.stop` and reap with
  `wait`; keep it as a shell job until acknowledgement, then `disown`.
  Failure to reap means unverified cleanup. Linux Python pidfd APIs are
  required and checked by doctor.
- The logging `tee` ignores INT so Ctrl-C cannot make cleanup die of SIGPIPE
  ([Ctrl-C/tee](accident_story.md#runtime-ctrl-c-tee)).
- Each `server.sh` empties its own Triton, XDG and engine caches before
  applying plan environment overrides. `compile::cache_dir` places them at
  `<root>/misc/<relative plan path>/cache_<name>/`, falling back to step
  `logs/` outside an artifact root. `step.sh` removes them after verified
  teardown unless `keep_caches = true`.

### Traces, stacks and test isolation

Stack design reasons are in [SPEC.md](SPEC.md#source-stacks).

- Trace policy lives in `trace_point.py.j2` and `trace_probe.py.j2`: wrap
  InferenceX's in-process client/hook and arm captures at 50–85% completion.
  Policy changes need a runtime test against the stand-in scheduler/profiler
  in `oaka/tests/run_all.rs`.
- `stack.sh` mutates the venv. Refuse while any serving engine runs; never
  reset tree files before install or fetch revisions. Modified tracked files
  block checkout. Restore only recipe-declared `restore` files, including on
  exit; verify import path and git HEAD, not `__version__`.
  See [blanket reset](accident_story.md#stack-blanket-reset).
- `clean.paths` uses unquoted globs for deletion, so `stack::clean_path` must
  bound them. Tree globs delete only ignored paths containing no tracked file.
  See [glob overreach](accident_story.md#stack-clean-glob).
- Tests starting servers hold `SERVERS` shared; tests running `stack.sh` hold
  it exclusively. `OAKA_STACK_STATE` isolates locks/markers from the real venv.
  Sandboxes remove `AKAO_ARTIFACT_ROOT` unless a case explicitly sets it.
- Environment overrides are documented in the oaka reference: `OAKA_LIB`,
  `OAKA_INFX`, `OAKA_GPUS`, `OAKA_ROCM`, `OAKA_STACK_STATE`, plus akao's
  `AKAO_ARTIFACT_ROOT`.

## Runtime test lessons

- Test generated Bash, not only Rust rendering. Extend runtime stand-ins for
  behavior changes ([group TERM](accident_story.md#runtime-group-term),
  [Ctrl-C/tee](accident_story.md#runtime-ctrl-c-tee),
  [stale summaries](accident_story.md#runtime-stale-summary)).
- Parallel tests use OS ephemeral ports outside oaka's allocation range.
- Noninteractive-shell background jobs inherit ignored SIGINT; test Ctrl-C in
  a new process group with default SIGINT, as `run_all.rs` does.
- Engine flags change across versions; a previously valid profile can fail
  argparse. `run_all.sh` prints the log tail for diagnosis.
- On the console, Docker may default to a remote context. Bind mounts refer
  to daemon-host paths, not console-container paths; use `--context default`
  and `docker cp` for console-local container tests.

## Adding a subcommand

For akao:

1. Add `mod <name>;` and a `Cmd::<Name>` variant in `main.rs`.
2. Implement `akao/src/<name>.rs`, using `Runner` for subprocesses.
3. Dispatch from `run()` with a `Runner`.
4. Add module unit tests and binary integration tests in `akao/tests/`.

For either tool, a new prerequisite (environment variable, path or external
tool) needs a doctor check and test that names the remedy.

For oaka:

1. A new client needs a `ClientSpec` variant and `check_plan` validation in
   `plan.rs`, a template, a `compile.rs` render arm and a `draft.rs` block.
   Expose only intended variables, not the benchmark's fixed policy.
2. Test rendering with `bash -n` on every script; add runtime coverage and a
   stand-in in `oaka/tests/run_all.rs`. Document plan fields in the reference.
3. A swappable package is a `stacks.toml` entry, not new Rust code. Use the
   user's recipe or rocm.Dockerfile, with deviations documented as comments.
   Supply per-architecture `[<pkg>.install]` recipes where needed, `restore`
   for edited files, `pythonpath` for image-provided PYTHONPATH packages and
   cache-only `clean` entries. Keep packages in dependency order.

## Backlog

- Recover legacy `/<year>/oaka/profiles` and their missing `extends` parents with path-preserving `akao cp`, then commit them before deleting old copies; add `akao lib pull <nick>` only if manual recovery proves substantial.
