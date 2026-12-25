#!/bin/bash
# tsend.sh: type one message into an agent's tmux pane and submit it, verifying delivery.
#
#   tsend.sh <target> <text>
#   tsend.sh <target> -f <file>      a long message kept in the record (msg_<n>.txt)
#
# 1. Reads the pane first and refuses (exit 3), sending nothing, when it shows an approval or
#    selection prompt, an unsent paste or text in the input row (a draft): someone may be
#    deciding or typing. Answer prompts by hand under the controller skill's window rules.
#    Known input-row placeholders count as empty; anything else there is a draft. This cannot
#    see a user who is about to type: declaring the writing interval stays the caller's job.
#    Only the bottom input row counts: Claude Code and Codex echo sent and queued messages above
#    it with the same `>`/`❯`/`›` marks. A busy agent is fine: the message is queued.
# 2. Types the text literally (send-keys -l), then submits with a separate key (a combined send
#    becomes a paste with Enter inside; plain Enter does not submit in Codex): C-m, or Tab for a
#    busy Codex, which queues it for the end of its turn.
# 3. Captures the pane after TSEND_WAIT seconds (default 3); if an unsent "[Pasted ..." block
#    remains, sends the same key once more, unless a prompt has appeared: then it stops (exit 5) without
#    another key, since the message may already be in. Exit 4 if the paste still remains.
# Prints the pane's last TSEND_TAIL (default 15) non-empty lines. Checking that the agent
# acknowledged the task is still the caller's job.
set -euo pipefail

die() { echo "tsend.sh: $1" >&2; exit "${2:-1}"; }
[ $# -ge 2 ] || die "usage: tsend.sh <target> <text> | tsend.sh <target> -f <file>" 2
target=$1
if [ "$2" = -f ]; then
    [ $# -eq 3 ] || die "usage: tsend.sh <target> -f <file>" 2
    [ -f "$3" ] || die "no file $3" 2
    text=$(cat "$3")
else
    [ $# -eq 2 ] || die "quote the text as one argument" 2
    text=$2
fi
[[ -n ${text//[[:space:]]/} ]] || die "empty message" 2

# Claude Code draws its empty input row as `❯` + U+00A0 (12-22), which [[:space:]] misses:
# read no-break spaces as spaces, or an echoed `❯ message` above it looks like the bottom row.
capture() { tmux capture-pane -p -t "$target" | sed 's/\xc2\xa0/ /g'; }
tail_lines() { grep -v '^[[:space:]]*$' <<<"$1" | tail -n "${TSEND_TAIL:-15}" || true; }
PASTED='\[Pasted (Content|text)'
# Prompts of Claude Code and Codex that wait for a decision; a numbered menu with a cursor.
# The input row of Claude Code (`│ > text │`, `> text` or `❯ text`) and Codex (`› text`), and
# their empty-input placeholders.
INPUT='^[[:space:]]*(│[[:space:]]*)?(>|›|❯)([[:space:]](.*[^[:space:]│]))?[[:space:]]*(│)?[[:space:]]*$'
HINT='^(Try "|Ask Codex to do anything|Implement \{feature\}|Find and fix a bug in @|Write tests for @|Improve documentation in @|Explain this codebase|Summarize recent commits|Run /review on my current changes|Use /skills to list|Press up to edit queued messages)'
row() {  # print "<mark> <text>" of the bottom input row; status 1 if there is none
    local line found=""
    while IFS= read -r line; do
        [[ $line =~ $INPUT ]] && found="${BASH_REMATCH[2]} ${BASH_REMATCH[4]}"
    done <<<"$1"
    [ -n "$found" ] && printf '%s' "$found"
}
draft() {  # print the bottom input row's text unless it is empty or a placeholder
    local r text
    r=$(row "$1") || return 1
    text=${r#* }
    [ -n "$text" ] && ! [[ $text =~ $HINT ]] && printf '%s' "$text"
}
# Codex at work, judged from the current UI only: just above its composer (past blank and
# rule lines) sits either the queue block ("• Queued follow-up inputs", "↳" items, indented
# continuations, "shift+← edit ...") or the status row ("• Working (… esc to interrupt)").
# Earlier transcript text that mentions these words does not count.
codex_busy() {
    local lines=() i bottom=-1 line queue=0
    mapfile -t lines <<<"$1"
    for i in "${!lines[@]}"; do [[ ${lines[i]} =~ $INPUT ]] && bottom=$i; done
    [ "$bottom" -ge 0 ] || return 1
    for ((i = bottom - 1; i >= 0; i--)); do
        line=${lines[i]}
        [[ $line =~ ^[[:space:]─━]*$ ]] && continue
        if [[ $line =~ ^[[:space:]]*(•|◦)[[:space:]]Queued\ follow-up\ inputs ]]; then return 0; fi
        if [[ $line =~ ^[[:space:]]+(↳|shift\+←) ]] || { [ "$queue" = 1 ] && [[ $line =~ ^\ {4} ]]; }; then
            queue=1; continue
        fi
        [ "$queue" = 0 ] || return 1  # queue-looking lines without their header
        [[ $line =~ ^[[:space:]]*(•|◦)[[:space:]]Working.*esc\ to\ interrupt ]]
        return
    done
    return 1
}
submit_key() {
    local r
    r=$(row "$1") && [ "${r%% *}" = "›" ] && codex_busy "$1" && { echo Tab; return; }
    echo C-m
}
PROMPT='Do you want to (proceed|make this edit|create|allow)|Would you like to (run|make|proceed)|Allow this read|Is this a project you created or one you trust|Press enter to confirm|(❯|›)[[:space:]]*[0-9]+\.[[:space:]]'

screen=$(capture) || die "cannot read pane $target"
if grep -Eq "$PROMPT" <<<"$screen"; then
    tail_lines "$screen"
    die "pane $target shows a prompt waiting for a decision; nothing sent" 3
fi
if grep -Eq "$PASTED" <<<"$screen"; then
    tail_lines "$screen"
    die "pane $target holds an unsent paste; nothing sent" 3
fi
if draft "$screen" >/dev/null; then
    tail_lines "$screen"
    die "pane $target has text in its input row (a draft); nothing sent" 3
fi

key=$(submit_key "$screen")
tmux send-keys -t "$target" -l -- "$text"
sleep "${TSEND_PAUSE:-1}"
tmux send-keys -t "$target" "$key"
sleep "${TSEND_WAIT:-3}"
screen=$(capture)
if grep -Eq "$PROMPT" <<<"$screen"; then
    tail_lines "$screen"
    die "a prompt appeared in $target after the first submit; the message may be in; no more keys sent" 5
fi
if grep -Eq "$PASTED" <<<"$screen"; then
    tmux send-keys -t "$target" "$key"
    sleep "${TSEND_WAIT:-3}"
    screen=$(capture)
fi
tail_lines "$screen"
if grep -Eq "$PASTED" <<<"$screen"; then
    die "the paste in $target is still unsent after a second $key; look at the pane" 4
fi
echo "tsend.sh: sent to $target$([ "$key" = Tab ] && echo " (queued: the agent is busy)")"
