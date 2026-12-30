# akao-workflow

Two CLI tools control worker containers on remote Linux hosts from a **controller
console**:

- `akao` runs on the controller console and manages workers, briefs and artifact copies.
  This README covers its usage and deployment.
- `oaka` runs inside a worker container and compiles benchmark plans into standalone
  scripts. See the [worker reference](oaka/README.md#workflow).

The controller console is distinct from the remote host, its worker containers and
the user's laptop, whose helper serves callbacks through a tunnelled port.
[Roles](CLAUDE.md#the-roles),
[artifact layout](CLAUDE.md#where-you-are) and
[local/remote delegation](CLAUDE.md#local-and-remote-agents) have one shared contract
in `CLAUDE.md`. For code changes, use [DEVELOPMENT.md](DEVELOPMENT.md#build--test);
for `cargo test`, use the [hermetic checks](TEST.md#1-hermetic-cargo-test-30-s-no-gpu-no-network);
for GPU validation, use the [smoke test](TEST.md#2-real-gpu-smoke-2-min).
[SPEC.md](SPEC.md) records design reasons.

The primary build target is `x86_64-unknown-linux-gnu`. Static `oaka` builds target
`x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` (the ARM64 GB300 trays),
avoiding a dependency on the worker image's glibc. `akao doctor` checks console
prerequisites; `oaka doctor` checks worker prerequisites.

## Dev environment (the console)

Run `akao` from the controller console's checkout. `akao init` delivers a separate
clone and the hook-built static `oaka` to each worker. Set up once per console clone:

```bash
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl   # static oaka, any worker image
git config core.hooksPath .githooks              # enable the build hooks
cargo build --release -p akao
ln -sf "$PWD/target/release/akao" ~/.local/bin/akao
akao doctor                                      # the state: .state/ here, or $AKAO_CONFIG_ROOT
```

`~/.local/bin` must precede `/usr/bin` on PATH. It also holds the `ssh` wrapper that
makes Docker's `ssh://` contexts read akao's `.ssh/config`; `akao doctor` checks this.

After commits, `git am`, merges, pulls and rebases that replay commits, the build
hooks delegate to [`.githooks/post-commit`](.githooks/post-commit). After `reset` or
a rebase that only fast-forwards, run that hook yourself.
The delivery paths are:

| Component | Console location | Worker delivery |
|---|---|---|
| Release `akao` | `target/release/akao`, used through the symlink above | Console only |
| Static musl `oaka` | `oaka/bin/oaka` (x86_64) and `oaka/bin/oaka.aarch64` (ARM64 GB300), git-ignored | Init step 8 installs the matching binary in the worker's clone; step 9 links it onto PATH |
| `CLAUDE.md`, skills, `utils/`, oaka library (`oaka/profiles`, `oaka/suites`, `oaka/stacks.toml`) | Read in place from `$AKAO_REPO_ROOT` | Init step 8 updates the worker's own clone |

Workers receive updated `oaka`, committed skills and `utils/local_agent.py` only on
their next `akao init` without `--skip-setup`. Do not refresh a worker while it is
measuring: idempotent setup still changes its tools. `akao --version` and
`oaka --version` report their build commits. Only committed repository history
travels; `cargo build` alone updates `target/`, not the deployable `oaka/bin/`
copies. A failed hook build leaves the corresponding binary stale and reports
the failure.

## State

Console configuration lives in `$AKAO_CONFIG_ROOT` when set, otherwise in
`$AKAO_REPO_ROOT/.state`. This git-ignored directory holds private keys.
`akao config ls` and `akao doctor` report the config root in use.

| Path | Content |
|---|---|
| `config.toml` | `deploy_src` (default `/<year>`); `deploy_paths` (extra paths under `deploy_src` delivered to every remote host, empty by default); `infx_repo`; `infx_local` (console InferenceX clone used by `akao mirror`, default `/<year>/nocopy/InferenceX`); `infx_dashboard` and `infx_snapshot` (dashboard API and commit tarball URL used by `akao mirror --dashboard`) |
| `hosts.tsv` | One row per remote host: `nick model_path docker_sock host_home rest`. `-` means the default. Images are not stored here; `akao init --image` selects one. |
| `container_home/` | Home template, copied once per container to `<host_home>/container_home/akao_<name>` |
| `.ssh/` | `config` specifies host names, logins and `IdentityFile`s; akao passes it to SSH with `-F`. This directory also holds the private keys; `akao doctor` checks the referenced files. |

`CLAUDE.md`, skills, `utils/` and oaka are delivered from the repo, not through
`deploy_paths`. Work year and week are derived from today's ISO year and week, not
stored in configuration; `2026` and `ww41` are examples.

`$AKAO_REPO_ROOT` (default `/root/akao-workflow`) identifies the checkout. Agents
read orientation and role skills in place. Every worker receives its own clone
under `/root` in init step 8; repository files are not copied under `/<year>`.

An agent's **artifact root** holds its numbered task directories or controller
records. The defaults are `/<year>/<week>/<name>` for a worker,
`/<year>/<week>/controller/<name>` for a named controller (`AKAO_CONTROLLER=<name>`),
and `/<year>/<week>/controller` for unnamed controllers. On the console,
`AKAO_ARTIFACT_ROOT` overrides that controller's path, not a worker's root.
Init pins each worker's own variable and root in its container. See the
[shared artifact layout](CLAUDE.md#where-you-are) for file placement.
Root drift across weeks: [week boundary](accident_story.md#1009-root-drift).

```bash
akao config ls
akao host add f19-11 --home /root/akao --model /mnt/raid/models
akao host add h21-4  --home /home/akao --model /data/models --sock /data/docker.sock \
                     --rest '--shm-size=64g -e HF_HOME=/model/hf'
akao host ls
akao host rm h21-4
```

`rest` appends arguments to the fixed `docker run` skeleton; it never replaces it.
The AMD skeleton includes `--rm --init -d --privileged`, device access, host
network/IPC and `--shm-size=32g`. The NVIDIA skeleton includes `--gpus all`, host
network/IPC, `--shm-size=32g`, memlock/stack ulimits and `SYS_NICE`. Both use `--init`
to reap orphaned worker processes. These settings apply at container creation;
init reuses existing containers with their original settings. The complete
skeletons are in the [init developer reference](DEVELOPMENT.md#initrs--worker-setup).

## `akao init <nick> <name> [--image <tag>]`

Create or refresh `akao_<name>` on remote host `<nick>`; choose a short purpose-based
name. A new container requires
`--image`; there is no per-host or global default. Refresh an existing worker with
`akao init <nick> <name>` to retain its image while rerunning setup, repository
delivery and InferenceX synchronization. If supplied for an existing container,
`--image` must match its current image; otherwise init fails and reports that image.

Init performs these steps in order:

1. Resolve the host nickname through `ssh -G`, detect AMD (`/dev/kfd`) or NVIDIA
   (`/dev/nvidiactl`) GPUs, and connect to the host's Docker daemon. A stopped
   daemon is reported with its start command; init never starts it. An existing
   container retains its image and artifact root and must mount `/<year>` and
   `/root` from the locations in `hosts.tsv`. Conflicting requests fail before
   host-side changes. NVIDIA workers use `--gpus all`; the remaining steps are shared.
   See [late validation](accident_story.md#init-late-validation).
   On ARM64 GB300 trays, keep `utils/agent_greenhouse.sh tunnel <nick>` running so
   worker agents can reach the AMD gateway through the console.
2. Create the artifact root under `<host_home>` and the host's
   `<host_home>/container_home` directory.
3. Deploy `deploy_paths` (empty by default) from `deploy_src` to
   `<host_home>/<year>` using tar. Files are owned `root:root`, symlinks are
   followed, and copies merge without deleting. Exclude `.git`, `.claude`,
   `__pycache__` and `*.pyc`.
4. Copy the home template unless that container's home already exists.
5. Create Docker context `<nick>` with `host=ssh://<nick>`, or update it if its
   endpoint differs; then select it with `docker context use`.
6. Create the container, start it if stopped, or reuse it if running.
7. In the container, run `apt install vim less docker.io git` unless all are present.
8. Deliver the worker's clone at `/root/akao-workflow` (`$AKAO_REPO_ROOT` in the
   container). The console's committed branches travel as a git bundle, including
   unpushed commits and requiring no network access. Clone on first delivery;
   thereafter fetch into `console/*`, including `console/main`, and fast-forward
   only when the worker is on `main`, clean and behind. Worker commits and edits
   are never moved. Install the matching static `oaka` beside the clone's library.
9. From the clone's `utils/`, run `install_gh.sh` only if gh is missing and
   `agent.sh --yes` only if `/root/.local/bin/claude` is not executable. Existing
   agents are not updated by refresh; use `agent.sh --codex-only` for an explicit
   Codex update. Install sgl-eval and rustup if missing (failures warn), and link oaka
   into `/usr/local/bin`.
10. Clone InferenceX into `/<year>/nocopy/InferenceX`, or update the host's shared
    checkout to origin's latest `main`. Leave it unchanged with a warning if the
    update would lose uncommitted changes or commits on its local `main`.
    `--keep-infx` instead verifies the existing checkout and reports its commit
    without fetching or changing it.
    See [client drift](accident_story.md#infx-client-drift).
11. Run `oaka doctor` in the worker and display GPU architecture, ROCm version
    (used for plan validation) and prerequisites. Doctor findings do not make init fail.

Mounts are model directory → `/model`, Docker socket → `/var/run/docker.sock`,
`<host_home>/<year>` → `/<year>`, and container home → `/root`. The artifact root
(`/<year>/<week>/<name>`, or `--artifact-root <dir>` under `/<year>/`) becomes both
the container's working directory and `AKAO_ARTIFACT_ROOT`. It remains stable for
`docker exec` and agents across week boundaries.
The mounted Docker socket exposes the host daemon, including other host containers.

Legacy containers without `AKAO_ARTIFACT_ROOT` use their configured working
directory as the root. To recreate one with a pinned variable, use
`docker --context <nick> rm -f akao_<name>` and init again. The `/root` and
`/<year>` bind mounts survive; changes inside the container's own filesystem do not.

Each step checks and reuses existing state, so rerunning init resumes a partial
setup. Host-side writes run as root when possible: directly for a root SSH login,
through `sudo -n` for a passwordless-sudo login, or through a temporary
`ubuntu:24.04` container when the login can use Docker (as on the GB300 trays).
The helper mounts only `<host_home>`. Otherwise writes run as the SSH login and
succeed only where it has access.
See [root-owned writes](accident_story.md#ww45-root-owned-writes).

Flags:
- `--dry-run`: run probes but print mutating commands without executing them.
- `--skip-setup`: skip steps 3, 7, 8 and 9; InferenceX synchronization still runs.
- `--keep-infx`: preserve an existing InferenceX checkout; fail if it is missing.
- `--force`: bypass the advisory refusal to refresh a worker with known serving
  or stack processes. A process snapshot does not establish that a worker is idle;
  the no-refresh-during-measurement rule still applies.
- `--week wwNN` or `--artifact-root <dir>`: select the worker's artifact root.

InferenceX is shared by all workers on a remote host. Use `--keep-infx` when
initializing another worker there during measurements.

Init starts no agent. `akao open <nick> <name>` opens the worker's `claude` in a
window of the controller console's tmux, visible beside the controller. The
[controller record procedure](skills/controller/SKILL.md#your-record--your-artifact-root)
defines how to record commands.
See the [deployment rationale](SPEC.md#worker-deployment).
Former resident-agent issues: [agent visibility](accident_story.md#1031-resident-agent).

## `akao mirror [<nick> [<name>]] --conf <terms>`

Prepare a worker for one InferenceX benchmark configuration: run init with the
entry's image and deliver a brief for the worker agent to translate into an oaka
profile and plan.

```bash
akao mirror --conf gptoss,mi355 --rev 4699ab81a^           # list: the vllm and ATOM entries
akao mirror --conf gptoss,mi355,atom --rev 4699ab81a^      # preview its brief
akao mirror m15-21 --conf gptoss,mi355,atom --rev 4699ab81a^ --week ww42   # bring it up
```

- Read entries from every `*master.yaml` under a `configs/` directory in
  `infx_local`, through git at `--rev` (default `HEAD`), not from its working tree.
  Retired entries remain in history: gpt-oss entries were removed on 2026-07-06.
  When no entry matches, the error lists commits that last touched the first term.
- `--conf` terms prefix-match parts of the entry name, runner, framework, model
  prefix, precision or model, ignoring case and `-`, `_`, `.`. A full entry name
  always works. Among multiple matches, select the unique entry with the fewest
  name parts: `gptoss,mi355,atom` selects `...-atom`, not `...-atom-mtp`.
  Otherwise list the matches.
- Refuse unsupported requests before host-side changes: multinode/disaggregated
  entries; frameworks other than `sglang`, `vllm`, `atom`; non-AMD or unknown-GPU
  runners; missing or mismatched host GPUs (from KFD topology); or an existing
  `akao_<name>` with a different image.
- Use the entry name as the container name unless `<name>` is supplied. Shared init
  flags (`--week`, `--artifact-root`, `--skip-setup`, `--keep-infx`, `--dry-run`) apply.
  Refresh uses init's advisory serving/stack refusal; `--force` bypasses that check.
  Keep the rule against refreshing during measurement, even with this override.
- Write the brief under the worker's artifact root at `mirror/<entry>@<sha12>/`:
  `MIRROR.md` records the entry, points, revision and reproduction limits (chat
  templates, client flags, data parallelism, per-point server overrides, setup
  scripts); `entry.yaml` preserves the entry text; `recipes/` contains its srt
  recipes and referenced setup scripts, or the launcher's selected legacy bash
  script with `benchmark_lib.sh`.
- Give the worker agent the `MIRROR.md` path. The
  [mirror-worker procedure](skills/worker/mirror-workers.md)
  covers translation and reporting.

### From the dashboard

`--dashboard` reproduces a run from the
[InferenceX dashboard](https://inferencex.semianalysis.com) without requiring a
local clone or a manually selected revision:

```bash
akao mirror --dashboard --conf mi355,vllm                                # its MI355X vllm curves
akao mirror --dashboard --conf gptoss,mi355,vllm                         # preview the brief
akao mirror n10-17 vllm_mirror --dashboard --conf gptoss,mi355,vllm      # bring it up
```

- `--conf` matches curve names composed from model key, precision, GPU, framework
  and variants (`gptoss120b-fp4-mi355x-vllm`, `...-mtp`, `...-agentic`), or display
  model names such as `gpt-oss-120b`.
- Mirror the curve's latest run by default; `--run <id>` selects another listed
  run, and `--date YYYY-MM-DD` selects data as of that day. A curve can contain
  multiple runs and images because the dashboard shows each sequence's latest
  run. Use the selected run's image and commit, fetching the latter as a GitHub
  tarball; the commit may belong to a PR branch absent from a clone of `main`.
- Add the run, PR and measured points to `MIRROR.md`: output tok/s in oaka's
  convention, per-GPU throughput, and median TTFT/TPOT. Include each distinct
  server's actual arguments from its stored log. Preserve rows in
  `dashboard/rows.json` and logs beside them.
- Read the public API with `curl` (`akao doctor` checks availability) and print every URL.

See the [mirror rationale](SPEC.md#recipes-and-mirrors).

## `akao cp <src> <dst>`

Copy a path between remote hosts, or between a remote host and the controller
console. Every host's `/<year>` tree is later merged by rsync into one superset.
Keep a copied artifact at **the same year-relative path as its source** so worker
roots remain siblings and copies merge with their originals. A destination of
`nick:` with no path preserves that layout:

```bash
akao cp h21-5:ww42/a0/0003_baseline f19-17:   # -> f19-17:ww42/a0/0003_baseline
akao cp h21-5:ww42/a0 f19-17:                 # -> f19-17:ww42/a0, beside f19-17's own roots
akao cp /2026/ww42/a0/0003_baseline f19-17:   # from this machine's /2026 superset, likewise
akao cp h21-5:ww42/a0/0003_baseline :         # -> /2026/ww42/a0/0003_baseline on this machine
akao cp n10-17:ww42/hello/0001_probe /tmp/    # -> /tmp/0001_probe on this machine
```

Worker `b0` on f19-17 can then read the copied root at `../a0/...` from its own
artifact root. `nick:` rejects local sources outside `/<year>/` and destinations
on the source host. A destination of `:` means the console's corresponding
`/<year>` path and accepts remote sources only.

- Addresses are `nick:rel-path` (relative to `<host_home>/<year>` on that host)
  or bare local paths (no colon) on the console. Explicit destination paths,
  including `..`, are used as supplied. Naming another worker's root, such as
  `f19-17:ww42/b0`, nests the copy inside it instead of preserving the merged layout.
- As with `cp -a`, the source basename is placed *inside* the destination
  directory, which is created if missing. Files are overwritten; nothing is
  deleted: merge, never mirror.
- Transfer uses `tar | ssh tar`. Remote reads and writes, including root-only
  worker artifacts, use `sudo -n` or init's Docker helper when available; writes
  are owned `root:root`. Otherwise they run as, and are owned by, the SSH login.
  `--dry-run` prints commands without copying.

See the [transport rationale](SPEC.md#artifacts-and-transport).

### SSH behavior

akao's default SSH command includes `-o ConnectTimeout=10 -o
ServerAliveInterval=15 -o ServerAliveCountMax=4`: connection establishment is
bounded by 10 s, and unanswered keepalives detect a lost connection in about a
minute. These settings do not limit a healthy command's runtime and override
per-host SSH configuration. `AKAO_SSH` replaces the entire command, including
these defaults (for example, `ssh -F ~/.ssh/other_config`). Docker's transport
still invokes the PATH `ssh` wrapper and does not inherit akao's timeout options.

A host entry may define a login shell with `RemoteCommand` and `RequestTTY force`,
for example to export another `HOME` on a shared account. `ssh <nick>` retains that
behavior; akao and Docker's transport disable it for command execution because SSH
rejects a command alongside `RemoteCommand`. Remote host paths come from
`hosts.tsv`'s `host_home`, never the login's `HOME`.

## Controller records: `akao record`

`akao record <desc> --why <text> [--run] [--dry-run] [-- <command>...]` writes the
next three-digit `NNN_<desc>.sh` under the console's artifact root. A root-directory
lock keeps concurrent allocations distinct; files and directories with `NNN_` count.
`--why` is one non-empty line stating why and who asked. Give the command after `--`,
or supply several lines on stdin. `--run` executes the record from its root;
`--dry-run` previews without reserving a number and cannot combine with `--run`.

The generated file stops at the first failure, preserves pipeline failures and
appends stdout/stderr to `NNN_<desc>.log` beside it, even when run later with Bash.
`--run` returns the record's exit code. Keep failed attempts and record each retry
under the next number. See [the recording rule](skills/controller/SKILL.md#your-record--your-artifact-root).

## Briefing and retiring workers: `akao task`, `akao open`, `akao rm`

These commands create a task directory, open its worker agent, and retire the
worker. The [controller skill](skills/controller/SKILL.md#the-workers-agent)
defines briefing and interactive-window ownership.

```bash
akao task h13-16 base1021_pd two_tp2_bench --brief brief.md   # -> /2026/ww43/base1021_pd/0002_two_tp2_bench/BRIEF.md
akao open h13-16 base1021_pd --cwd /2026/ww43/base1021_pd/0002_two_tp2_bench
akao rm h13-16 base1021_pd                                     # stop and remove akao_base1021_pd
```

### `akao task`

`akao task <nick> <name> <desc> [--brief <file>] [--number NNNN]` creates
`<root>/<NNNN>_<desc>`. The root is the container's `AKAO_ARTIFACT_ROOT`, or its
working directory if that lies under `/<year>/`. The number is one greater than
the highest four-digit number there (`0001` if none), unless `--number` selects
0001–9999. The number check and creation hold an exclusive worker-root lock;
an already-used number is rejected even for simultaneous different descriptions.
The preview is not a reservation: retry if another task takes its candidate before
creation. The lock uses Python 3's stdlib `fcntl` in the Linux worker. `--brief` copies a
console file into the directory as `BRIEF.md`. The final output line is
`task dir <path>`; `--dry-run` previews the operation.

### `akao open`

`akao open <nick> <name> [--cwd <dir>] [--continue | --resume <id>] [--session <s>] [--force]`
opens the worker's `claude` in a new tmux window named `<name>` on the console,
using the current tmux session or `--session`. It runs
`docker -H ssh://<nick> exec -it [-w <dir>] akao_<name> bash -lc 'exec claude --add-dir $AKAO_REPO_ROOT'`.
The login shell loads the gateway key, and the worker's `~/.bash_profile` also clears
its JIT and compile caches; see [Shells](CLAUDE.md#shells-non-login-unless-a-login-is-needed).
The window receives the console's `AKAO_CONFIG_ROOT` so Docker's SSH wrapper uses
the correct SSH configuration.

Before launch, a read-only process probe refuses a second live Claude/Codex agent
in the same canonical cwd, including directory aliases. `--force` bypasses this
advisory snapshot check; keep the no-two-writers rule and inspect orphaned agents
before resuming. It does not change the existing duplicate-window refusal.

Before launch, `akao open` makes a best-effort update to the worker's `~/.claude.json`,
setting `projects[<clone>].hasTrustDialogAccepted` while preserving other keys.
This handles "Adding a new directory" prompts with `--add-dir`
([trust prompts](accident_story.md#claude-add-dir-trust)). The worker must be running;
a duplicate window name is rejected. `--continue` resumes the directory's latest conversation;
`--resume <id>` resumes the specified conversation. The controller handles the
task folder's trust dialog and first message under the existing
[interactive-window rules](skills/controller/SKILL.md#the-workers-agent).

### `akao rm`

`akao rm <nick> <name>... [--home]` stops and removes containers by ID:
`stop -t 30`, then `rm` unless `--rm` already removed them; paused containers use
`rm -f`. It waits until Docker no longer lists each container. An absent container
is reported without error. Failure for one name does not skip the others, but
makes the command fail at the end.

Artifact roots under `/<year>` remain. `--home` also removes
`<host_home>/container_home/akao_<name>` (the clone, tools and agent history),
unless any host container mounts that directory, an ancestor or a descendant.
Console tmux windows remain; their `docker exec` ends with the container, and
tmux may retain a dead pane.

## Local Cursor and remote agents

The personal Windows Cursor can initiate headless SSH/Docker print-mode work.
The laptop agent servicing callbacks through a tunnelled port is the helper.
Delegation roles, exact targets, authorization and sessions follow
[the shared contract](CLAUDE.md#local-and-remote-agents); callbacks follow this section.
The local bridge's explicit `--session SID` maps to Claude's `--resume`;
choose `--session SID` or `--fresh` for each headless akao delegation.

The canonical bridge manual, `nocopy/cursor_with_remote_agent/SKILL.md`, lives on
that laptop. Its `scripts/cwra.py` provides `ask`, `agents`/`discover`, `mcp` and
`serve <subcommand>`. The standalone Python 3.10+ stdlib client is distributed here
as `utils/local_agent.py`; init delivers committed workflow files, not the bridge.
Remote agents need only this contract and the standalone client; they do not need
the laptop's bridge installation manual.
Each console handoff in `/root/.config/cwra/<port>/` supplies the client, auth.env
and a token-only file. Credentials follow [CLAUDE.md](CLAUDE.md#credentials).

Private runtime credential files are the storage exception, not journal artifacts.
Callbacks use `SRA_URL` with `SRA_TOKEN`, or `SRA_TOKEN_FILE` pointing to the private
token-only `token` file. The handoff's `auth.env` sets the URL and token-file path;
source it without echoing or shell tracing. Never source the token-only file or set
`SRA_TOKEN_FILE` to `auth.env`. Pass private paths, not contents. Bridge configs may
contain command/session placeholders, not credentials. If credentials are missing,
ask; do not search the disk for them.

### Callbacks to the helper

The helper's reverse-tunnelled mailbox may listen at `127.0.0.1:<port>` on the
named host. The pipe only carries ordinary-language jobs; the helper on the
laptop interprets and performs them. Include every file, destination, rename,
link and requested action, plus origin host, container, task/cwd and
conversation ID in `--who` or the request. Use only the supplied endpoint/auth
path; report its absence rather than inventing another route.

The local bridge's `handoff --host H --container C --directory DIR` delivers
`local_agent.py`, `auth.env` and token-only `token` into that **exact container**.
Request a separate handoff for each recipient: a controller's private path
is not automatically visible inside workers.

```bash
source /private/path/provided/by/bridge/auth.env  # no echo or shell tracing
python3 "$AKAO_REPO_ROOT/utils/local_agent.py" ping
python3 "$AKAO_REPO_ROOT/utils/local_agent.py" ask --no-wait \
  --who "host=<host> container=akao_<name> task=<task-dir> session=<session-id>" \
  --file ./REPORT.md --file ./summary.xlsx \
  "put REPORT.md in the GPU group's shared folder and summary.xlsx in the Q4 notes; return both links"
python3 "$AKAO_REPO_ROOT/utils/local_agent.py" job <saved-job-id>
```

`--file` and `--pull /absolute/remote/path` are repeatable; `--pull` is a fetch
hint, not an upload. The delivered `/private/path/provided/by/bridge/local_agent.py`
also works without a workflow checkout.
MCP uses `python3 "$AKAO_REPO_ROOT/utils/local_agent.py" mcp` with
the same environment.

**Prevent callback deadlock:** if this remote turn is awaited by the same
laptop chat that must act as the helper, post with `--no-wait`
(MCP `wait: false`), return the job ID and end the remote turn. That chat
claims, progresses and finishes the job with `ok` or `fail`, then resumes
the exact remote session with the result. A caller may wait only when an
independent helper is actively servicing the mailbox.

`ping` proves transport, not active servicing. Only terminal `ok` is success;
`fail` is failure, while pending, running and timeouts are not success.
Save job IDs. After an interrupted/timed-out mutating ask, inspect the existing
job before retrying; never blindly repost it.

See the [role and callback rationale](SPEC.md#roles-and-knowledge).

## Deploying a controller

A controller is an agent on a Linux console that reaches the remote hosts
over SSH. It runs `akao`, opens worker agents in console tmux windows and records
its commands. The console may itself be a container. This section covers machine
setup; the [controller skill](skills/controller/SKILL.md) covers operating procedures.

Deployment draft (2026-10-10): items marked TODO(user) remain unresolved
environment-specific setup details, not completed setup instructions.

**1. Tools.** Install the Docker CLI (remote daemons only; no local daemon required),
OpenSSH client, git, tmux, Rust to build akao, and the Claude CLI. Static oaka builds
need `rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl`.
`utils/agent.sh --yes` installs Claude, Codex and `grok`, and adds an `AMD_LLM_API_KEY`
placeholder to `~/.bash_profile`. `grok` is Claude Code on xAI Grok (4.7 by default;
`GROK_MODEL=grok-4.6|grok-4.3`): the gateway serves Grok only as OpenAI chat completions,
so it starts a local LiteLLM proxy (pinned, in `~/.local/share/grok-proxy`) on
`127.0.0.1:4141`. Auto mode's safety check runs on Anthropic's server and cannot see Grok's
calls, so `grok` starts in auto mode with Claude Code's sandbox (bubblewrap and socat, which
`agent.sh` installs): plain commands run unprompted, writing only in the working folders and
reaching only the domains in `~/.local/share/grok-proxy/settings.json` (PyPI by default, not
GitHub). Package downloads and anything outside the sandbox still ask.
Add it to an existing install with `agent.sh --grok-only`. `gemini-neon` is the same on
Google Gemini 4 Neon (`GEMINI_NEON_MODEL=gemini-3.8-flash` for Flash): the gateway serves
Gemini only on its VertexGen path in Google's `generateContent` format, so its own proxy
(`~/.local/share/gemini-neon-proxy`, grok's venv) listens on `127.0.0.1:4142`, with the same
sandbox; add it with `agent.sh --gemini-only`. `agent.sh --codex-only` updates
Codex to the latest release and regenerates its model catalog, touching nothing else;
init skips `agent.sh` where `claude` exists. Supply the key under the
[credential rules](CLAUDE.md#credentials).
`utils/controller/Dockerfile` provides an Ubuntu 24.04 image with these tools
except Rust and Claude. TODO(user): document how the console container is
started and whether controllers need `gh` for their own fork pushes.
`safe_push.sh` runs in the worker and uses `gh` there, under the
[worker push procedure](skills/worker/tool-changes.md#commit--push-safely--scriptscommit_safelysh-scriptssafe_pushsh).

**2. Control plane.** Read `CLAUDE.md`, skills and `utils/` from this checkout.
Set `export AKAO_REPO_ROOT=<checkout>` unless it is `/root/akao-workflow`.
No control-plane copy under `/<year>` is needed: the library is `oaka/`, and
the post-commit hook builds `oaka/bin/oaka` there. Hosts initialized before
2026-10-10 may retain old copies under `/<year>` that their agents still load.
Reinitialized workers use their own clones; only workers without a clone fall
back to `/<year>/oaka`. Recover saved profiles with `akao cp` before removing
legacy control-plane copies.

**3. State.** Use the checkout's `.state/`, or set
`export AKAO_CONFIG_ROOT=<dir>` in the shell profile. Populate it with
`config.toml` (`akao config set ...`; all keys have defaults), `hosts.tsv`
(`akao host add ...`), `container_home/` and `.ssh/`. The home template must
include `.local/bin/ssh`, copied from `utils/ssh`. SSH configuration must name
keys by absolute path, such as `IdentityFile <config root>/.ssh/<key>`.
TODO(user): document how keys reach a new console.

**4. PATH.** Link akao onto PATH and install the SSH wrapper before `/usr/bin`;
Docker finds SSH through PATH, not shell aliases:

```bash
git clone <this repo> && cd akao-workflow
git config core.hooksPath .githooks
cargo build --release -p akao && ln -sf "$PWD/target/release/akao" ~/.local/bin/akao
cp utils/ssh ~/.local/bin/ssh && cp utils/ssh "${AKAO_CONFIG_ROOT:-.state}/container_home/.local/bin/ssh"
```

**5. InferenceX.** Clone it at `infx_local` (default
`/<year>/nocopy/InferenceX`) with enough history for revision-based mirrors:
`git clone https://github.com/SemiAnalysisAI/InferenceX.git`. Refresh that history
with `git -C ... fetch` as needed; revision-based mirror never fetches.
Dashboard mirrors do not require this clone.

**6. Controller name and artifact root.** Multiple controllers may share a console.
Set `AKAO_CONTROLLER=<name>` at launch (letters, digits, `.`, `_`, `-`; not all digits
or the reserved `repos`, `bin`, `misc`) so each
has its own record at `/<year>/<week>/controller/<name>/` and independent record
numbers. Unnamed controllers share `/<year>/<week>/controller/`.
`AKAO_ARTIFACT_ROOT=<dir>` overrides either default.
See the [artifact rationale](SPEC.md#artifacts-and-transport).

**7. Check and start.**

```bash
akao doctor                          # FAIL lines name their fix; tmux/claude/InferenceX are warnings
tmux new-session -s console -n controller 'bash'
utils/launch_agent.sh claude opus1   # in that window: controller opus1 on Claude Code
utils/launch_agent.sh codex sol1     # or controller sol1 on Codex (also grok, gemini-neon)
```

`utils/launch_agent.sh` wraps the `~/.local/bin` launchers in the current terminal. It sets
`AKAO_CONTROLLER`, creates the record root, and sends the first message, which assigns the role
under [role identification](CLAUDE.md#the-roles). Persistent memory is off. For Codex it probes
the gateway and picks `gpt62sol` or `gpt61sol` by the
[controller skill's rule](skills/controller/SKILL.md#engineers-your-team), with automatic
approval review; Claude Code starts in auto mode on the model saved by `/model`.
`--dry-run` prints the environment and command; `--resume <id>` continues a conversation;
`--help` lists the rest.
Select GPT-6.3-Astra explicitly with
`utils/launch_agent.sh --model gpt-6.3-astra codex general`; `utils/agent.sh` setup writes
its profile and matching gateway provider.
Worker agents open in this console tmux session; see the
[worker-agent procedure](skills/controller/SKILL.md#the-workers-agent).

### Coordinating engineer teams

One controller can run several [teams](skills/controller/teams.md). Each team
develops and reviews its own changes. The controller coordinates dependencies,
reads all team inboxes and integrates reviewed commits. An optional
[granter](skills/granter/SKILL.md) can resolve routine permission prompts for
designated engineers, including Grok and Gemini in a host harness.

## `oaka` (inside a worker)

Draft and edit a plan, validate it, then compile and run its standalone scripts:

```bash
oaka draft --profile gpt-oss-120b --gpus 7 --client gsm8k --client fixed-seq
vim plan.toml && oaka check && oaka run
```

See the [oaka workflow](oaka/README.md#workflow) and
[plan fields](oaka/README.md#plan-plantoml). Profiles, suites and `stacks.toml`
are beside the reference in `oaka/`; static-binary delivery is described in
[console setup](#dev-environment-the-console). [SPEC.md](SPEC.md) explains the design.
