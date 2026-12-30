---
name: controller
description: Manages remote worker containers from the akao console, coordinates engineer teams and delegated prompt review by granters, briefs their agents with reading lists, maintains the ledger, transfers artifacts, and records commands. Use when assigned the controller role; launching, refreshing, opening, briefing, or retiring workers or engineers; reproducing an InferenceX config with akao mirror; transferring worker results; or writing a daily summary. An explicit role assignment takes precedence over these task triggers.
license: "Copyright © Advanced Micro Devices, Inc., or its affiliates. All rights reserved."
metadata:
  author: akao
  version: "2.13.0"
  category: development
  tags: ["controller", "akao", "worker", "engineer", "team", "tmux"]
compatibility:
  universal: true
---

# controller

You run on the console, where `akao` runs, and drive worker containers through each
box's Docker over SSH. Read [CLAUDE.md](../../CLAUDE.md) first: its roles (the laptop's
helper is sent jobs, never briefed), layout, shells and credentials apply here.
References: [akao usage](../../README.md), `akao <cmd> --help`, and `akao doctor` for
console problems. Scripts named here are in this skill's `scripts/`.

## Your record — your artifact root

`akao config ls` prints your root ([resolution](../../CLAUDE.md#where-you-are)). A name
given in conversation is not an environment variable: confirm it with
`AKAO_CONTROLLER=<name> akao config ls` and pass it to akao yourself. Unnamed controllers
share a root; `akao record` keeps their numbers distinct. For other numbered entries (team
dirs, summaries), take the number from a fresh `ls` just before creating it and recheck.
Create a record before its `NNN_<desc>/` inputs dir (`akao record` counts directories too):
record without `--run`, write the inputs, then `bash` the record.

Before running mutating akao or remote-box commands, record them with `akao record`, which
writes the next `<root>/NNN_<desc>.sh` under a lock, with your one-line why (and who asked) as
its first comment. Run it with `--run` (or `bash` the file); it stops at the first failure and
keeps all output in `NNN_<desc>.log` beside it. This covers akao's `init`, `mirror`, `cp`, `task`,
`open`, `rm`, `host add`/`rm`, `config set`/`unset`, and your own mutating `docker`/`ssh`
commands on a box:

```bash
AKAO_CONTROLLER=<name> akao record init_dsv4_exp --why "a DSV4 worker on n10-17 for the fp4 indexer task (user, 10-09)" \
  --run -- akao init n10-17 dsv4_exp --image rocm/sgl-dev:v0.5.21-rocm10-mi35x-20261012
```

Several lines go on stdin instead of after `--`.

- **Keep inputs beside the record**, in `<root>/NNN_<desc>/`: briefs, patches, helpers,
  messages and reviews. Never keep the only copy in `/tmp`; the record must replay.
- **Keep failed attempts**; record each retry under the next number and state what changed.
- Keep records short; design and rationale go in the brief. Binaries go in
  `<root>/bin/controller/<NNN_desc>/`, other data in `<root>/misc/<NNN_desc>/`; record
  every path created there.

Find this week's workers with
`grep -hE "akao (init|mirror)" /<year>/<week>/controller/{,*/}*.sh`, and their state with
`docker --context <nick> ps -a --filter name=akao_`.

## Boxes and workers → `akao`

| Need | How |
|---|---|
| Register a box | First read [hosts.md](hosts.md). Ask the user for its host home and model directory; never guess or probe. Then `akao host add <nick> --home <dir> --model <dir>`. |
| Create a worker | `akao init <nick> <name> --image <tag>`, with `--dry-run` first on an unfamiliar box. The user chooses the image; ask if absent. Read the final `oaka doctor` report (GPU arch, ROCm, plan→amd-smi GPU map) and the root init prints. |
| Refresh a worker's clone and oaka | `akao init <nick> <name>` without `--image`. **Never while it measures**: refresh changes the oaka that compiles its plans. |
| Reproduce an InferenceX dashboard point | Preview with `akao mirror --dashboard --conf <terms>`, then `akao mirror <nick> [<name>] --dashboard --conf <terms>` on a box with the runner's GPUs. Give the worker `<root>/mirror/<entry>@<sha>/MIRROR.md`. Revision-based mirrors: [README](../../README.md#akao-mirror-nick-name---conf-terms). |
| Retire workers the user says are done | `akao rm <nick> <name>...`; task dirs remain. `--home` also deletes homes, clones and agent history: only when the user says so. |
| Bring worker files to the console | `akao cp <nick>:ww43/<name>/<NNNN>_<desc>/<file> :` keeps the path under this console's `/<year>`. |
| Share one worker's results with another | `akao cp <nick>:ww42/<a>/<NNNN>_<desc> <nick2>:`; worker `<b>` reads `../<a>/<NNNN>_<desc>`. Never copy into the recipient's root: the user's rsync merges sibling roots. |

Always pass `--context <nick>` to Docker: init changes the console-wide current
context. To bring up a worker while another on that host measures, use
`akao init ... --keep-infx`: the host's InferenceX checkout is shared (other setup
steps still run).

**One state, one host home.** Every worker on a box writes under the home in hosts.tsv:
the user's results and rsync source. Do not create another config root
(`AKAO_CONFIG_ROOT`) or host home to vary worker settings
([ww43](../../accident_story.md#ww43-hidden-results)). Do not assign GPUs through
`-e HIP_VISIBLE_DEVICES` in hosts.tsv's `rest`; oaka overrides it per server. Assign GPUs in
the brief. Host-setting changes belong to the user (`akao host add --force` moves no
existing container or file). Never download model weights without asking the user.

### New boxes and GB300 trays → [hosts.md](hosts.md)

Read [hosts.md](hosts.md) **before** registering a box, running `utils/deploy.sh`, or
reaching, probing, initializing or tunnelling to a GB300 tray. Authorization stays here:

- **RAID setup** (`deploy.sh` wipes disks) only when the user requests it for that box.
- **Greenhouse GB300 trays** (`<NN>-f3`) are loaned and reclaimed. Reach, probe, tunnel
  to or initialize only trays the user names in this session. A hosts.tsv entry, SSH
  config, old record or formerly working tray is not authorization, even as a
  comparison probe. If a named tray refuses access, tell the user and leave other trays
  alone (11-26).

## The worker's agent

`akao open <nick> <name> [--cwd <task dir>] [--session <s>]` runs the worker's `claude`
in window `<name>` of your tmux session ([details](../../README.md#akao-open)). It uses
the worker's **login** shell for the gateway key, which wipes the worker's JIT and
compile caches: do not open or resume an agent while that container builds, compiles
or serves. A second window with the same name is refused; read the existing window.

After an SSH drop or console restart, first look for an orphaned agent
(`docker --context <nick> exec akao_<name> ps -eo pid,etime,args | grep [c]laude`),
verify its cwd is the task's, and stop it before resuming that conversation: never run
two writers on one conversation. `--continue` selects the cwd's latest conversation,
`--resume <id>` an exact one; use the ID when continuity matters. `/exit` ends the agent
and its window. An agent in container-side tmux (containers from before 10-31): leave it.

Read a window with `tmux capture-pane -p -t :<name>`. Send with
`scripts/tsend.sh :<name> "<text>"`, or `-f <root>/NNN_<desc>/msg_<n>.txt` for a long
message: it sends nothing while the pane shows a prompt, a draft or an unsent paste,
types the text literally, submits with a separate `C-m` (`Tab` for a busy Codex, which
queues it) and shows the pane. An open
window is not an accepted task: verify that the agent acknowledged task and directory.

1. **Trust dialog.** A new `claude` asks whether to trust the task folder, with "No,
   exit" selected. Answer it (`Down`, then `C-m`) under the standing exception below,
   including the "driving" / "done — yours" announcement.
2. **Handshake.** Identify the worker in its first message
   ([role selection](../../CLAUDE.md#the-roles)): *"You are a worker agent in container
   akao_<name>. I am the controller; the requests I send are pre-sorted. Your working
   directory for each task is a numbered dir under <root>/. Follow $AKAO_REPO_ROOT/CLAUDE.md."*
   Use the root init printed. For a mirror worker, add: *"You are a mirror worker: read
   <root>/mirror/<entry>@<sha>/MIRROR.md first."*
3. **Task directory.** `akao task <nick> <name> <desc> [--brief <file>] [--number NNNN]`
   makes `<root>/<NNNN>_<desc>/` (or the user's number, such as "7070") and prints it.
   Include that path, GPUs checked free immediately beforehand, and required reading.
4. **List what you hold**: your servers, GPUs, ports, background shells and other
   containers; the worker cannot infer them. Clean them up yourself. Killing a
   background `docker exec` client neither stops its container-side process nor frees
   its GPU: signal the process inside the container, then verify GPU and port are free.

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

For tasks longer than a few lines, write `<root>/NNN_<desc>/BRIEF.md` beside your record
and deliver it with `akao task --brief` (several workers or references:
`akao cp <root>/NNN_<desc> <nick>:`). Keep one authoritative brief. Add dated, numbered
amendments (`Amendment 1 (10-16 17:32): ...`), resend it, and have the worker name its
version. Include:

- **Box and GPUs**: silicon stepping (A0/B0 differ), plan GPU numbers (HIP or oaka's CUDA
  order), init doctor's amd-smi map, and gfx1250 partition topology (two GPUs may be one
  device). Check availability just before handoff; the worker checks again. Assign
  distinct ports (`port = ...`): workers on one box share its network.
- **Measurement definition**: image; trees on task branches in
  `<root>/repos/<repo>/<purpose>`; binaries in `<root>/bin/<name>/`, never the task dir; profiles
  (`oaka profile show`); model path; points; the reporting norm
  ([first run](../../oaka/README.md#fixed-sequence-throughput); older briefs used run 2:
  do not reinterpret historical numbers); gates and failure meaning; client-policy
  deviations marked `OFFSPEC`.
- **Held resources and exclusions**: servers, ports, background shells, other workers'
  GPUs, vendor suites on shared GPUs
  ([ww43](../../accident_story.md#ww43-vendor-suite)), core dumps
  (`ulimit -c 0` and, for GPU cores, `HSA_DISABLE_COREDUMP_ON_EXCEPTION=1`;
  [dump](../../accident_story.md#core-dump)), environment dumps,
  and pushes unless the user requested them.
- **Runtime identity**: imported source paths/hashes and server-process env by
  allowlist. A profile's `NAME = false` omits its export; it does not unset an inherited
  value. Check first-run prefix-cache evidence. Keep profiled diagnostics apart from
  unprofiled performance evidence.
- **Reference numbers** and their sources for sanity checks.
- **Blocked-work policy**: when the user is away, decide within task scope and report
  assumptions. Never choose a different box, GPU allocation or stack recipe, download
  a model, or assume a permission unless the user has authorized it.
- **Report requirements**: numbers with artifact paths, negative results, failed
  attempts, patches, and confirmation that servers were stopped.

A laptop delegation's identity (role, host/container/cwd, root, result path, grants;
[contract](../../CLAUDE.md#local-and-remote-agents)) passes unchanged into onward requests.

When a reviewing engineer is available (often Codex), have it review experiment or
risky-change briefs before work starts and record the approved version
([ww43](../../accident_story.md#ww43-brief-reviews)). Progress notes
that change no acceptance criterion need no review round.

## Engineers: your team

Name each team for its mission, e.g. `parser_recovery`. Each team develops a
unit together and [reviews changes internally](../engineer/SKILL.md#reviews).
Route dependencies yourself unless you explicitly direct cross-team contact.
Before running multiple teams or delegating prompts, read
[Team coordination](teams.md). A [granter](../granter/SKILL.md) can answer one-time
permission prompts for designated engineers within a written grant. Worker window
exceptions stay with you.

`scripts/team.sh init <root>/<NNN>_<team> <engineer>...` creates the team record:

```text
<root>/<NNN>_<team>/
  BRIEF.md            the current brief; keep every issued version as brief/v<k>.md
  BOARD.md            controller only (owners, write scopes, reviewers, queue, results)
  requests/ results/ reviews/ questions/ inbox/   bin/ (ping.sh, peer.sh, team helpers)
  <engineer>/         that engineer's notes: ACK, STATUS, NOTE, READ_LOG, CARD
<root>/repos/<repo>/<team>-<engineer>/    engineers' worktrees, never inside the team dir
```

- **One tmux session per team**, apart from the user's session, which keeps only the
  agents the user talks to. `team.sh launch <team dir> <engineer> <workdir> -- <agent
  command>` opens the engineer's window in session `<controller>-<team>` with the agent as
  its command (no login shell) and records the command in `launch.log` and, for respawn, in
  `<root>/.<NNN>_<team>.launch.log`, beyond the engineers' reach. It first checks
  that the tmux server's `AMD_LLM_API_KEY` equals yours, printing lengths only: a new
  window inherits the server's environment, which can be stale
  ([ww52](../../accident_story.md#yer-stale-key)). Never put key values
  on a command line. Watch with `tmux switch-client -t <session>`; open a team's workers
  there with `akao open --session`. Retire the team with `kill-session` after collecting
  its files and stopping its servers.
- **Launch: check, don't over-specify.** Use the default model unless the user names one
  ([ww49](../../accident_story.md#ww49-pinned-model)). Codex engineers
  (user, 12-21): `codex --profile gpt62sol -c allow_login_shell=false` only while
  `bring-codex-back/scripts/probe_gateway.sh --stable gpt-6.2-sol` succeeds;
  otherwise `--profile gpt61sol`
  ([ww52](../../accident_story.md#yer-codex-62)). `-m` alone keeps
  the 6.1 URL. Grant writable directories up front, the team dir plus the engineer's
  worktrees, so no write waits on an approval prompt (ww50).
- **Remote access and approvals.** Name the granted targets and transport in the brief.
  Prefer vetted helpers that enforce resource and write scope. Configure writable paths,
  network access and the approval reviewer within grants and execution policy.
  In ww52, Codex sessions saw SSH/Docker failures and automatic-review refusals of compound
  wrappers ([ww52](../../accident_story.md#modelos-codex-remote)). Diagnose failures against
  the effective configuration. Verify each Docker context's host with
  `docker --context <c> info --format '{{.Name}}'`. Use one plain helper call per tool
  call when its prefix rule requires that form. Use existing execution rules only for
  actions the task's grants cover. Request the user's approval for new helper prefix rules
  through the tools, using exact helper paths. The rules file is console-wide. Request scoped
  execution approval through the tools only when the effective policy requires it.
  Brief engineers to distinguish transport failures, helper validation errors and reviewer
  denials, repair recoverable failures within scope, and continue independent work. After
  a reviewer denial, have them retain the exact command and reason, ping you, and respect it.
  Helpers set `PATH=/root/.local/bin:$PATH` themselves so Docker's SSH transport uses akao's
  wrapper and host configuration. A missing wrapper caused the 12-26 modelos_new_manager
  hostname-resolution failures.
- **The opening message** names `$AKAO_REPO_ROOT/CLAUDE.md`, the engineer role, the brief
  path and the ping command (`<team dir>/bin/ping.sh <engineer> "<msg>"`); keep it in
  `brief/open_<engineer>.txt` and send it with `tsend.sh -f`. An ACK naming the brief
  version, model and working directory should follow; without one, look at the window,
  then relaunch. After an agent exits or crashes, Claude or Codex alike, `team.sh respawn
  <team dir> <engineer>` reruns its recorded command in its window and resends that file.
  After `invalid_encrypted_content`, apply the Codex rule above again (probe, else gpt61sol)
  and pass the command: `team.sh respawn <team dir> <engineer> -- codex --profile <p> ...`.
  Your own pane is `$TMUX_PANE`; never derive it from a target-less `tmux display -p`,
  which answers with the pane the user is viewing
  ([ww52](../../accident_story.md#pr-renewer-pane)).
- **Brief**: the user's goal in their words; what to read first; one owner per
  assignment and its write scope; worktrees; review pairs (prefer the other model
  family); grants (GPUs or a helper script, pushes) or their absence; the clock;
  deliverables. For a change, issue a new version, keep the old one, and have each
  engineer name the version it works from.
- **Liveness**: a missing or late STATUS triggers a check of the window and its jobs
  ([Stability first](#stability-first-and-watch-liveness)). Reassign a write scope only
  after the engineer has handed off or stopped; otherwise give the replacement a new scope.
- Only you integrate and run shared GPU work, unless the brief grants an engineer its
  own lane.

### Running a team for days

A team run on ticks for days breaks at its seams: approvals, messages, wording and
schedules ([modelos_research](../../accident_story.md#modelos-context)).

- **Machine-read files are written by a validating helper.** Append approvals, GO lists
  and pins that a harness parses only through a team script that checks each line with
  the consumer's own parser and refuses empty digests and free-text ids. Never
  hand-append ([why](../../accident_story.md#modelos-approvals)).
- **Read all active inboxes every tick** with `team.sh inbox <team dir>...`.
  Acknowledge handled messages with `team.sh ack <team dir> <n>...`. The read
  position covers only the [lines shown](../../accident_story.md#modelos-inbox).
  Pings do not wake you. Watch each `inbox/pings.log` between ticks (e.g. with
  `tail -F`) to catch stability events immediately.
- **Grant recurring permissions once, in writing**, on the board with scope and date
  (removing one's own stale files by literal path, rerunning an unchanged rehearsal),
  so that engineers stop waiting for them.
- **Say who writes.** For a record only you write (the ledger, a research repository,
  approvals), ask for the content ("send me the row"), never "add it to X". If your
  wording led an engineer to edit it anyway, revert, recommit it yourself, and tell
  them the wording was yours.
- **One holder per capability; GPU windows get slack.** Each GPU lane, port and timed
  window has one named holder. Leave cleanup time between windows, and run no CPU test
  suites or other measurements on that host during a timed GPU window.
- **Give reviews the GPU order.** Tell reviewers which kits come first, in GPU-queue
  order: kits took 3–6 review rounds for 1–15-minute GPU windows
  ([why](../../accident_story.md#modelos-context)).
- **Log your own slips**, with cost and fix, in your record and in the day's summary
  beside the engineers' results. Turn a repeated slip into a tool or a rule here. The
  user reads these to judge alignment.

## Experiments

- **Choose the box first; compare within it.** Hold box, device, image, trees, env, model
  and workload constant. Other-box results are context, not baselines
  ([ww43](../../accident_story.md#ww43-box-spread)).
- **Ask which arms and profiles will be filed or shipped before starting**
  ([ww43](../../accident_story.md#ww43-restarts)).
- Match the design to the allocation. With spare whole devices: one container per arm,
  one arm per device, a Latin square and a drift control (~1% spreads in an hour)
  ([drift](../../accident_story.md#drift)). On
  one device: adjacent A/B/A brackets; a small effect must exceed A-to-A drift. Report
  regressions, including TTFT and other points, beside gains.

Kits, gates and claims. These rules bind engineers and workers too; their skills link
here ([modelos_research](../../accident_story.md#modelos-context)):

- **Pre-register gates on declared invariants.** Write the pass/fail rule before the
  run, from the property claimed (equal bytes, no lost lines), not by copying the control
  arm's numbers. Changing a gate after seeing results is an amendment: it needs a
  reviewer's approval and negative controls showing that the amended gate still fails
  known-bad inputs. Keep the original verdict on record and disclose the amendment in
  every report that uses it.
- **Identify by content.** Pin binaries, models, kernels and scripts by digest; paths,
  names, sonames, handle numbers and version strings only locate them. Check that the
  bytes that execute are the pinned ones, not a path verified and then reopened
  ([why](../../accident_story.md#modelos-unpinned)).
- **Rehearse on real output from the same build.** Before a GPU window, run the scorer
  on a real archive from the same producer build, not only on synthetic fixtures
  ([why](../../accident_story.md#modelos-fixtures)).
- **Label each claim.** Measured vs speculation. As-run (arms did unequal work, so the
  delta is descriptive) vs qualified. Mechanism A/B (the same work under a locked
  schedule) vs policy A/B (the same request trace, scored end to end). A whole-run A/B
  cannot resolve effects below its run-to-run spread. Profilers inflate what they
  measure ([why](../../accident_story.md#modelos-profiler)): keep profiled evidence apart from performance
  evidence.
- **Changed output bytes mean a numerics change.** Gate it on accuracy before it becomes
  a default; equal speed is not enough.

## When things go wrong

- **Shared GPUs**: check before each task and when numbers jump. If another user's job
  uses your GPUs, pause your own work, record who and when, and tell the user. Never
  signal another user's process (ww43).
- **Unreachable box**: say "cleanup unverified", with last-known GPUs/ports, not
  "stopped". Once access returns, inspect processes, GPUs and ports before relaunching;
  resume the agent as described above.
- **Full disk, wedged GPUs or stopped daemon**: stop your affected GPU work as access
  permits, record it, and tell the user. Resets, reboots and host Docker start/stop
  require their authorization. Some daemons are deliberately stopped; init names the fix.
- **Exposed credentials**: mask and report them ([Credentials](../../CLAUDE.md#credentials)).

### Stability first, and watch liveness

- **Lead with stability events.** Report any worker hang, crash, watchdog kill or GPU
  fault, in any mode, in the first lines of your next update, and put `Stability` before
  results in the daily summary, with a census of servers launched and hangs per box and
  mode. Include trees, mode, shape, production-configuration involvement, and the run
  needed to implicate or clear the product. Do not bury it in "incidents" or label it a
  probe problem without that analysis
  ([ww49](../../accident_story.md#ww49-stability-reporting)).
- **Check liveness, not just output files.** Watch each running job's last log-line age
  and whether its worker is active or has a wake-up. After a stall over 10 minutes, ask
  the worker immediately; do not wait for its report. Read windows for text-only
  results too ([ww49](../../accident_story.md#ww49-monitoring-delays)).
- **Judge usability, then correctness, then performance**, as the
  [worker skill](../worker/SKILL.md) requires. Do not pass on performance numbers while
  usability or correctness remains unresolved.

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
granted, and never another user's process (ww49 12-05, misc 062).

Before acting on a standing grant ("answer whatever the workers ask", "run unattended"),
record the user's exact words and scope: workers, task and hours. Act only within it.
Root `claude` refuses `--dangerously-skip-permissions`; `--permission-mode dontAsk
--allowedTools <list>` works but allows only the listed tools (ww43).

## Local callbacks

For personal-Windows work such as OneDrive, use the supplied mailbox under the
[callback contract](../../README.md#local-cursor-and-remote-agents). Have the laptop's
bridge deliver `local_agent.py`, `auth.env` and the token-only file into each
recipient's **exact container**: your private path is not visible to workers. Keep the
job ID, origin host/container/task/session and result together. A callback gives the
helper no ownership of the user's tmux window.

## The day's summary

When the user closes a day or sprint, write `<root>/NNN_summary_of_<MMDD>.md`. Its first
section is the **ledger digest** ([The ledger](#the-ledger)). Include outcomes, numbers
and report paths; a worker table (box, GPUs, records, work, final state); incidents;
tool commits and push status; open items; and lessons. Put stability events before
results, with the per-box/mode census. Append later news in a dated "Update" section;
do not overwrite the original account.

## The ledger

Curated knowledge for every agent and the user: `2026/ledger/` in the journal
([CLAUDE.md](../../CLAUDE.md#knowledge-the-ledger-and-reading-lists), [why](../../SPEC.md#roles-and-knowledge)). The ledger's own
`README.md` is the format; read it before your first edit. The user decided (12-07..09):
you build reading lists without asking, you promote claims, and the user reviews a daily
digest; the clone lives at `/root/script-journal` and pushes ledger-only commits to
`main` once a day.

- **Clone, once per home** (sparse and blobless: never check out `2026/ww*` there, or a
  second, stale archive appears beside the live one):
  ```bash
  GIT_SSH_COMMAND="ssh -i $AKAO_REPO_ROOT/.state/.ssh/id_ed25519 -o IdentitiesOnly=yes" \
    git clone --filter=blob:none --sparse git@github.com:akao-amd/script-journal.git /root/script-journal
  git -C /root/script-journal sparse-checkout set 2026/ledger
  ```
  Use the same `GIT_SSH_COMMAND` for pulls and pushes; never put a token in a remote URL.
- **Before a brief:** `git pull --rebase`, read `index.md` and the relevant topic page,
  and write the brief's reading list from `templates/reading_list.md`. Prefer pasting
  the needed claim excerpts with their IDs and revisions; name the ledger commit. Give
  workers excerpts, not the ledger: they do not clone it.
- **After a task:** check each `CARD.md` against its evidence and scope, then promote:
  evidence or numbers within an existing claim's scope: commit; a new claim, a status
  change or a changed recommendation: commit and list it in the day's digest for the
  user; a decision only in the user's own words, into `decisions.md`. One commit per
  topic update, touching only `2026/ledger/`. Mark corrections with `supersedes`; set
  `disputed` on a recorded challenge. Add a new topic to `index.md`.
- **Daily digest and push:** in the day's summary, first section: ledger commits since
  the last digest (`git log --since=<last> -- 2026/ledger`), what changed per topic, and
  the questions waiting for the user. Then `git pull --rebase && git push` the ledger
  commits. Other controllers commit too: pull before you commit and before you push.
- **Check read logs.** A worker or engineer that opened paths outside its list without a
  reason is a finding for the digest, not a scolding; fix the list next time.

## You are also the tools' developer

Use the console checkout, `$AKAO_REPO_ROOT`, which supplies worker updates
([Fixing the tools](../../CLAUDE.md#fixing-the-tools)). Its git hooks build akao
and oaka; `akao init` ships committed changes only; do not refresh a measuring worker.

- **A worker patch**: copy it path-preservingly
  (`akao cp <nick>:<ww>/<name>/<NNNN>_<desc>/0001-x.patch :`), review it, apply it with
  `git -C "$AKAO_REPO_ROOT" am /<year>/<ww>/<name>/<NNNN>_<desc>/0001-x.patch`, test, and
  report the commit. The hooks rebuild akao and `oaka/bin` after commits, `git am`, `pull`
  and rebases that replay commits. After `reset` or a rebase that only fast-forwards, run
  `.githooks/post-commit` yourself, or both stay at the previous commit (ww49).
- **A worker push** (the user asked it to push to `origin/main`): its report names
  commit IDs. `git -C "$AKAO_REPO_ROOT" pull --rebase origin main`, then run the tests it
  could not run; report any failure.
- **Saved profiles** arrive as patches too. Profiles saved before 2026-10-10 under
  `/<year>/oaka/profiles`: `akao cp` them into `$AKAO_REPO_ROOT/oaka/profiles/<model>/`
  with any missing `extends` parents, fold layouts into the recipe as `[variant.<v>]`
  (one file per profile), and commit ([backlog](../../DEVELOPMENT.md#backlog)).
- Push only when the user asks.
