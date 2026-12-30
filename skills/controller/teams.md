# Team coordination

## One mission per team

Give each team a short, unique mission name such as `parser_recovery` or
`client_retries`. Use letters, digits and underscores. The record number
orders directories. The name identifies the team across boards, inboxes,
worktrees and tmux. For example, after checking available numbers under
the verified controller root:

```bash
team=skills/controller/scripts/team.sh
parser="$root/002_parser_recovery"
client="$root/003_client_retries"
"$team" init "$parser" ada bob
"$team" init "$client" ada jo
"$team" inbox "$parser" "$client"
"$team" ack "$parser" 1    # after handling parser_recovery's message 1
```

- Use the [team procedure](SKILL.md#engineers-your-team) for each unit. Repeating
  names across teams is fine. Address Ada by the verified window ID or exact
  target `=ctl-parser_recovery:=ada` for controller `ctl`. Inbox IDs are local too.
- Keep a controller-owned numbered record of teams, interface agreements,
  dependencies, resource owners, integration order and acceptance tests.
  Give each shared file, GPU, port and time slot one owner across teams.
- Give each team its own versioned brief, board, reading list, branches and
  worktrees. Include local requests, reviews and peer logs in its reading list.
  Assign authors their request files and reviewers their review files. Relay
  pinned dependencies yourself. For direct cross-team contact, explicitly name
  both endpoints, topic, channel, allowed paths and duration in both briefs.

## Review and integration

Agree on interfaces and tests within the team. Split development and assign
reciprocal reviews, rotating in larger teams so everyone writes and reviews.
Track each request and verdict on the board. For example:

```bash
"$parser/bin/peer.sh" ada bob "Review requests/parse_ada.md"
"$parser/bin/peer.sh" bob ada "CHANGES reviews/parse_7ad893ab_bob.md"
```

[Peer logs](../engineer/SKILL.md#teamwork) do not wake agents. Set check-in
and review deadlines. Rerun `init` with the roster for older teams. It preserves
logs and boards. Helpers route by name without authenticating senders.
Keep write access scoped to the team.

Integrate only reviewed revisions in dependency order. Return changed code
for fresh review, run combined acceptance tests and report results per team
and for the whole change. Retire each session independently after handoff.

## Delegate permission prompts

One [granter](../granter/SKILL.md) can cover several teams. Give it a separate
record and session outside engineer write scopes. Preserve the user's grant
and follow the granter skill's checklist for each pane. Assign one responder
per pane. Use a fresh number and the usual agent launch procedure:

```bash
grants="$root/004_grants"
"$team" init "$grants" gate
# Prepare BRIEF.md, brief/v1.md and brief/open_gate.txt before launching.
"$team" launch "$grants" gate "$grants/gate" -- \
  "$AKAO_REPO_ROOT/utils/launch_agent.sh" --no-role --cwd "$grants/gate" claude
```

Explicitly assign the granter role in the opening. Name `CLAUDE.md`, the
granter skill, brief, notes directory and ping command by absolute path.
Confirm ACK, include this record in inbox and liveness checks and tell engineers
who handles prompts. Confirm handoff before changing responder, scope or agent.
Collect the decision log and unresolved prompts on retirement.
