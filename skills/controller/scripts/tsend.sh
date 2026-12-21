#!/bin/bash
# tsend.sh: type one message into an agent's tmux pane and submit it, verifying delivery.
#
#   tsend.sh <target> <text>
#   tsend.sh <target> -f <file>      a long message kept in the record (msg_<n>.txt)
#
# 1. Reads the pane first and refuses (exit 3), sending nothing, when it shows an approval or
#    selection prompt or an unsent paste: someone may be deciding or typing. Answer prompts by
#    hand under the controller skill's window rules.
# 2. Types the text literally (send-keys -l), then submits with a separate C-m (a combined send
#    becomes a paste with Enter inside; plain Enter does not submit in Codex).
# 3. Captures the pane after TSEND_WAIT seconds (default 3); if an unsent "[Pasted ..." block
#    remains, sends C-m once more. Exit 4 if it still remains.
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

capture() { tmux capture-pane -p -t "$target"; }
tail_lines() { grep -v '^[[:space:]]*$' <<<"$1" | tail -n "${TSEND_TAIL:-15}" || true; }
PASTED='\[Pasted (Content|text)'
# Prompts of Claude Code and Codex that wait for a decision; a numbered menu with a cursor.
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

tmux send-keys -t "$target" -l -- "$text"
sleep "${TSEND_PAUSE:-1}"
tmux send-keys -t "$target" C-m
sleep "${TSEND_WAIT:-3}"
screen=$(capture)
if grep -Eq "$PASTED" <<<"$screen"; then
    tmux send-keys -t "$target" C-m
    sleep "${TSEND_WAIT:-3}"
    screen=$(capture)
fi
tail_lines "$screen"
if grep -Eq "$PASTED" <<<"$screen"; then
    die "the paste in $target is still unsent after a second C-m; look at the pane" 4
fi
echo "tsend.sh: sent to $target"
