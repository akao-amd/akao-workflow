# Accident stories

The incidents behind the rules in CLAUDE.md, the skills and the references. Rules state what to do and
keep a short tag (for example `(ww43)`) that points here; this file tells what happened. Read it on
demand: when a rule's reason matters, or before changing or dropping a rule.

One entry per incident: `### <tag>: <one-line title>`, then what happened, its cost, and the rules it
produced (with their file and section). Newest first within each section.

## Shared, controller and engineer (CLAUDE.md, skills/controller, skills/engineer)

### ww52 yer 010: Codex 6.2 sessions died

A Codex engineer on gpt-6.2-sol died three times in 45 minutes with
`invalid_encrypted_content`. A probe (yer 010) showed the 6.2 gateway URL alternating between two
backends, while 6.1 used one; other controllers' Codex sessions on clients 0.176 and 0.179 failed the
same way (yer 014), so not the client. Rule:
controller "Engineers: your team", launch (gpt62sol only while the probe names one deployment);
user ruling 12-21. Recovery tool: `team.sh respawn`.

### ww52 yer 004: a stale key in tmux

The controller checked only that `AMD_LLM_API_KEY` was *set* in the tmux server's environment; its
value was agent.sh's placeholder from `~/.bashrc`, so new engineer windows got 401s. The
same stale-environment failure happened in ww48 (096). Rules: controller "Engineers: your team"
(windows inherit the server's environment); `team.sh launch` compares the values (lengths only).

### ww52 pr_renewer 010: pings to another pane

A controller derived its own pane from a target-less `tmux display -p`, which answers with the pane
the user is viewing. For an hour the team's pings went to another controller. Rule: controller
"Engineers: your team" (your pane is `$TMUX_PANE`); pings now go to the team's inbox file.

### modelos_research: a multi-day team

A research team run on ticks for days (12-16..19) lost GPU windows at its seams. Four hand-written
approval lines went wrong; one cost a GPU window. An inbox read position taken when writing notes,
not from the lines shown, skipped two messages and lost a 45-minute GPU window. A predicate tested only
on synthetic fixtures expected 1 operation per window; all 10,643 real windows had 2. A kit verified a
path, then reopened or imported it, and ran unpinned code. `perf record` on a VM added 221% host
cycles. Kits took 3–6 review rounds for GPU windows of 1–15 minutes. Rules: controller "Running a team
for days" and "Experiments" (kits, gates and claims); `team.sh inbox`.

### ww49: a pinned model name failed

A launch that pinned a model name failed at the gateway (opt_weekend 013). Rule: controller "Engineers: your team" (use the default model unless the user names one).

### ww49: hangs buried as probe problems

On 12-01, three eager-server hangs were obscured in the reporting. Rule: controller "Stability first" (lead with
stability events, with a census).

### ww49: missed liveness checks

Checks that looked only at output files, not at log-line age, worker activity or text-only results in
windows, delayed hangs, results and reviews by 20–53 minutes. Rule: controller "Stability first"
(check liveness, not just output files).

### ww43: hidden results

Another config root (`AKAO_CONFIG_ROOT`) or host home, used to vary worker settings, hid 11.7 GB of
results. Rule: controller "Boxes and workers" (one state, one host
home).

### ww43: a vendor suite wedged a box

A vendor test suite run on shared GPUs wedged h21-5. Rule: controller "Briefs" (held resources and
exclusions).

### ww43: brief reviews caught dead paths

Reviews of experiment briefs caught dead measurement paths and incorrect ratio rules. Rule: controller "Briefs" (review experiment and
risky-change briefs first).

### ww43: box-to-box spread

A0 and B0 silicon differed, and even two B0 boxes differed by ~40%. Rules: controller "Experiments"
(choose the box first) and "Briefs" (silicon stepping).

### ww43: a study restarted twice

The arms and profiles to be filed or shipped changed after a study had started; it restarted twice.
Rule: controller "Experiments" (ask which arms and profiles will be filed first).

### Drift within a box

Spreads of ~1% appear on one device within an hour. Rule: controller "Experiments" (a drift
control; a small effect must exceed A-to-A drift).

### A core dump filled a disk

A 107 GB core dump filled a disk. Rule: controller "Briefs" (core dumps
excluded, `ulimit -c 0`).

### A token saved in settings.local.json

A GitHub token typed in an approved command was saved verbatim by Claude Code in
`.claude/settings.local.json`. `.claude/` is now git-ignored. Rule: CLAUDE.md "Credentials".

### 12-07: an AITER maintainer's review

An AITER maintainer's review of our PRs produced the first three upstream rules: look for existing PRs
before writing a kernel, prefer extending an existing kernel, and add tests only for what nothing else
reaches. Rule: skills/upstream-pr.

### Reviews that confirmed only our goal

Our own reviews of upstream PRs checked only our goal (one model, one arch); maintainers then found
bugs in other models and modes. Rule: skills/upstream-pr (review from the project's perspective;
blast radius) and engineer "Reviews".

## Worker and references (skills/worker, README, oaka/README, DEVELOPMENT, TEST)
