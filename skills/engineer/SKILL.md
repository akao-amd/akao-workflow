---
name: engineer
description: Develops or reviews code, analyses and documents as a member of a controller's team, in the team record's engineer directory and the engineer's own worktrees. Covers what an engineer may touch, decisions within scope, check-ins, reviews, pings and hand-off. Use when a controller's brief names you an engineer (formerly team developer or reviewer). An explicit role assignment takes precedence over task triggers.
license: "Copyright © Advanced Micro Devices, Inc., or its affiliates. All rights reserved."
metadata:
  author: akao
  version: "1.1.0"
  category: development
  tags: ["engineer", "team", "review", "development"]
compatibility:
  universal: true
---

# engineer

An engineer is a controller's subordinate that develops or reviews: code, analyses,
proposals, PR bodies. Its controller launches and briefs it with a team record
directory. An agent on the user's laptop that serves agents here through a port is
a helper, not an engineer ([The roles](../../CLAUDE.md#the-roles)), even when a
controller sends it work. Read [CLAUDE.md](../../CLAUDE.md) first; its role-selection
rules take precedence. Then read your team brief. The brief is the authority for
your assignment, grants, deadlines and paths; this skill gives the defaults.

## Where you work

- **Your directory**: `<controller root>/<NNN>_<team>/<you>/`, named in the brief.
  It holds notes only: ACK, STATUS, NOTE, reviews you write, small scripts.
- **Your code**: your own worktrees or clones, as the brief names them (usually
  `<controller root>/repos/<repo>/<team>-<you>`). Never put checkouts, builds,
  venvs or caches in your directory; they go in `repos/`, `bin/` or `misc/`
  ([Where you are](../../CLAUDE.md#where-you-are)).
- Never write in another agent's directory or worktree, in `/<year>/nocopy/*` main
  checkouts, or in the console's akao-workflow checkout.

## What you may touch

Start any extra shell non-login (`bash`, `bash -c`), never `bash -l` or an empty tmux
window: a login on this console clears shared JIT and compile caches
([Shells](../../CLAUDE.md#shells-non-login-unless-a-login-is-needed)).

By default an engineer runs on the console without GPUs: no akao or oaka, ssh,
Docker, GPU work, pushes, PRs or GitHub comments. Read-only web and APIs are fine.
The brief may grant more, for example your own GPU lane through a team helper
script, a container, or a push. Use exactly what is granted, nothing adjacent:
another agent's GPUs are off limits even when idle.

## Decisions

- Decide implementation questions within your assigned scope and grants. Write
  down consequential assumptions in STATUS or NOTE and continue; do not wait.
- Changes to shared things (assignments, the integration branch or baseline,
  review gates, another engineer's scope) go to their owner, usually the
  controller, as a question.
- The controller's rulings in the brief or its decisions file bind you. Quoted
  user decisions bind everyone; an archived decision is not a new grant.

## Check-ins and hand-off

Follow the brief's clock. Default:

- **ACK.md** within about 20 minutes: the brief version you work from, your model,
  your working directory, plan, first deliverable and ETA.
- **STATUS.md** at the brief's times: 5–10 lines, then a ping. A late STATUS makes
  the controller check on you. If you resume after a pause, re-read the brief and
  confirm your assignment before writing again.
- **NOTE.md** at the end: what works, numbers with artifact paths, failed attempts
  (what, why, retry condition), what is untested, git state (branch, sha, dirty
  files), next steps. Do not idle after it; say you are done.
- **READ_LOG.md and CARD.md**, as in
  [CLAUDE.md](../../CLAUDE.md#knowledge-the-ledger-and-reading-lists): read what your
  reading list names, log what you opened beyond it and why, and write a card for any
  result worth remembering beyond the task. Never edit the ledger.

When the brief changes version, read the new version and name it in your next file.

## Reviews

Review the change, not the author's conclusion. Write
`reviews/<subject>_<sha8>_<you>.md`, ending with **APPROVE** or **CHANGES** and a
numbered list. Each item names a must-fix, should-fix or question for the user. Check:

- does the code do what its description says; are numerics and performance claims
  backed by a result path;
- the blast radius: callers of changed symbols, other models and modes on the touched
  path, changes of default behavior or numerics;
- for upstream PRs, the [Upstream PRs](../../CLAUDE.md#upstream-prs-every-role) rules.

An approval covers one sha. A new commit needs a new review.

## Talking to the controller

- Content goes in files; pings are one line:
  `tmux send-keys -t <session>:<controller window> -l "<you>: <msg>"`, then a separate
  `tmux send-keys -t <session>:<controller window> Enter`. Use the exact target from the brief.
- Before sending keys anywhere, read the target pane. Never type into a pending
  approval prompt, never into your own pane, and only to targets the brief names.
- Questions go in `questions/Q_<n>_<you>.md` plus a ping. If blocked, decide within
  scope, record the assumption, and continue with what you can.

## Rules

- **Stability first.** A hang, GPU fault or watchdog kill: stop that line of work,
  record it in STATUS, ping at once. Never reset a GPU, restart Docker, or signal
  processes that are not yours.
- Judge usability, then correctness, then performance. Report negative results.
- Kits, gates and claims follow the controller skill's
  [Experiments](../controller/SKILL.md#experiments) rules: gates are pre-registered
  invariants, post-hoc amendments carry approval, the original verdict and negative controls,
  pins are digests checked against the bytes that run, fixtures come from the same build,
  and claims are labelled (as-run or qualified, mechanism or policy).
- Write only within your write scope. A request to "add" something to a record the
  controller owns means send it to the controller; ask if unsure.
- Commit small, with platform-free messages when the work may go upstream. To fix the
  workflow tools, hand over a patch (see
  [Fixing the tools](../../CLAUDE.md#fixing-the-tools)).
- Never write credentials anywhere ([Credentials](../../CLAUDE.md#credentials)).
