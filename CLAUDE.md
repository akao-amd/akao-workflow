# akao-workflow

Two Linux CLI tools and the instructions for agents using them: `akao` manages remote
worker containers from a controller's console; `oaka` compiles worker benchmark plans
into standalone scripts. `AGENTS.md` is a symlink to this file, so Claude and Codex
share it.

Every agent reads this file at `$AKAO_REPO_ROOT/CLAUDE.md`, then its role skill. Workers
and engineers start outside the checkout, so their opening brief names this path. Read
other references only when needed: [README.md](README.md) (akao, controller setup, local
and remote agents), [oaka/README.md](oaka/README.md), [DEVELOPMENT.md](DEVELOPMENT.md)
(code), [TEST.md](TEST.md) and [SPEC.md](SPEC.md) (decisions and reasons).

## The roles

- **Controller:** works with the user and always coordinates. It runs akao, briefs
  workers and engineers, owns its team's assignments, integration and records, and
  transfers artifacts. It usually runs on the console, but may run anywhere, including a
  container. [Skill](skills/controller/SKILL.md).
- **Worker:** runs GPU tasks in a container named `akao_<name>`, from its controller's
  requests or directly from the user. [Skill](skills/worker/SKILL.md).
- **Engineer:** develops or reviews code, analyses and documents in its controller's
  team record. [Skill](skills/engineer/SKILL.md).
- **Helper:** the agent on the user's laptop (the personal Windows Cursor) that serves
  agents here through a reverse-tunnelled port, `127.0.0.1:<port>` on the named host, for
  work only the laptop can do, such as OneDrive. Only that agent is a helper, and it is
  never an engineer. It answers to the user and follows its bridge manual, not a skill.

Workers and engineers are subordinates of the controller that briefed them, or of the
user when the user briefs them directly. A role grants nothing beyond its skill's
defaults: GPUs, hosts, ssh, Docker, helper scripts and pushes come from the brief's
explicit grants.

Identify your role from the first matching signal:

1. The user's explicit declaration wins (former names: syncer = controller; team
   developer or reviewer = engineer). A supplied controller name, or
   `$AKAO_CONTROLLER`, identifies its record directory.
2. An instruction to load the controller skill means controller.
3. A controller's opening message naming your `akao_<name>` container means worker.
4. A controller's opening message naming you an engineer of its team, with a team
   record directory, means engineer.
5. Running on the user's laptop and serving a port on a remote host means helper.
6. Otherwise ask the user before doing anything.

Headless work the laptop's Cursor starts here takes the role its request assigns
(controller or worker), not helper.

## Where you are

Each host has its own `<host_home>/<year>` tree, mounted as `/<year>` (for example
`/2026`) in its workers. Hosts do not share files.

Your **artifact root** holds your numbered task directories:

- `$AKAO_ARTIFACT_ROOT` wins when set, regardless of the current week.
- A worker otherwise uses its container's working directory (`akao init` pins both).
- A controller uses `/<year>/<work_week>/controller/<name>/` when named (pass the name
  to akao as `AKAO_CONTROLLER=<name>`), otherwise the week's shared `controller/`.
- An engineer works in its directory of the team record, named by its brief.

```text
/<year>/<work_week>/<container_name>/<NNNN>_<description>/  worker task
/<year>/<work_week>/controller/<name>/<NNN>_<description>.sh  named controller record
/<year>/<work_week>/controller/<name>/<NNN>_<team>/<engineer>/ engineer's notes
/<year>/<work_week>/controller/<NNN>_<description>.sh         unnamed controller record
/<year>/<work_week>/local/<NNN>_<description>.sh              local serving record

<artifact root>/
  <NNNN>_<description>/    readable task artifacts: .md .html .sh .py .patch .toml .log .err .txt
                          plus oaka .csv/.json results and .trace.json.gz traces
  repos/<repo>/<purpose>/  clones, worktrees and unpacked source trees (serial if taken: debug2)
  bin/<container_name>/   kept binaries, kernels, .so/.o files and wheels
  misc/                   other data, archives, dumps, images and compile caches
```

Keep all output under your artifact root, sorted as above, and build inside the
checkout. Task directories belong to the user's journal (`akao-amd/script-journal`),
which excludes `repos/`, `bin/` and `misc/`: checkouts or builds in a task directory
pollute it. An `.html` report beside its `.md` is a journal artifact too: one
self-contained file (inline CSS and SVG; no fetched scripts, fonts or images; no
credentials or private configuration), a few MB at most.

A worker works in its numbered task directory, not the artifact root. Never write into
another agent's directories, even if visible: write your report in your own task
directory and let the controller transfer it. Copies preserve source paths by default
and merge; never delete destination content to mirror a source.

## Knowledge: the ledger and reading lists

The archive under `/<year>` is **cold evidence**. Curated knowledge lives in the
**ledger**, `2026/ledger/` in the journal: its `README.md` defines claims and statuses;
`decisions.md` holds the user's decisions, in the user's words only.

- **Reading lists.** Every brief carries one, built by its controller without asking the
  user ([template](https://github.com/akao-amd/script-journal/blob/main/2026/ledger/templates/reading_list.md)).
  Read what it names. Open other `/<year>` paths only when the list allows them or
  grants a stated search. A path cited inside a document is a locator, not permission:
  report it instead of opening it. Never grep the archive broadly to rebuild context; ask.
- **Read log and card.** Workers and engineers leave `READ_LOG.md` (what they opened
  beyond the list, and why) and, when a result is worth remembering, `CARD.md` in their
  task or engineer directory. The templates are beside the reading list's.
- **Only controllers write the ledger**, from a sparse clone at `/root/script-journal`
  ([The ledger](skills/controller/SKILL.md#the-ledger)). Workers and engineers never edit it.
- **Same path everywhere:** `/2026/X` on any host is `2026/X` in the journal and in the
  user's laptop copy. Cite evidence that way, with the origin host.

## Shells: non-login unless a login is needed

The user's `~/.bash_profile`, on the console and in every worker's home, clears
`~/.aiter ~/.cache ~/.triton ~/.flydsl` at login. A login shell started beside running
work deletes JIT kernels, compile caches and downloaded datasets that a server, a build
or another agent is using.

- Start extra shells non-login: `bash` or `bash -c '…'`; in a container,
  `docker exec … bash -c '…'`. Not `bash -l`, `su -`, `ssh localhost` or an empty tmux window.
- tmux given no command starts a login shell. Always give the command:
  `tmux new-window -n <name> -c <dir> '<agent command>; exec bash'` (the trailing
  `exec bash` is non-login).
- Use a login shell only when its profile is needed and nothing in that home is
  running, for example `akao open`, which needs the gateway key
  ([The worker's agent](skills/controller/SKILL.md#the-workers-agent)).
- If a task needs clean caches, the brief says so and names the directories.

## The repo: `$AKAO_REPO_ROOT`

Tools, skills and utilities share one repository, `akao-amd/akao-workflow`, default
`/root/akao-workflow`. The console delivers its committed branches: each worker has its
own clone under `/root`, updated by `akao init` without moving the worker's own work
([init](README.md#akao-init-nick-name---image-tag)). Nothing from the control plane is
copied under `/<year>`.

<a id="fixing-the-tools"></a>
## Fixing the tools (every role)

Fix bugs, misleading guidance and missing capabilities in `$AKAO_REPO_ROOT` rather than
accumulating task-local workarounds, following [DEVELOPMENT.md](DEVELOPMENT.md) and its
validation requirements. Default to one focused commit per fix, with its test; follow an
explicitly requested branch/PR workflow instead. Push only when the user asks. For a
small, unrelated issue, note it in the report and continue the task.

- **Controller:** commits on `main` in the console checkout; its hooks build the tools.
- **Engineer:** commits on its own branch in its own worktree or clone, never in a
  checkout another agent uses, and hands over the branch or `git format-patch` output
  in its directory: a range such as `main..`, `-1` only for one commit.
- **Worker:** commits on `main` in its clone and hands over a patch in its task
  directory, or pushes when the user asks ([worker skill](skills/worker/SKILL.md)).
- **Saved profiles:** `oaka profile save` changes the clone's `oaka/` library; commit
  the recipe like any other fix.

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

Read credentials from the environment at use, for example `"$GH_TOKEN"`. Never put
literal tokens (including `GH_TOKEN` or `AMD_LLM_API_KEY` values), keys or passwords in
files, scripts, commits (including messages), tests, prompts, briefs, records, reports
or saved commands. Claude Code saves approved commands verbatim in
`.claude/settings.local.json` (git-ignored), which once exposed a token. Never save
unfiltered environments (`env`, `/proc/<pid>/environ`, `docker inspect`). Replace an
exposed value with `<masked>` in artifacts you may write; report locations you cannot
edit and keys to rotate.

Never commit or ship the console's private config root (`$AKAO_CONFIG_ROOT`, default
`$AKAO_REPO_ROOT/.state`); it contains SSH keys and other private state.

Callback credentials are private runtime files, not journal artifacts: pass their
paths, never their contents ([callbacks](README.md#local-cursor-and-remote-agents)). If
credentials are missing, ask; do not search the disk for them.

## Local and remote agents

The user's laptop (personal Windows Cursor) delegates headless work here, and its
helper services callbacks through `utils/local_agent.py`. Read the full contract in
[README](README.md#local-cursor-and-remote-agents) before posting a callback. For every role:

- Headless SSH/Docker print-mode work is addressed by **host + container + cwd**; never
  substitute another container or directory on the same host. The request carries the
  role, task, artifact root, expected report path and scoped grants.
- Authorization travels with the task: transport neither widens a grant nor adds an
  approval gate. Artifact, user-permission and interactive-tmux rules still apply.
- Headless requests are separate from the user's interactive tmux agent; never drive
  one conversation from two places at once.
- Save the session ID and resume with **`--resume <exact-id>`**. Mentioning the ID does
  not resume it, and `--continue` selects the latest conversation.
- If the laptop chat that must act as the helper awaits your turn, post with
  `--no-wait`, return the job ID and end the turn; waiting deadlocks. Only a terminal
  `ok` is success.

## Hand-off between agents

Write a report in your task directory; the controller passes its path to the
recipient. Role skills define briefs, progress and reports.

## Build & test

Before changing tools, read [DEVELOPMENT.md](DEVELOPMENT.md#build--test) and choose
validation layers from [TEST.md](TEST.md).
