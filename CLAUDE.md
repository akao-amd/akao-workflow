# akao-workflow

Two Linux CLI tools and the instructions for agents using them:
`akao` manages remote worker containers from a controller's console;
`oaka` compiles worker benchmark plans into standalone scripts.
`AGENTS.md` is a symlink to this file so Claude and Codex share the same guidance.

Every agent (controller, worker or engineer) reads this file at
`$AKAO_REPO_ROOT/CLAUDE.md`, then its role skill. Workers and engineers start
outside the checkout, so their opening brief must name this path. Read additional references only as needed:

- [README.md](README.md): akao commands and controller setup.
- [oaka/README.md](oaka/README.md): oaka commands, plans, profiles and suites.
- [DEVELOPMENT.md](DEVELOPMENT.md): builds, implementation and code invariants.
- [TEST.md](TEST.md): validation procedures and coverage.
- [SPEC.md](SPEC.md): intent, decisions and open designs.

## The roles

- **Controller:** works with the user and always coordinates. It runs akao,
  provisions and briefs workers, launches and briefs engineers, owns its team's
  assignments, integration and records, and transfers artifacts. It usually runs
  on the console, but may run anywhere, including a container. Read
  [skills/controller/SKILL.md](skills/controller/SKILL.md).
- **Worker:** deploys and runs GPU tasks in a container named `akao_<name>`,
  usually on a GPU host, from the controller's ordered requests or directly
  from the user. Read [skills/worker/SKILL.md](skills/worker/SKILL.md).
- **Engineer:** develops or reviews code, analyses and documents for a
  controller, in that controller's team record (formerly "developer" or
  "reviewer"). Read [skills/engineer/SKILL.md](skills/engineer/SKILL.md).
- **Helper:** an agent on the user's laptop (the personal Windows Cursor) that
  serves agents here through a reverse-tunnelled port, `127.0.0.1:<port>` on
  the named host, for work only the laptop can do, such as OneDrive. A helper
  exists only there: an agent elsewhere is never a helper, and a helper is
  never an engineer. It follows its bridge manual, not a role skill; see
  [Local and remote agents](#local-and-remote-agents).

Workers and engineers are subordinates of the controller that briefed them, or
of the user when the user briefs them directly. A helper answers to the user.
A role grants nothing by itself beyond its skill's defaults: GPUs, hosts, ssh,
Docker, helper scripts and pushes come from the brief's explicit grants.

Identify your role from the first matching signal:

1. The user's explicit role declaration wins. The former “syncer” role is
   controller; the former team “developer” and “reviewer” are engineers. A
   supplied controller name, or `$AKAO_CONTROLLER`, identifies its record
   directory.
2. An instruction to load the controller skill means controller.
3. An opening message from a controller naming your `akao_<name>` container
   means worker.
4. An opening message from a controller naming you as an engineer of its team,
   with a team record directory, means engineer.
5. Running on the user's laptop and serving a port on a remote host means helper.
6. If no signal resolves the role, ask the user before doing anything.

The laptop's Cursor may also start headless work here; the agent it addresses
takes the role its request assigns (controller or worker), not helper.

## Where you are

Each host has its own `<host_home>/<year>` tree, mounted as `/<year>` in its
workers (for example `/2026`). Workers on different hosts do not share files.

An agent's **artifact root** holds its numbered task directories:

- `$AKAO_ARTIFACT_ROOT` wins when set, regardless of the current week.
- Otherwise, a worker uses its container's configured working directory.
- A named controller uses `/<year>/<work_week>/controller/<name>/`; an unnamed
  controller uses the week's shared `controller/` directory. Pass a name given
  in the prompt to akao as `AKAO_CONTROLLER=<name>` if not already set.
- An engineer works in its directory of the controller's team record,
  `<controller root>/<NNN>_<team>/<engineer>/`; its brief names it.
- `akao init` pins a worker's root; a controller may also receive an explicit root.

```text
/<year>/<work_week>/<container_name>/<NNNN>_<description>/  worker task
/<year>/<work_week>/controller/<name>/<NNN>_<description>.sh  named controller record
/<year>/<work_week>/controller/<name>/<NNN>_<team>/<engineer>/ engineer's notes
/<year>/<work_week>/controller/<NNN>_<description>.sh         unnamed controller record
/<year>/<work_week>/local/<NNN>_<description>.sh              local serving record

<artifact root>/
  <NNNN>_<description>/    readable task artifacts: .md .html .sh .py .patch .toml .log .err .txt
                          plus oaka .csv/.json results and .trace.json.gz traces
  repos/<repo>/<purpose>/  clones, worktrees and unpacked source trees
  bin/<container_name>/   kept binaries, kernels, .so/.o files and wheels
  misc/                   other data, archives, dumps, images and compile caches
```

Keep all output under your artifact root, sorted as above. Task directories
belong to the user's journal (`akao-amd/script-journal`), which excludes
`repos/`, `bin/` and `misc/`; putting checkouts or builds in task directories
pollutes that journal. Every checkout goes in `repos/<repo>/<purpose>`, using
the repository's name and a short purpose; add a serial if occupied
(for example `repos/sglang/debug2`). Build inside the checkout.

A report may also be an `.html` file beside its `.md`, for tables and charts the
user reads in a browser. Keep it one self-contained file: inline CSS and SVG, no
scripts, fonts or images fetched from elsewhere, no credentials or private
configuration, and a few MB at most. It is a journal artifact like the `.md`.

A worker's active working directory is its numbered task directory, not the
artifact root. Do not write into sibling containers' directories, even if
visible. Write a report in your own task directory and let the controller
transfer it. Default to source-path-preserving cross-host copies; `akao cp`
also supports explicit destinations. Copies merge; never delete destination
content to mirror a source.

## Knowledge: the ledger and reading lists

The archive under `/<year>` is **cold evidence**. Curated knowledge lives in the
**ledger**: `2026/ledger/` in the journal (`akao-amd/script-journal`). Its `README.md`
defines claims, statuses and page rules; `decisions.md` holds the user's decisions,
in the user's words only.

- **Reading lists.** Every brief carries one, built by its controller without asking
  the user ([template](https://github.com/akao-amd/script-journal/blob/main/2026/ledger/templates/reading_list.md)).
  Read what it names. Open other `/<year>` paths only when the list allows them or a
  stated search is granted. A path cited inside a document is a locator, not
  permission: report it instead of opening it. Never grep the archive broadly to
  rebuild context; ask.
- **Read log and card.** Workers and engineers leave `READ_LOG.md` (what they opened
  beyond the list, and why) and, when a result is worth remembering, `CARD.md` in
  their task or engineer directory. The templates are beside the reading list's.
- **Only controllers write the ledger**, from a sparse clone at `/root/script-journal`
  ([The ledger](skills/controller/SKILL.md#the-ledger)). Workers and engineers never
  edit it.
- **Same path everywhere:** `/2026/X` on any host is `2026/X` in the journal and in
  the user's laptop copy. Cite evidence that way, with the origin host.

## Shells: non-login unless a login is needed

The user's `~/.bash_profile`, on the console and in every worker's home (copied from
the console's template), clears `~/.aiter ~/.cache ~/.triton ~/.flydsl` at login.
A login shell started beside running work deletes JIT kernels, compile caches and
downloaded datasets that a server, a build or another agent is using.

- Start extra shells non-login: `bash` or `bash -c '…'`; in a container,
  `docker exec … bash -c '…'`. Not `bash -l`, `su -`, `ssh localhost` or an empty
  tmux window.
- A tmux window or session given no command starts a login shell. Always give the
  command: `tmux new-window -n <name> -c <dir> '<agent command>; exec bash'`. The
  trailing `exec bash` is non-login.
- Use a login shell only when its profile is needed and nothing in that home is
  running, for example `akao open`, which needs the gateway key
  ([The worker's agent](skills/controller/SKILL.md#the-workers-agent)).
- If a task needs clean caches, the brief says so and names the directories.

## The repo: `$AKAO_REPO_ROOT`

Tools, skills and utilities share one repository, `akao-amd/akao-workflow`,
default `/root/akao-workflow`. The console delivers commits from its checkout.
Each worker has its own clone under `/root`; nothing from the control plane
is copied under `/<year>`.

`akao init` ships committed branches from the console as a git bundle, fetched
as `console/*`. It fast-forwards only a clean, behind `main`; worker edits,
commits and other branches are preserved. `--skip-setup` skips delivery.
Refreshing init also changes tools: do not refresh a measuring worker.

<a id="fixing-the-tools"></a>
## Fixing the tools (every role)

Fix bugs, misleading guidance and missing capabilities in `$AKAO_REPO_ROOT`
rather than accumulating task-local workarounds. Follow
[DEVELOPMENT.md](DEVELOPMENT.md) and its validation requirements.
Default to one focused commit per fix on `main`, with its test; follow an
explicitly requested branch/PR workflow instead when the user specifies one.

- **Controller:** commit in the console checkout; its post-commit hook builds
  the tools. Push only when the user asks.
- **Engineer:** commit in your own worktree or clone, never in the console
  checkout another agent uses. Hand over `git format-patch` output in your
  directory for the controller to review and apply.
- **Worker:** commit in your clone, then report which delivery path you used:
  - If the user requests a push and GitHub is reachable, rebase onto
    `origin/main` and push fast-forward only, never force. Follow the worker
    skill's procedure. Do not push Rust changes you could not build/test
    because cargo is missing; hand them over as patches.
  - Otherwise, write `git format-patch -1` (or `console/main..`) into the task
    directory. The controller reviews and applies it with `git am`.
    After the next init, `git rebase console/main` drops applied changes.
- **Saved profiles:** `oaka profile save` changes the checkout's `oaka/`
  library. Commit the recipe like any other fix.
- For a small, unrelated issue, note it in the report and continue the task.

## Upstream PRs (every role)

For PRs to upstream projects such as ROCm/aiter and sgl-project/sglang. The
first three points come from an AITER maintainer's review (2026-12-07).

- **Look before writing a kernel.** Search open PRs, drafts included. If one
  already does the job, contribute to it (for example, shapes or config rows)
  instead of adding a parallel kernel.
- **Prefer extending an existing kernel.** A PR that adds a kernel must
  explain in detail why no existing kernel works and why the existing one is
  not extended (for example, as a constexpr mode).
- **Tests reach what nothing else reaches.** Do not add configuration-checking
  tests (which row, tile or launch value gets selected). Add a test only for
  behavior the existing suites cannot reach, such as a corner case or a path no
  existing test selects, and say which in the PR body.
- **Public text is platform-free** (user rule). Bodies, commit messages, code
  comments and replies give relative results and the arch (for example
  `gfx1250`) only: no box or host names, firmware or MC configuration, power
  caps, partition modes, clocks, product-coded image tags, absolute timings or
  competitor numbers, and no internal names (bench dirs, request IDs, agent
  names). GitHub keeps edit history, so get this right before posting.
- **Draft status means something.** Say in the body why a PR is a draft. Close
  or withdraw a PR only with the user's agreement.

**Review from the project's perspective before filing.** Our own reviews once
confirmed only our goal (one model, one arch), and maintainers then found bugs
in other models and modes. Brief reviewers with the diff, not our conclusion,
and with the target repo's own review guidance:

- SGLang: `.claude/rules/` (for example `modify-component-must-read`,
  `unit-test-admission`, `no-getattr-defensive`, `kernel-benchmark`), the
  `.agents/skills/` those rules name (`env-var-conventions`,
  `large-class-style`, `write-sglang-test`, `kl-consistency-test`), and
  `docs/docs/developer_guide/` (contribution and quantization guides).
- AITER: `.claude/skills/review-pr/` (its `prompts/worker.md` checklist),
  `aiter-op-test`, `aiter-config-shape`, `.github/instructions/` and
  `CONTRIBUTE.md`.

Every review covers the blast radius: search all callers of each changed field
or symbol, name the model families and modes that share the touched path, and
flag any change of default behavior or numerics.

**Validate in proportion, by sampling.** Do not try to cover every arch, model
and mode; much hardware (MI300, booked MI350, MI450 without upstream CI) is not
at hand. Instead:

- Run the touched area's registered tests that our hardware can run, plus a
  few randomly sampled other models, modes or shapes from the blast radius.
- Prefer one simple check that could fail over many that cannot: a test must
  fail if the change were reverted, and its reference must not be a twin of the
  code under test.
- Where numerics change, add one small accuracy sample that matches the risk
  (for example, long context for attention numerics). Repeat on/off arms a few
  times and report the spread.
- State what was not covered (archs, models, modes) in the body rather than
  blocking on it; keep the PR a draft while a known gap matters.

## Credentials

Read credentials from the environment at use, for example `"$GH_TOKEN"`.
Never put literal tokens (including `GH_TOKEN` or `AMD_LLM_API_KEY` values),
keys or passwords in files, scripts, commits (including messages), tests,
prompts, briefs, records, reports or saved commands; mask retained output.
Claude Code saves approved commands verbatim in
`.claude/settings.local.json`, which once exposed a token. `.claude/` is ignored.

Never commit or ship the console's private config root (`$AKAO_CONFIG_ROOT`,
default `$AKAO_REPO_ROOT/.state`); it contains SSH keys and other private state.

Private runtime credential files are the storage exception, not journal
artifacts. Callbacks use `SRA_URL` with `SRA_TOKEN`, or `SRA_TOKEN_FILE` pointing
to a private **token-only** file. Bridge handoffs provide `auth.env` to set the
URL and token-file path; source it without echoing or shell tracing.
`SRA_TOKEN_FILE` must point to `token`, never `auth.env`.
Pass private paths, not contents. Bridge configs may contain command/session
placeholders, not credentials. If credentials are missing, ask; do not search
the disk for them.

## Local and remote agents

This shared contract applies to every role; role skills add their procedures.
The local side is the user's laptop: its Cursor delegates work here, and its
helper services callbacks.
The bridge's own manual, `nocopy/cursor_with_remote_agent/SKILL.md`, lives in
the local bridge's checkout on the personal Windows machine, not on the console
or in workers; remote agents do not need it. Its `scripts/cwra.py` provides
outbound `ask`, `agents`/`discover` (target inspection), `mcp` and
`serve <subcommand>`. Remote agents need only this section and the standalone
Python 3.10+ stdlib callback client, distributed here as `utils/local_agent.py`.
On the console, each bridge handoff is a directory
`/root/.config/cwra/<port>/` holding `local_agent.py`, `auth.env` and `token`.

### Delegation and conversations

- Address headless SSH/Docker print-mode work by **host + container + cwd**.
  Do not substitute another container or directory on the same host. Include
  the role, task, artifact root, expected report/result path and scoped grants.
- User/controller-scoped authorization persists across locations. Transport
  neither expands permission nor adds an approval gate; do not re-ask merely
  because work moved. Existing artifact, user-permission and interactive-tmux
  handoff rules still apply.
- Headless requests are separate from the user-owned interactive tmux agent.
  Never drive one conversation concurrently from both.
- Save the returned session ID. Resume with **`--resume <exact-id>`**;
  mentioning the ID does not resume it, and `--continue` selects the latest
  conversation. The local bridge's explicit `--session SID` maps to Claude's
  `--resume`; choose `--session SID` or `--fresh` for each akao delegation.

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

## Hand-off between agents

Write a report in your task directory; the controller passes its path to the
recipient. Role skills define the brief, progress and report procedures.

## Build & test

Before changing tools, read the relevant sections of
[DEVELOPMENT.md](DEVELOPMENT.md), including
[build and test](DEVELOPMENT.md#build--test), and use
[TEST.md](TEST.md) to select additional validation layers.
