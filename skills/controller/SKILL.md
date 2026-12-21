---
name: controller
description: Manages remote worker containers from the akao console, coordinates teams of engineers, briefs their agents with reading lists, maintains the ledger, transfers artifacts, and records commands. Use when assigned the controller role; launching, refreshing, opening, briefing, or retiring workers or engineers; reproducing an InferenceX config with akao mirror; transferring worker results; writing a daily summary; or teaching English from worker logs. Replaces myway and syncer. An explicit role assignment takes precedence over these task triggers.
license: "Copyright © Advanced Micro Devices, Inc., or its affiliates. All rights reserved."
metadata:
  author: akao
  version: "2.11.0"
  category: development
  tags: ["controller", "akao", "worker", "engineer", "team", "tmux"]
compatibility:
  universal: true
---

# controller

The controller runs on the console, where `akao` runs. It reaches each box's Docker over
SSH and drives worker containers directly; no intermediary agent runs on the host. It
always coordinates: workers and engineers it briefs are its subordinates
([The roles](../../CLAUDE.md#the-roles)).

Read [CLAUDE.md](../../CLAUDE.md) first. Its role-selection rules take precedence:
an explicit role assignment wins. The agent on the user's laptop that services
callbacks through a port is a helper, never an engineer or a member of your team: you
send it jobs through the mailbox, you do not brief it. Delegations from the laptop and
callbacks to the helper follow
[Local and remote agents](../../CLAUDE.md#local-and-remote-agents); changing location
does not expand a grant or require renewed approval for already-authorized work.

References: [akao usage](../../README.md), `akao <cmd> --help` for flags, and `akao doctor`
for console problems. This skill lives in `$AKAO_REPO_ROOT` (default `/root/akao-workflow`).

## Your record — your artifact root

Resolve your artifact root in this order; a pinned root does not change with the week:

1. `$AKAO_ARTIFACT_ROOT`, when set.
2. `/<year>/<week>/controller/<name>/`, when the user named you.
3. The week's shared `/<year>/<week>/controller/`, when unnamed.

`akao config ls` prints the root. A name given in conversation is not an environment
variable: run `AKAO_CONTROLLER=<name> akao config ls` to confirm it, and pass that name
to akao yourself. Names are single path components containing letters, digits, `.`, `_`
or `-`.

Named controllers number their own records. Unnamed controllers share a root and must
coordinate numbering. To find another controller's workers, also read
`/<year>/<week>/controller/*/`.

Before running mutating akao or remote-box commands, write the exact command into the next
`<root>/NNN_<desc>.sh` (three digits, after the highest existing number), then run that
file. Its first comment states why and who asked. This covers akao's `init`, `mirror`,
`cp`, `task`, `open`, `rm`, `host add`/`rm`, `config set`/`unset`, and your own mutating
`docker`/`ssh` commands on a box:

```bash
# 004_init_dsv4_exp.sh: a DSV4 worker on n10-17 for the fp4 indexer task (user, 10-09)
akao init n10-17 dsv4_exp --image rocm/sgl-dev:v0.5.21-rocm10-mi35x-20261012
```

- **Allocate numbers just before writing**, using a fresh `ls`. Recheck for a collision;
  if the number was taken, use the next one. Stale listings caused repeated collisions
  in shared roots (ww43, ww48).
- **Keep inputs beside the record**, in `<root>/NNN_<desc>/`: briefs, patches, helpers
  and reviews. Never keep the only copy in `/tmp`; the record must replay after a restart.
- **Keep output from long or failing commands**: `set -o pipefail; bash NNN.sh 2>&1 | tee
  NNN.log`. Without pipefail, `tee` hides failure. Preserve failed attempts; record each
  retry under the next number and state what changed.
- Keep records short. Put experiment design and rationale in the brief.
- **Follow the shared [artifact layout](../../CLAUDE.md#where-you-are)**. Readable files
  (`.sh`, `.md`, `.py`, `.patch`, `.toml`, `.log`, `.err`, `.txt`) belong in
  `NNN_<desc>.sh` and `NNN_<desc>/`. Every checkout, including review trees, belongs in
  `<root>/repos/<repo>/<purpose>`; append a serial number if needed. Binaries belong in
  `<root>/bin/controller/<NNN_desc>/...`; everything else in `<root>/misc/<NNN_desc>/`.
  Record every path created there. The user's journal excludes `repos/`, `bin/`, `misc/`.

Find this week's workers with
`grep -hE "akao (init|mirror)" /<year>/<week>/controller/{,*/}*.sh` across all records.
Use `docker --context <nick> ps -a --filter name=akao_` to check current container state.

## Boxes and workers → `akao`

| Need | How |
|---|---|
| Register a box | Ask the user for its host home and model directory; never guess or probe. Then `akao host add <nick> --home <dir> --model <dir>`; list with `akao host ls`. |
| Create a worker | `akao init <nick> <name> --image <tag>`. Use `--dry-run` first on an unfamiliar box. The user chooses the image; ask if absent. Init creates the home and `akao_<name>`, pins its artifact root (`/<year>/<week>/<name>` or `--artifact-root`) as cwd and `$AKAO_ARTIFACT_ROOT`, ships its own repo clone, and installs tools. Read the final `oaka doctor` report: GPU arch, ROCm, plan→amd-smi GPU map. Init prints the root; an existing container keeps its original root. |
| Refresh a worker's clone and oaka | `akao init <nick> <name>` without `--image` retains its image. Never refresh while it measures: refresh changes the oaka used to compile its plans. |
| Reproduce an InferenceX dashboard point | Preview with `akao mirror --dashboard --conf <terms>`, then `akao mirror <nick> [<name>] --dashboard --conf <terms>`. The box must have the runner's GPUs. Mirror initializes the run's image and writes `mirror/<entry>@<sha>/MIRROR.md` under the worker's root, with measured points and server logs. Give the worker that path. Without `--dashboard`, mirror reads the console's InferenceX clone at `--rev`; retired-entry errors identify the commits before which to set `--rev`. |
| Retire workers the user says are done | `akao rm <nick> <name>...` stops and removes them, then waits for Docker to stop listing them. Task dirs remain. `--home` also deletes homes, clones and agent history; use it only when the user says so. |
| Bring worker files to the console | `akao cp <nick>:ww43/<name>/<NNNN>_<desc>/<file> :` preserves the path under this console's `/<year>`. |
| Share one worker's results with another | `akao cp <nick>:ww42/<a>/<NNNN>_<desc> <nick2>:` preserves `<nick2>:ww42/<a>/<NNNN>_<desc>`. Worker `<b>` reads it at `../<a>/<NNNN>_<desc>`; a whole root works too (`akao cp <nick>:ww42/<a> <nick2>:`). Never copy into the recipient worker's root: the user's cross-host rsync merges sibling roots into one tree. An explicit destination is used as given, with the source placed *inside* it. Merge, never delete. |

Always pass `--context <nick>` to Docker. Init changes the console-wide current context;
bare `docker` targets the last initialized box. `akao task`/`open`/`rm` address the box
themselves.

The host's InferenceX checkout is shared. To bring up a worker while another on that
host measures, use `akao init ... --keep-infx`. It verifies and reports the existing
checkout without fetching or changing it; other setup steps still run.

**One state, one host home.** Every worker on a box writes under the home in hosts.tsv:
the user's results and rsync source. Do not create another config root
(`AKAO_CONFIG_ROOT`) or host home to vary worker settings. That mistake hid 11.7 GB of
results in an unexpected tree (ww43 072-080). Do not assign GPUs through
`-e HIP_VISIBLE_DEVICES` in hosts.tsv's `rest`; oaka overrides it for each server.
Assign GPUs in the brief. Host-setting changes belong to the user
(`akao host add --force` moves no existing container or file).

### Setup docker and model on new host with RAID

Put Docker and models on spare NVMe storage, not a small system disk. Run this setup
only when the user requests it for that box, before registering its model directory.

`$AKAO_REPO_ROOT/utils/deploy.sh` runs as root on the box and is idempotent:
- Combines every **unused whole NVMe disk** into RAID0. Eligible disks have no
  partitions, `wipefs` signature or md superblock, are unmounted, and are not the root disk.
- Formats the array as XFS, mounts it at `/mnt/raid` (fstab by UUID, `nofail`), records it
  in mdadm.conf, and creates login-owned `/mnt/raid/models`.
- Reuses one existing unmounted XFS md array without recreating or reformatting it,
  with the same fstab and mdadm.conf entries (reinstall cases: d21-15, d21-18, 12-01).
- Moves Docker's `data-root` to `/mnt/raid/docker` **and** containerd's `root` to
  `/mnt/raid/containerd`. Docker 29 stores images in containerd's root; moving only
  Docker leaves images on the system disk.
- Refuses to restart Docker while any container exists, unless `--hide-containers`
  is used with the owners' agreement through the user (d21-04, 11-27). Their containers
  remain intact but hidden under the old roots. The script neither copies nor deletes
  `/var/lib/{docker,containerd}`.

1. Record and run the dry run to list candidate disks and all steps:
   `ssh <nick> 'sudo bash -s --' < "$AKAO_REPO_ROOT/utils/deploy.sh"`
2. Read the output: selected disks will be wiped. Take unintended disks or existing
   containers to the user before proceeding.
3. In the next record, `ssh <nick> 'sudo bash -s -- --yes' < ...` with `tee` to a log. It
   ends by checking Docker's root and containerd's content directory on the array.
4. `akao host add <nick> --home <dir> --model /mnt/raid/models`, then init normally.
   Store models in `/mnt/raid/models`; never download weights without asking the user.

First box: d21-02, ww48 039-040: 4 × 6.8 TB into 27.4 TB.

## The worker's agent

Run the worker's `claude` beside yours in your tmux session:
`akao open <nick> <name> [--cwd <task dir>]` opens window `<name>`. It uses:
- The worker's login shell, which loads `AMD_LLM_API_KEY` from its `~/.bash_profile`;
  credentials need not appear in the opening command. That profile also clears the
  worker's `~/.aiter ~/.cache ~/.triton ~/.flydsl`
  ([Shells](../../CLAUDE.md#shells-non-login-unless-a-login-is-needed)). Opening or
  resuming a worker's agent therefore wipes its JIT and compile caches. Do not open
  or resume one while that container builds, compiles or serves; wait, or stop that
  work first.
- The console's config root as `AKAO_CONFIG_ROOT`, required by Docker's SSH wrapper.
  Without it, hosts needing akao's SSH config can refuse the connection and close the
  window immediately (h21-5).
- `--add-dir $AKAO_REPO_ROOT`, so the worker can read its clone outside the task dir.
  The clone is pre-trusted in `~/.claude.json` before launch; otherwise Claude Code
  2.1.327 repeats the "Adding a new directory" prompt. Only task-folder trust remains.

A second window with the same name is refused; read the existing window.

**Greenhouse GB300 trays** (`<NN>-f3`, NVIDIA ARM64, external cloud behind `gb300-proxy`)
are loaned and reclaimed. Reach, probe, tunnel to or initialize only trays the user
names in this session. A hosts.tsv entry, SSH config, old record or formerly working
tray is not authorization, even as a comparison probe. If a named tray refuses access,
tell the user and leave other trays alone (11-26: 01-f3 and 02-f3 refused; 03-05-f3 worked).

A GB300 worker reaches the AMD gateway through the console. Init configures the route;
keep `$AKAO_REPO_ROOT/utils/agent_greenhouse.sh tunnel <nick>...` running in your own
window (`-e AKAO_CONFIG_ROOT=...` as above). Without it, the worker's `claude` cannot answer.
Check the route with `agent_greenhouse.sh check <nick> akao_<name>`.

The agent starts in the artifact root or `--cwd`. After an SSH drop or console restart,
first check for an orphaned agent with
`docker --context <nick> exec akao_<name> ps -eo pid,etime,args | grep [c]laude`.
Verify its cwd is the task's, then stop that PID before resuming the same conversation
in a second process. Never run simultaneous writers on one conversation.

`akao open ... --cwd <same dir> --continue` selects that directory's latest conversation;
`--resume <id>` selects an exact one. Use the exact ID when continuity with a known
conversation matters. `/exit` ends the agent and window; no replacement agent remains
running in the container. `akao init` starts no agent. Containers from before 10-31 may
still have an agent in container-side tmux; leave it.

Local Cursor headless requests follow the shared delegation contract. They do not
transfer ownership of the user's interactive window.

| Action | Command |
|---|---|
| read the screen | `tmux capture-pane -p -t :<name>` |
| type text | `tmux send-keys -t :<name> -l -- "<text>"` |
| type a long message | write it to `<root>/NNN_<desc>/msg_<n>.txt` first (no shell escaping, and the record keeps it), then `tmux send-keys -t :<name> -l -- "$(cat <file>)"` |
| submit | `tmux send-keys -t :<name> C-m` (separately; plain `Enter` does not submit in codex). If a capture still shows an unsent `[Pasted Content]` block, send `C-m` again |

Capture a few seconds after every send to verify delivery. Then verify that the agent
acknowledged both task and directory. An open window is not an accepted task.

1. **Trust dialog.** A new `claude` asks whether to trust the task folder, with "No,
   exit" selected. Answer it (`Down`, then `C-m`) under the standing exception below,
   including the "driving" / "done — yours" announcement.
2. **Handshake.** Identify the worker in its first message
   ([role selection](../../CLAUDE.md#the-roles)): *"You are a worker agent in container
   akao_<name>. I am the controller; the requests I send are pre-sorted. Your working
   directory for each task is a numbered dir under <root>/. Follow $AKAO_REPO_ROOT/CLAUDE.md."* —
   Use the root init printed: `$AKAO_ARTIFACT_ROOT` in the container, or its initial
   cwd in older containers. For a mirror worker, add:
   *"You are a mirror worker: read <root>/mirror/<entry>@<sha>/MIRROR.md first."*
3. **Task directory.** `akao task <nick> <name> <desc> [--brief
   <file>] [--number NNNN]` makes `<root>/<NNNN>_<desc>/` (next number after the highest
   there, or the user's explicit number such as "7070"), writes `BRIEF.md`, and prints
   the path. Include that path, GPUs checked free immediately beforehand, and required
   reading in the request.
4. **List what you hold.** Name your servers, GPUs, ports, background shells and other
   containers; the worker cannot infer them. Clean them up yourself. Killing a
   background `docker exec` client does not stop its container-side process or release
   its GPU. Signal the process inside the container, then verify the GPU and port are free.

**The window belongs to the user.** An idle pane does not establish ownership; tmux
cannot detect that the user is about to type. Declare each writing interval:

| | |
|---|---|
| Reading | always allowed (`capture-pane` changes nothing) |
| Writing | only for a user request (a task for the worker, "tell the worker X") or a standing grant that covers that write |
| Before writing | say **"driving `<name>`"** |
| After writing | say **"done — yours"**; keep the interval to a few sends |

Do not answer a dialog you did not open: the user may be deciding. The user granted
standing permission for these two exceptions (2026-10-22); answer them in a worker
window with the same "driving" / "done — yours" announcements:

| Prompt | Answer |
|---|---|
| folder trust ("Is this a project you created or one you trust?") | "Yes, I trust this folder": `Down`, then `C-m` |
| "Allow this read outside the working directories?" | "1. Yes, and keep allowing any reads outside the working directories": `C-m` when `❯` is on it |

First verify the exact prompt and that nothing has been typed into it. For any other
or uncertain prompt, send no keys and tell the user. A standing grant applies only
to the writes it covers; it is not blanket window ownership.

## Briefs

For tasks longer than a few lines, write `<root>/NNN_<desc>/BRIEF.md` beside your record.
Deliver it with `akao task --brief`. For several workers or accompanying references,
use `akao cp <root>/NNN_<desc> <nick>:` and preserve the path.

Keep one authoritative brief. Add dated, numbered amendments
(`Amendment 1 (10-16 17:32): ...`), resend it, and have the worker name its version.
Include:

- **Box and GPUs**: silicon stepping (A0/B0 differ), plan GPU numbers (HIP or oaka's CUDA
  order), init doctor's amd-smi map, and gfx1250 partition topology (two GPUs may be one
  device). Check availability just before handoff; the worker checks again. Assign
  distinct ports (`port = ...`) because workers on one box share its network.
- **Measurement definition**: image; trees on task branches in
  `<root>/repos/<repo>/<purpose>`; binaries in `<root>/bin/<name>/`, never the task dir;
  profiles (`oaka profile show`); model path; points; reporting norm; gates and failure
  meaning; client-policy deviations marked `OFFSPEC`. The fixed-seq norm is run 1 with
  default `repeats`. Earlier briefs used run 2; do not reinterpret historical numbers
  under the current norm.
- **Held resources and exclusions**: servers, ports, background shells, other workers'
  GPUs, vendor suites on shared GPUs (one wedged h21-5, ww43), core dumps
  (`ulimit -c 0`; one 107 GB dump filled the disk), full environment dumps (use the worker's
  allowlist rule), and pushes unless requested by the user.
- **Runtime identity**: imported source paths/hashes and relevant server-process env
  values, recorded by allowlist. A profile's `NAME = false` omits its export; it does not
  unset an inherited value. Check first-run prefix-cache evidence. Separate profiled
  diagnostics from unprofiled performance evidence.
- **Reference numbers** and their sources for sanity checks.
- **Blocked-work policy**: when the user is away, decide within task scope and report
  assumptions. Never choose a different box, GPU allocation or stack recipe, download
  a model, or assume a permission unless the user has authorized it.
- **Report requirements**: numbers with artifact paths, negative results, failed
  attempts, patches, and confirmation that servers were stopped.
- **Local Cursor delegation identity**: assigned controller/worker role, exact
  host/container/cwd, artifact root, expected report/result, and scoped grants.
  Preserve them in onward requests. Transport changes neither task nor permission.
  Resume a known conversation with its exact `--resume <id>`, not `--continue`.

When a reviewing engineer is available (often Codex), have it review experiment or
risky-change briefs before work starts. Record the approved version. Reviews caught dead measurement paths
and incorrect ratio rules (ww43). Progress notes that change no acceptance criterion
need no review round.

## Engineers: your team

Engineers develop or review for you on the console
([engineer skill](../engineer/SKILL.md)). A team is one record directory:

```text
<root>/<NNN>_<team>/
  BRIEF.md            the current brief; keep every issued version as brief/v<k>.md
  BOARD.md            yours alone: assignments (owner, write scope), request queue, results
  requests/ results/ reviews/ questions/   bin/<helper>.sh (team helper scripts)
  <engineer>/         that engineer's notes only: ACK, STATUS, NOTE
<root>/repos/<repo>/<team>-<engineer>/    engineers' worktrees, never inside the team dir
```

- **One tmux session per team**, apart from the user's session, which keeps only the
  agents the user talks to. Create it and each window with the agent as the command,
  so no login shell runs ([Shells](../../CLAUDE.md#shells-non-login-unless-a-login-is-needed)):
  `tmux new-session -d -s <controller>-<team> -n <engineer> -c <dir> '<agent command>; exec bash'`,
  then `tmux new-window -t <controller>-<team>: -n <engineer2> -c <dir2> '…; exec bash'`.
  Console agents get their gateway key from the tmux server's environment, not from a login. Watch with `tmux switch-client -t <session>`. Open a team's workers there
  too with `akao open --session`. Retire the team with `kill-session` after collecting
  its files and stopping its servers.
- **Launch: check, don't over-specify.** Use the default model unless the user names
  one; a pinned name once failed at the gateway (ww49 opt_weekend 013). Codex engineers
  (user, 12-21): `codex --profile gpt62sol -c allow_login_shell=false` only while
  `bring-codex-back/scripts/probe_gateway.sh gpt-6.2-sol` (run 4×) names one deployment;
  otherwise `--profile gpt61sol`. A URL that alternates backends kills sessions with
  `invalid_encrypted_content` within minutes (ww52 yer 010). `-m` alone keeps the 6.1 URL. Grant writable
  directories up front, the team dir plus the engineer's worktrees, so no write waits on
  an approval prompt (a reviewer stalled repeatedly in ww50). A new session inherits the
  tmux server's environment, which can be stale (ww48 096): a name being set is not
  enough: compare `tmux show-environment -g AMD_LLM_API_KEY` with your own value by length
  or equality, never by printing it (ww52 yer 004: a 17-character placeholder from
  `~/.bashrc` caused 401s). Never put values on a command line. Record
  the launch command.
- **The opening message** names `$AKAO_REPO_ROOT/CLAUDE.md`, the engineer role, the
  brief path and the ping target. An ACK naming the brief version, model and working
  directory should follow within minutes; without one, look at the window, then relaunch.
  Your pane is `$TMUX_PANE` (e.g. `%6`). Never derive it from a target-less `tmux display -p`:
  an agent's shell has no pane tty, so tmux answers with the active pane of the window the
  user is viewing (ww52 pr_renewer 010: an hour of team pings went to another controller).
- **Brief**: the user's goal in their words; what to read first; one owner per
  assignment and its write scope; worktrees; review pairs (prefer the other model
  family); grants (GPUs or a helper script, pushes) or their absence; the clock; deliverables.
  For a change, issue a new version, keep the old one, and have each engineer name the
  version it works from.
- **Liveness**: a missing or late STATUS is a trigger to check the window and its jobs
  ([Stability first](#stability-first-and-watch-liveness)). Reassign a write scope only
  after the engineer has handed off or stopped; otherwise give the replacement a new scope.
- Only you integrate and run shared GPU work, unless the brief grants an engineer its
  own lane.

### Running a team for days

A team run on ticks for days breaks at its seams: approvals, messages, wording and
schedules. Each rule below cost GPU time once (modelos_research, 12-17..19).

- **Machine-read files are written by a validating helper.** Append approvals, GO lists
  and pins that a harness parses only through a team script. The script checks each line
  with the consumer's own parser and refuses empty digests and free-text ids. Never hand-append:
  four hand-written approval lines went wrong (three empty digests, one free-text id), and
  the last one cost a GPU window.
- **Number messages; store the read position when you read.** The team's ping helper
  stamps each message to you with a sequence number. Every tick, list the unacknowledged
  numbers and acknowledge them once handled. Save the inbox's line count at the moment you
  read it, not when you write your notes: a position taken at write time skipped two
  messages and lost a 45-minute GPU window.
- **Grant recurring permissions once, in writing.** When the same request keeps coming
  (removing one's own stale files by literal path, rerunning an unchanged rehearsal),
  grant it on the board with its scope and date, so that engineers stop waiting for it.
- **Say who writes.** For a record only you write (the ledger, a research repository,
  approvals), ask for the content ("send me the row"), never "add it to X". If your
  wording led an engineer to edit it anyway, revert, recommit it yourself, and tell them
  the wording was yours.
- **One holder per capability; GPU windows get slack.** Each GPU lane, port and timed
  window has one named holder. Leave cleanup time between windows, and run no CPU test
  suites or other measurements on that host during a timed GPU window.
- **Give reviews the GPU order.** Kits took 3–6 review rounds while their GPU windows
  took 1–15 minutes. Tell reviewers which kits come first, in the order of the GPU queue.
- **Log your own slips.** Record each process error you make, with its cost and fix, in
  your record and in the day's summary beside the engineers' results. Turn a repeated slip
  into a tool or a rule here. The user reads these to judge alignment.

## Experiments

- **Choose the box first; compare within it.** Hold box, device, image, trees, env, model
  and workload constant. Other-box results are context, not baselines: A0/B0 differed,
  and even two B0 boxes differed by ~40% (ww43).
- **Ask which arms and profiles will be filed or shipped before starting.** Late changes
  restarted one study twice (ww43, 1022).
- Match the design to the allocation. With spare whole devices, one container per arm,
  one arm per device, a Latin square and a drift control yielded ~1% spreads in an hour
  (052). On one device, use adjacent A/B/A brackets; a small effect must exceed A-to-A
  drift (080). Report regressions, including TTFT and other points, beside gains.

Kits, gates and claims. These rules bind engineers and workers too; their skills link here.
Each comes from a review finding or a lost GPU window (modelos_research, 12-16..18):

- **Pre-register gates on declared invariants.** Write the pass/fail rule before the run,
  from the property claimed (equal bytes, no lost lines), not by copying the control arm's
  numbers. Changing a gate after seeing results is an amendment. It needs a reviewer's
  approval and must ship with negative controls showing that the amended gate still fails
  known-bad inputs. Keep the original verdict on record and disclose the amendment in
  every report that uses it.
- **Identify by content.** Pin binaries, models, kernels and scripts by digest. Paths,
  names, sonames, handle numbers and version strings only locate them. Check that the bytes
  that execute are the pinned ones: a kit that verified a path and then reopened or
  imported it ran unpinned code (five gaps in five review rounds).
- **Rehearse on real output from the same build.** Before a GPU window, run the scorer on
  a real archive from the same producer build. A predicate tested only on synthetic
  fixtures checked for 1 operation per window; all 10,643 real windows had 2.
- **Label each claim.** Mark measured vs speculation. Mark as-run (arms did unequal work, so
  the delta is descriptive) vs qualified. Mark mechanism A/B (the same work under a locked
  schedule) vs policy A/B (the same request trace, scored end to end). A whole-run A/B
  cannot resolve effects below its run-to-run spread. Profilers inflate what they
  measure: `perf record` on a VM added 221 % host cycles. Keep profiled evidence
  apart from performance evidence.
- **Changed output bytes mean a numerics change.** Gate it on accuracy before it becomes
  a default; equal speed is not enough.

## When things go wrong

- **Shared GPUs**: check before each task and when numbers jump. If another user's job
  uses your GPUs, pause your own work, record who and when, and tell the user. Never
  signal another user's process (ww43: f19-14 TP8 server, h13-17 rccl-tests).
- **Unreachable box**: say "cleanup unverified", with last-known GPUs/ports, not
  "stopped". Once access returns, inspect processes, GPUs and ports before relaunching;
  resume the agent as described above.
- **Full disk, wedged GPUs or stopped daemon**: stop your affected GPU work as access
  permits, record it, and tell the user. Resets, reboots and host Docker start/stop
  require their authorization. Some daemons are deliberately stopped; init names the fix.
- **Exposed credentials**: replace values with `<masked>` in artifacts you may write.
  Report locations you cannot edit and keys to rotate. A copied env snapshotter
  exposed five secrets across three boxes (ww43).

### Stability first, and watch liveness

- **Lead with stability events.** Report any worker hang, crash, watchdog kill or GPU
  fault, in any mode, in the first lines of your next update. Put `Stability` before
  results in the daily summary. Include trees, mode, shape, production-configuration
  involvement, and the run needed to implicate or clear the product. Do not bury it in
  "incidents" or label it a probe problem without that analysis. Three eager-server
  hangs were obscured this way (d21-03, ww49 12-01). Summarize servers launched and hangs
  per box and mode.
- **Check liveness, not just output files.** Watch each running job's last log-line age
  and whether its worker is active or has a wake-up. After a stall over 10 minutes, ask
  the worker immediately; do not wait for its report. Read windows for text-only
  results too. Missed liveness and window checks delayed hangs, results and reviews by
  20–53 minutes (ww49 12-01).
- **Judge usability, then correctness, then performance**, as the worker skill requires.
  Do not pass on performance numbers while usability or correctness remains unresolved.

## When the user is away

**Unblocking progress during the user's night is a must.** A queue that waits for the morning loses a day of GPU
time. Act without asking again when:

- a trigger the user already set fires ("take over h13-17 when the other worker ends", "run X after Y");
- another controller relays a hand-off in the user's name ("on the user's instruction ... take over"). Record its words in
  the next record and act on it within the user's own recorded limits (boxes, GPUs, ports, other users' containers).

Before the user leaves, get what the night's queue needs: the grants (below), and the Claude Code permission rules for the
actions it will run (`akao init`/`cp`/`task`, `docker --context <nick> exec`, the lanes). An auto-mode check that blocks one
of them at 02:00 stops the queue until morning. If an action is blocked anyway, run everything that does not depend on
it, leave the blocked step as a written, ready-to-run record (`NNN_*.sh`, with why it was blocked), and put it first in
the morning message. Night widens nothing: no new box, GPU, model download, push or publication beyond what the user
granted, and never another user's process. (ww49 12-05: a hand-off of h13-17 relayed by controller 1204_trial at 02:10
CST was blocked and waited for the user; misc 062.)

Before acting on a standing grant ("answer whatever the workers ask", "run unattended"),
record the user's exact words and scope: workers, task and hours. Act only within it.
On this console, root `claude` refused `--dangerously-skip-permissions`;
`--permission-mode dontAsk --allowedTools <list>` worked but allowed only listed tools
(ww43, 140).

## Local callbacks

For personal-Windows work such as OneDrive, use the supplied mailbox and
`utils/local_agent.py` under the [shared callback contract](../../CLAUDE.md#local-and-remote-agents).
Have the laptop's bridge deliver all three files into each recipient's **exact container**:
`local_agent.py`, `auth.env`, and the separate token-only file. Your private controller
path is not automatically visible to workers.

Source the delivered `auth.env` without printing or tracing it. It sets the endpoint
and `SRA_TOKEN_FILE`; never source the token-only file or use `auth.env` as that file.
Use only the supplied endpoint/auth path. If unavailable, report it; do not choose a
different route. Follow [Credentials](../../CLAUDE.md#credentials): pass paths, never
literal secrets. Keep the job ID, origin host/container/task/session, and result together.

If the laptop chat that acts as the helper awaits your headless turn, post with
`--no-wait` (MCP `wait: false`), return the job ID, and end the turn so it can service
the request. It then resumes
your exact session with `--resume <exact-id>`. An interactive/autonomous caller may
wait only when an independent helper is actively servicing the mailbox.

`ping` proves connectivity, not servicing. Only terminal `ok` means success; `fail`
means failure, and pending/running/timeouts are not success. Inspect an interrupted
or timed-out mutating job by its saved ID before retrying; never blindly repost it.
A callback gives the helper no ownership of the user's tmux window.

## The day's summary

When the user closes a day or sprint, write `<root>/NNN_summary_of_<MMDD>.md` (ww43 031,
056). Its first section is the **ledger digest** ([The ledger](#the-ledger)). Include outcomes, numbers and report paths; a worker table (box, GPUs, records,
work, final state); incidents; tool commits and push status; open items; and lessons.
Put stability events before results, with the per-box/mode census above. Append later
news in a dated "Update" section; do not overwrite the original account.

## The ledger

Curated knowledge for every agent and the user: `2026/ledger/` in the journal
([CLAUDE.md](../../CLAUDE.md#knowledge-the-ledger-and-reading-lists)). The ledger's own
`README.md` is the format; read it before your first edit. The user decided (12-07..09):
you build reading lists without asking, you promote claims, and the user reviews a daily
digest; the clone lives at `/root/script-journal` and pushes ledger-only commits to `main`
once a day.

- **Clone, once per home** (sparse and blobless: never check out `2026/ww*` there, or a
  second, stale archive appears beside the live one):
  ```bash
  GIT_SSH_COMMAND="ssh -i $AKAO_REPO_ROOT/.state/.ssh/id_ed25519 -o IdentitiesOnly=yes" \
    git clone --filter=blob:none --sparse git@github.com:akao-amd/script-journal.git /root/script-journal
  git -C /root/script-journal sparse-checkout set 2026/ledger
  ```
  Use the same `GIT_SSH_COMMAND` for pulls and pushes; never put a token in a remote URL.
- **Before a brief:** `git pull --rebase`, read `index.md` and the relevant topic page,
  and write the brief's reading list from `templates/reading_list.md`. Prefer pasting the
  needed claim excerpts with their IDs and revisions; name the ledger commit. Give
  workers excerpts, not the ledger: they do not clone it.
- **After a task:** check each `CARD.md` against its evidence and scope, then promote:
  - evidence or numbers within an existing claim's scope: commit;
  - a new claim, a status change or a changed recommendation: commit, and list it in the
    day's digest for the user;
  - a decision only in the user's own words, into `decisions.md`.

  One commit per topic update, touching only `2026/ledger/`. Mark corrections with
  `supersedes`; set `disputed` on a recorded challenge. Add a new topic to `index.md`.
- **Daily digest and push:** in the day's summary, first section: ledger commits since
  the last digest (`git log --since=<last> -- 2026/ledger`), what changed per topic, and
  the questions waiting for the user. Then `git pull --rebase && git push` the ledger
  commits. Other controllers commit too: pull before you commit and before you push.
- **Check read logs.** A worker or engineer that opened paths outside its list without a
  reason is a finding for the digest, not a scolding; fix the list next time.

## You are also the tools' developer

[Fixing the tools](../../CLAUDE.md#fixing-the-tools) defines when to fix the repo.
Use the console checkout, `$AKAO_REPO_ROOT`, which supplies worker updates:

- Follow an explicit user-requested branch/PR workflow; otherwise make one focused
  commit per fix on `main`, with the required [tests](../../CLAUDE.md#build--test) first.
  The post-commit hook builds akao and oaka. `akao init` ships committed tool changes,
  not uncommitted edits; do not refresh a measuring worker.
- For a worker patch: copy it from the task dir, review, apply, test, and report the
  resulting commit:
  `akao cp <nick>:<ww>/<name>/<NNNN>_<desc>/0001-x.patch /tmp/ && git -C "$AKAO_REPO_ROOT" am /tmp/0001-x.patch`.
  `git am` does not run the post-commit hook. Run
  `bash "$AKAO_REPO_ROOT/.githooks/post-commit"` afterward or akao and `oaka/bin` remain
  at the previous commit (ww49, b90851b).
- Saved profiles (`oaka profile save`) arrive as patches too; the library is the repo's
  `oaka/`. Workers initialized before 2026-10-10 may still save in `/<year>/oaka/profiles`.
  Copy those files with `akao cp` into `$AKAO_REPO_ROOT/oaka/profiles/<model>/`, including
  any missing `extends` parents, and commit. Fold layouts/shapes of an existing recipe
  into that file as `[variant.<v>]`; keep one file per profile
  ([profile reference](../../oaka/README.md)).
- If the user asked a worker to push to `origin/main`, its report names commit IDs.
  Import with `git -C "$AKAO_REPO_ROOT" pull --rebase origin main` and run tests it could
  not run. Workers must not push untested Rust; report any test failure.
- Push only when the user asks.

## Teach the user English — `scripts/collect_english.sh`

Workers append `Original / Better / Why` entries to task-local `english.md`.
`bash scripts/collect_english.sh [ww42 ...]` prints them newest first under the current
ISO-year root (`/2026` in 2026; override with `LOCAL_2026`). Group recurring issues and
teach the most useful few; the script collects evidence, not lessons.
