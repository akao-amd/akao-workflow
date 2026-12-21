# Accident stories

The incidents behind the rules in CLAUDE.md, the skills and the references. Rules state what to do and
keep a short tag (for example `(ww43)`) that points here; this file tells what happened. Read it on
demand: when a rule's reason matters, or before changing or dropping a rule.

One entry per incident: `### <tag>: <one-line title>`, then what happened, its cost, and the rules it
produced (with their file and section). Newest first within each section.

## Shared, controller and engineer (CLAUDE.md, skills/controller, skills/engineer)

<a id="yer-codex-62"></a>
### ww52 yer 010: Codex 6.2 sessions died

A Codex engineer on gpt-6.2-sol died three times in 45 minutes with
`invalid_encrypted_content`. A probe (yer 010) showed the 6.2 gateway URL alternating between two
backends, while 6.1 used one; other controllers' Codex sessions on clients 0.176 and 0.179 failed the
same way (yer 014), so not the client. Rule: controller "Engineers: your team", launch (gpt62sol only
while the probe names one deployment); user ruling 12-21. Recovery tool: `team.sh respawn`.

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

<a id="token-in-settings"></a>
### A token saved in settings.local.json

A GitHub token typed in an approved command was saved verbatim by Claude Code in
`.claude/settings.local.json`. `.claude/` is now git-ignored. Rule: CLAUDE.md "Credentials".

<a id="aiter-review"></a>
### 12-07: an AITER maintainer's review

An AITER maintainer's review of our PRs produced the first three upstream rules: look for existing PRs
before writing a kernel, prefer extending an existing kernel, and add tests only for what nothing else
reaches. Rule: skills/upstream-pr.

<a id="own-goal-reviews"></a>
### Reviews that confirmed only our goal

Our own reviews of upstream PRs checked only our goal (one model, one arch); maintainers then found
bugs in other models and modes. Rule: skills/upstream-pr (review from the project's perspective;
blast radius) and engineer "Reviews".

The ww49 eager-server hangs and 20–53-minute monitoring delays behind controller "Stability first"
are told once, in [Worker and references](#ww49-stability-reporting) and
[monitoring delays](#ww49-monitoring-delays).

## Worker and references (skills/worker, README, oaka/README, DEVELOPMENT, TEST)
