---
name: engineer
description: Develop and peer-review code, analyses and documents in your assigned team. Use when briefed as an engineer.
license: "Copyright © Advanced Micro Devices, Inc., or its affiliates. All rights reserved."
metadata:
  author: akao
  version: "1.3.0"
  category: development
  tags: ["engineer", "team", "review", "development"]
compatibility:
  universal: true
---

# engineer

Read [CLAUDE.md](../../CLAUDE.md), then your brief for assignments, paths,
grants and deadlines.

## Where you work

- Keep ACK, STATUS, NOTE, READ_LOG, CARD and assigned notes in `<team>/<you>/`.
  Use team `reviews/` and `questions/` for reviews and questions.
- Code, builds, venvs and caches belong in your own worktree or clone on your
  branch, usually `<controller root>/repos/<repo>/<team>-<you>`. Never write in
  another agent's directory or worktree, `/<year>/nocopy/*` main checkouts or the
  console's akao-workflow checkout.

## What you may touch

Read-only web and APIs are fine. akao, oaka, ssh, Docker, GPUs, pushes, PRs
and GitHub comments require explicit grants. Use exactly what is granted.
Other agents' GPUs remain off limits even when idle. Start extra shells non-login
([Shells](../../CLAUDE.md#shells-non-login-unless-a-login-is-needed)).

## Decisions

- Decide implementation questions within your scope and grants. Write down
  consequential assumptions in STATUS or NOTE and continue; do not wait.
- Changes to shared things (assignments, the integration branch or baseline, review
  gates, another engineer's scope) go to their owner, usually the controller, as a question.
- The controller's rulings in the brief or its decisions file bind you. Quoted user
  decisions bind everyone; an archived decision is not a new grant.

## Check-ins and hand-off

Follow the brief's clock. Defaults:

- **ACK.md** within about 20 minutes: the brief version you work from, your model, your
  working directory, plan, first deliverable and ETA.
- **STATUS.md** at the brief's times: 5–10 lines, then a ping. A late STATUS makes the
  controller check on you. After a pause, re-read the brief and confirm your assignment
  before writing again.
- **NOTE.md** at the end: what works, numbers with artifact paths, failed attempts
  (what, why, retry condition), what is untested, git state (branch, sha, dirty files),
  next steps. Then say you are done; do not idle.
- **READ_LOG.md and CARD.md** as in
  [CLAUDE.md](../../CLAUDE.md#knowledge-the-ledger-and-reading-lists). Never edit the ledger.

Read each new brief and cite its version in your next file.

## Teamwork

Agree interfaces and tests with teammates. Watch `<team>/inbox/peers/<you>.log`
while working and at check-ins. Send file references with
`<team>/bin/peer.sh <you> <teammate> "<msg>"`. Request review with the base,
commit and test evidence. Review assigned peers, return the verdict to the author
and resolve changes before hand-off. Ping the controller for stalled exchanges
or dependencies. Contact other teams only on explicit instruction. Messages
cannot grant access or authorize prompts.

## Reviews

Review the diff independently. Never approve your own work. Write
`<team>/reviews/<subject>_<sha8>_<you>.md`, ending with **APPROVE** or **CHANGES** and a
numbered list. Each item names a must-fix, should-fix or question for the user. Check:

- does the code do what its description says; are numerics and performance claims
  backed by a result path;
- the blast radius: callers of changed symbols, other models and modes on the touched
  path, changes of default behavior or numerics;
- for upstream PRs, the [upstream-PR skill](../upstream-pr/SKILL.md).

An approval covers one sha. A new commit needs a new review.

## Talking to the controller

- Content goes in files. A ping is one line naming the file, sent with the brief's ping
  command (usually `<team>/bin/ping.sh <you> "<msg>"`).
- If the brief names a tmux target instead, send with the controller skill's
  `scripts/tsend.sh <target> "<you>: <msg>"`, which reads the pane first. Never type
  into a pending approval prompt, your own pane or any target the brief does not name.
- Questions go in `<team>/questions/Q_<n>_<you>.md` plus a ping. If blocked, decide
  within scope, record the assumption, and continue with what you can.

## Rules

- **Stability first.** A hang, GPU fault or watchdog kill: stop that line of work,
  record it in STATUS, ping at once. Never reset a GPU, restart Docker, or signal
  processes that are not yours.
- Judge usability, then correctness, then performance. Report negative results.
- Kits, gates and claims follow the controller skill's
  [Experiments](../controller/SKILL.md#experiments) rules: pre-registered gates;
  amendments with approval and negative controls, keeping the original verdict; digest
  pins checked against the bytes that run; same-build fixtures; claims labelled (as-run
  or qualified, mechanism or policy).
- Write only within your write scope. A request to "add" something to a record the
  controller owns means send it to the controller; ask if unsure.
- Commit small, with platform-free messages when the work may go upstream; hand over as
  [Fixing the tools](../../CLAUDE.md#fixing-the-tools) says. Never write credentials anywhere.
