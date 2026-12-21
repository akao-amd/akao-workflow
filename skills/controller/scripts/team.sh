#!/bin/bash
# team.sh: an engineer team's record, launches, pings and inbox (controller skill, "Engineers").
#
#   team.sh init   <team dir> <engineer>...
#       Create the layout (idempotent): BOARD.md, brief/ requests/ results/ reviews/
#       questions/ inbox/ bin/, one notes dir per engineer, and bin/ping.sh for the brief.
#   team.sh launch <team dir> <engineer> <workdir> [--session <s>] [--force-key] -- <agent command>...
#       Run the agent in tmux window <engineer> of session <s> (default <controller>-<team>),
#       as the window's command, so no login shell starts; `exec bash` follows it.
#       First check that the tmux server's AMD_LLM_API_KEY equals this shell's: a new window
#       inherits the server's environment, which can be stale. Values are never printed;
#       only lengths. The command is appended to <team dir>/launch.log.
#   team.sh ping   <team dir> <you> <message>...
#       Append one numbered line to inbox/pings.log. Content goes in files; the line names them.
#   team.sh inbox  <team dir>
#       Print unacknowledged messages, marking those after the last read as NEW, and store the
#       read position as the line count of the snapshot just read (not when notes are written).
#   team.sh ack    <team dir> <n>...
#       Mark messages handled.
#
# TEAM_TZ sets the timestamps' zone (default Asia/Shanghai, the user's).
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SELF="$HERE/$(basename "${BASH_SOURCE[0]}")"
RESERVED=" brief requests results reviews questions inbox bin "

die() { echo "team.sh: $*" >&2; exit 1; }
usage() { sed -n '2,20p' "$SELF" | sed 's/^# \{0,1\}//' >&2; exit 2; }
now() { TZ=${TEAM_TZ:-Asia/Shanghai} date '+%m-%d %H:%M %Z'; }

team_dir() {
    [ -d "$1" ] || die "no team dir $1 (team.sh init first)"
    (cd "$1" && pwd)
}

check_name() {
    [[ $1 =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || die "'$1' is not a plain name (letters, digits, . _ -)"
    [[ $RESERVED != *" $1 "* ]] || die "'$1' is a team directory name, not an engineer"
}

# Run "$@" holding the inbox lock.
locked() {
    local t=$1; shift
    exec 9>>"$t/inbox/.lock"
    flock 9
    "$@"
    exec 9>&-
}

cmd_init() {
    [ $# -ge 2 ] || usage
    local t=$1; shift
    mkdir -p "$t"
    t=$(team_dir "$t")
    for e in "$@"; do check_name "$e"; done
    mkdir -p "$t"/{brief,requests,results,reviews,questions,inbox,bin}
    touch "$t/inbox/pings.log" "$t/inbox/acked"
    local e
    for e in "$@"; do mkdir -p "$t/$e"; done
    if [ ! -e "$t/BOARD.md" ]; then
        {
            echo "# BOARD — team $(basename "$t") (the controller writes this file)"
            echo "| owner | assignment | write scope | state |"
            echo "|---|---|---|---|"
            for e in "$@"; do echo "| $e | | | |"; done
            echo
            echo "Inbox: inbox/pings.log; \`team.sh inbox\` lists unacknowledged messages, \`team.sh ack <n>\`."
        } >"$t/BOARD.md"
    fi
    cat >"$t/bin/ping.sh" <<EOF
#!/bin/bash
# ping.sh <you> <message>: one numbered line to the controller's inbox; the message names a file.
exec bash $(printf '%q' "$SELF") ping $(printf '%q' "$t") "\$@"
EOF
    chmod +x "$t/bin/ping.sh"
    echo "team $t: engineers $*; ping with $t/bin/ping.sh <you> <message>"
}

append_ping() {
    local t=$1 you=$2 msg=$3 n
    n=$(( $(cat "$t/inbox/seq" 2>/dev/null || echo 0) + 1 ))
    echo "$n" >"$t/inbox/seq"
    printf '%s #%d %s: %s\n' "$(now)" "$n" "$you" "$msg" >>"$t/inbox/pings.log"
    echo "queued for the controller as #$n"
}

cmd_ping() {
    [ $# -ge 3 ] || usage
    local t you=$2 msg
    t=$(team_dir "$1"); shift 2
    check_name "$you"
    [ -d "$t/$you" ] || die "'$you' is not an engineer of $t"
    msg="$*"
    [[ -n ${msg//[[:space:]]/} ]] || die "empty message"
    [[ $msg != *$'\n'* && $msg != *$'\r'* ]] || die "one line only: put content in a file and name it"
    locked "$t" append_ping "$t" "$you" "$msg"
}

read_inbox() {
    local t=$1 prev lines=() n=0 line id new unacked=()
    prev=$(cat "$t/inbox/read_pos" 2>/dev/null || echo 0)
    mapfile -t lines <"$t/inbox/pings.log"
    declare -A acked=()
    while read -r id; do [ -n "$id" ] && acked[$id]=1; done <"$t/inbox/acked"
    for line in "${lines[@]}"; do
        n=$((n + 1))
        [[ $line =~ \ \#([0-9]+)\  ]] || continue
        id=${BASH_REMATCH[1]}
        [ -z "${acked[$id]:-}" ] || continue
        new="    "; [ "$n" -le "$prev" ] || new="NEW "
        echo "$new$line"
        unacked+=("#$id")
    done
    echo "$n" >"$t/inbox/read_pos"
    echo "-- unacknowledged: ${#unacked[@]}${unacked:+ (${unacked[*]})}; read position $n (was $prev)"
}

cmd_inbox() {
    [ $# -eq 1 ] || usage
    local t; t=$(team_dir "$1")
    locked "$t" read_inbox "$t"
}

append_acks() {
    local t=$1 n; shift
    local seq; seq=$(cat "$t/inbox/seq" 2>/dev/null || echo 0)
    for n in "$@"; do
        n=${n#\#}
        [[ $n =~ ^[0-9]+$ ]] && [ "$n" -ge 1 ] && [ "$n" -le "$seq" ] || die "no message #$n"
    done
    for n in "$@"; do
        n=${n#\#}
        grep -qx "$n" "$t/inbox/acked" || echo "$n" >>"$t/inbox/acked"
        echo "acked #$n"
    done
}

cmd_ack() {
    [ $# -ge 2 ] || usage
    local t; t=$(team_dir "$1"); shift
    locked "$t" append_acks "$t" "$@"
}

# Print the value of NAME in tmux's global (-g) or a session's (-t <s>) environment; status 1
# when it is unset there.
tmux_env() {
    local out
    out=$(tmux show-environment "$@" AMD_LLM_API_KEY 2>/dev/null) || return 1
    [[ $out == AMD_LLM_API_KEY=* ]] || return 1
    printf '%s' "${out#AMD_LLM_API_KEY=}"
}

same() { [ "$(printf '%s' "$1" | sha256sum)" = "$(printf '%s' "$2" | sha256sum)" ]; }

check_key() {
    local session=$1 ours=${AMD_LLM_API_KEY:-} theirs where flag
    [ -n "$ours" ] || die "AMD_LLM_API_KEY is not set in this shell; export it first"
    if ! tmux list-sessions >/dev/null 2>&1; then
        echo "key: no tmux server yet; the new one inherits this shell's environment"
        return 0
    fi
    where="global" flag="-g"
    theirs=$(tmux_env -g) || theirs=""
    if tmux has-session -t "=$session" 2>/dev/null && tmux_env -t "$session" >/dev/null; then
        where="session $session" flag="-t $session"
        theirs=$(tmux_env -t "$session")
    fi
    if same "$ours" "$theirs"; then
        echo "key: tmux $where AMD_LLM_API_KEY matches this shell's (${#ours} chars)"
        return 0
    fi
    echo "team.sh: tmux $where AMD_LLM_API_KEY differs from this shell's" \
         "(tmux: ${#theirs} chars, here: ${#ours} chars); a new window would inherit tmux's." >&2
    echo "  fix: tmux set-environment $flag AMD_LLM_API_KEY \"\$AMD_LLM_API_KEY\" (or --force-key)" >&2
    return 1
}

cmd_launch() {
    [ $# -ge 3 ] || usage
    local t eng=$2 dir=$3 session="" force=0
    t=$(team_dir "$1"); shift 3
    while [ $# -gt 0 ]; do
        case $1 in
            --session) [ $# -ge 2 ] || usage; session=$2; shift 2 ;;
            --force-key) force=1; shift ;;
            --) shift; break ;;
            *) die "unknown option '$1' (put the agent command after --)" ;;
        esac
    done
    [ $# -ge 1 ] || die "no agent command after --"
    check_name "$eng"
    [ -d "$t/$eng" ] || die "'$eng' is not an engineer of $t (team.sh init $t $eng)"
    [ -d "$dir" ] || die "no workdir $dir"
    dir=$(cd "$dir" && pwd)
    if [ -z "$session" ]; then
        local controller=${AKAO_CONTROLLER:-$(basename "$(dirname "$t")")} team
        team=$(basename "$t"); team=${team#[0-9][0-9][0-9]_}
        session="$controller-$team"
    fi
    local cmd="" a
    for a in "$@"; do cmd+="${cmd:+ }$(printf '%q' "$a")"; done
    if [ -n "${AMD_LLM_API_KEY:-}" ] && [[ $cmd == *"$AMD_LLM_API_KEY"* ]]; then
        die "the agent command contains the key's value; agents read it from the environment"
    fi
    check_key "$session" || [ "$force" = 1 ] || exit 1

    local full="$cmd; exec bash"
    if tmux has-session -t "=$session" 2>/dev/null; then
        if tmux list-windows -t "=$session" -F '#{window_name}' | grep -qxF -- "$eng"; then
            die "session $session already has a window '$eng'; read it before relaunching"
        fi
        tmux new-window -d -t "=$session:" -n "$eng" -c "$dir" "$full"
    else
        tmux new-session -d -s "$session" -n "$eng" -c "$dir" "$full"
    fi
    local rec
    rec="$(now) $eng session=$session dir=$dir cmd=$cmd"
    echo "$rec" >>"$t/launch.log"
    echo "launched: $rec"
}

[ $# -ge 1 ] || usage
sub=$1; shift
case $sub in
    init) cmd_init "$@" ;;
    launch) cmd_launch "$@" ;;
    ping) cmd_ping "$@" ;;
    inbox) cmd_inbox "$@" ;;
    ack) cmd_ack "$@" ;;
    -h|--help|help) usage ;;
    *) die "unknown subcommand '$sub'" ;;
esac
