#!/bin/bash
# team.sh: a team's record, launches, pings and inbox (controller skill, "Engineers").
#
#   team.sh init   <team dir> <agent>...
#       Create the layout (idempotent): BOARD.md, brief/ requests/ results/ reviews/
#       questions/ inbox/ bin/, one notes dir per agent, bin/ping.sh and bin/peer.sh.
#   team.sh launch <team dir> <agent> <workdir> [--session <s>] [--force-key] -- <agent command>...
#       Run the agent in tmux window <agent> of session <s> (default <controller>-<team>),
#       as the window's command, so no login shell starts; `exec bash` follows it.
#       First check that the tmux server's AMD_LLM_API_KEY equals this shell's: a new window
#       inherits the server's environment, which can be stale. Values are never printed;
#       only lengths. The command is recorded in <team dir>/launch.log and, for respawn, in
#       <controller root>/.<team dir name>.launch.log, outside what engineers may write.
#   team.sh respawn <team dir> <agent> [--force-key] [--no-open] [--new-session]
#                   [--ignore-recorded-window] [--dir <workdir>] [-- <agent command>...]
#       After an agent exits or crashes (Claude or Codex alike), rerun its last recorded command
#       (or the one after --, for example a changed Codex profile) in its window: same window,
#       found by id even if renamed (moved elsewhere, it must be idle), same directory, a
#       fresh conversation; key checks as for
#       launch. Then send brief/open_<agent>.txt with tsend.sh once the pane shows an input
#       row (up to RESPAWN_WAIT s, default 90). Refuses, changing nothing, while any pane of the
#       window runs anything but an idle shell, when that cannot be read, and when the session
#       is gone (unless --new-session). With no controller record (teams launched before it),
#       give --dir and the command.
#   team.sh ping   <team dir> <you> <message>...
#       Append one numbered line to inbox/pings.log. Content goes in files; the line names them.
#   team.sh peer   <team dir> <you> <teammate> <message>...
#       Notify a teammate in inbox/peers/<teammate>.log without paging the controller.
#   team.sh inbox  <team dir>...
#       Print unacknowledged messages, marking those after the last read as NEW, and store the
#       read position as the line count of the snapshot just read (not when notes are written).
#   team.sh ack    <team dir> <n>...
#       Mark messages handled in that team only.
#
# TEAM_TZ sets the timestamps' zone (default Asia/Shanghai, the user's).
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SELF="$HERE/$(basename "${BASH_SOURCE[0]}")"
RESERVED=" brief requests results reviews questions inbox bin BRIEF.md BOARD.md launch.log "
# Values agent.sh writes before a real key is supplied.
PLACEHOLDERS=" your-api-key-here "

die() { echo "team.sh: $*" >&2; exit 1; }
usage() { sed -n '2,/^set -euo/p' "$SELF" | sed '$d; s/^# \{0,1\}//' >&2; exit 2; }
now() { TZ=${TEAM_TZ:-Asia/Shanghai} date '+%m-%d %H:%M %Z'; }

team_dir() {
    [ -d "$1" ] || die "no team dir $1 (team.sh init first)"
    (cd "$1" && pwd)
}

check_name() {
    [[ $1 =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || die "'$1' is not a plain name (letters, digits, . _ -)"
    [[ $RESERVED != *" $1 "* ]] || die "'$1' is a team record name, not an agent"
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
    local t=$1 e sub; shift
    mkdir -p "$t"
    t=$(team_dir "$t")
    for e in "$@"; do
        check_name "$e"
        [ ! -L "$t/$e" ] || die "$t/$e is a symlink"
        [ ! -e "$t/$e" ] || [ -d "$t/$e" ] || die "$t/$e exists and is not a directory"
    done
    mkdir -p "$t"/{brief,requests,results,reviews,questions,inbox,bin}
    [ ! -L "$t/inbox" ] && [ ! -L "$t/inbox/peers" ] || die "symlinked inbox"
    mkdir -p "$t/inbox/peers"
    touch "$t/inbox/pings.log" "$t/inbox/acked"
    for e in "$@"; do
        mkdir -p "$t/$e"
        [ ! -L "$t/inbox/peers/$e.log" ] || die "symlinked peer log"
        touch "$t/inbox/peers/$e.log"
    done
    if [ ! -e "$t/BOARD.md" ]; then
        {
            echo "# BOARD — team $(basename "$t") (the controller writes this file)"
            echo "| owner | assignment | write scope | reviewer | state |"
            echo "|---|---|---|---|---|"
            for e in "$@"; do echo "| $e | | | | |"; done
            echo
            echo "Use \`team.sh inbox <dir>\` and \`team.sh ack <dir> <n>\` for controller pings."
        } >"$t/BOARD.md"
    fi
    for sub in ping peer; do
        cat >"$t/bin/$sub.sh" <<EOF
#!/bin/bash
exec bash $(printf '%q' "$SELF") $sub $(printf '%q' "$t") "\$@"
EOF
        chmod +x "$t/bin/$sub.sh"
    done
    echo "team $t: agents $*; ping with $t/bin/ping.sh <you> <message>"
}

append_ping() {
    local t=$1 you=$2 msg=$3 n
    n=$(( $(cat "$t/inbox/seq" 2>/dev/null || echo 0) + 1 ))
    echo "$n" >"$t/inbox/seq"
    printf '%s #%d %s: %s\n' "$(now)" "$n" "$you" "$msg" >>"$t/inbox/pings.log"
    echo "queued for the controller as #$n"
}

check_message() {
    [[ -n ${1//[[:space:]]/} ]] || die "empty message"
    [[ $1 != *$'\n'* && $1 != *$'\r'* ]] || die "one line only: put content in a file and name it"
}

cmd_ping() {
    [ $# -ge 3 ] || usage
    local t you=$2
    t=$(team_dir "$1"); shift 2
    check_name "$you"
    [ -d "$t/$you" ] || die "'$you' is not an agent of $t"
    check_message "$*"
    locked "$t" append_ping "$t" "$you" "$*"
}

# Guard against accidental delivery through links to another team. Names do not authenticate senders.
append_peer() {
    local t=$1 from=$2 to=$3 msg=$4 e
    [ ! -L "$t/inbox/peers" ] || die "symlinked peer directory"
    for e in "$from" "$to"; do
        check_name "$e"
        [[ -d $t/$e && ! -L $t/$e && -f $t/inbox/peers/$e.log && ! -L $t/inbox/peers/$e.log ]] ||
            die "'$e' is not a registered teammate of $t (run team.sh init)"
    done
    [ "$from" != "$to" ] || die "choose another teammate"
    check_message "$msg"
    printf '%s %s: %s\n' "$(now)" "$from" "$msg" >>"$t/inbox/peers/$to.log"
}

cmd_peer() {
    [ $# -ge 4 ] || usage
    local t from=$2 to=$3
    t=$(team_dir "$1"); shift 3
    [ ! -L "$t/inbox" ] || die "symlinked inbox"
    locked "$t" append_peer "$t" "$from" "$to" "$*"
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
    [ $# -ge 1 ] || usage
    local dir t failed=0
    for dir in "$@"; do
        if ! t=$(team_dir "$dir"); then failed=1; continue; fi
        if [[ ! -f $t/inbox/pings.log || ! -f $t/inbox/acked ]]; then
            echo "team.sh: incomplete inbox in $t" >&2
            failed=1
            continue
        fi
        [ "$#" -eq 1 ] || printf '== %s ==\n' "$t"
        locked "$t" read_inbox "$t"
    done
    return "$failed"
}

append_acks() {
    local t=$1 n; shift
    local seq; seq=$(cat "$t/inbox/seq" 2>/dev/null || echo 0)
    for n in "$@"; do
        n=${n#\#}
        [[ $n =~ ^[0-9]{1,9}$ ]] && [ $((10#$n)) -ge 1 ] && [ $((10#$n)) -le "$seq" ] ||
            die "no message #$n"
    done
    for n in "$@"; do
        n=$((10#${n#\#}))
        grep -qx "$n" "$t/inbox/acked" || echo "$n" >>"$t/inbox/acked"
        echo "acked #$n"
    done
}

cmd_ack() {
    [ $# -ge 2 ] || usage
    local t; t=$(team_dir "$1"); shift
    locked "$t" append_acks "$t" "$@"
}

# Print AMD_LLM_API_KEY's value in tmux's global (-g) or a session's (-t <s>) environment.
# Status 1: not set there; 2: explicitly removed there (`-AMD_LLM_API_KEY`), which hides
# the global value from that session's new windows.
tmux_env() {
    local out
    out=$(tmux show-environment "$@" AMD_LLM_API_KEY 2>/dev/null) || return 1
    [ "$out" != "-AMD_LLM_API_KEY" ] || return 2
    [[ $out == AMD_LLM_API_KEY=* ]] || return 1
    printf '%s' "${out#AMD_LLM_API_KEY=}"
}

placeholder() { [[ $PLACEHOLDERS == *" $1 "* ]]; }

same() { [ "$(printf '%s' "$1" | sha256sum)" = "$(printf '%s' "$2" | sha256sum)" ]; }

check_key() {
    local session=$1 ours=${AMD_LLM_API_KEY:-} theirs="" where="global" flag="-g" rc=1
    [ -n "$ours" ] || die "AMD_LLM_API_KEY is not set in this shell; export it first"
    ! placeholder "$ours" || die "this shell's AMD_LLM_API_KEY is agent.sh's placeholder, not a key"
    if ! tmux list-sessions >/dev/null 2>&1; then
        echo "key: no tmux server yet; the new one inherits this shell's environment"
        return 0
    fi
    if tmux has-session -t "=$session" 2>/dev/null; then
        theirs=$(tmux_env -t "$session") && rc=0 || rc=$?
        [ "$rc" = 1 ] || { where="session $session"; flag="-t $session"; }
    fi
    if [ "$rc" = 1 ]; then
        theirs=$(tmux_env -g) && rc=0 || rc=$?
    fi
    if [ "$rc" != 0 ]; then
        echo "team.sh: tmux $where environment does not pass AMD_LLM_API_KEY on" \
             "($([ "$rc" = 2 ] && echo removed || echo unset) there); a new window would have none." >&2
        echo "  fix: tmux set-environment $flag AMD_LLM_API_KEY \"\$AMD_LLM_API_KEY\" (or --force-key)" >&2
        return 1
    fi
    if placeholder "$theirs"; then
        echo "team.sh: tmux $where AMD_LLM_API_KEY is agent.sh's placeholder, not a key." >&2
        echo "  fix: tmux set-environment $flag AMD_LLM_API_KEY \"\$AMD_LLM_API_KEY\" (or --force-key)" >&2
        return 1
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
    [ -d "$t/$eng" ] || die "'$eng' is not an agent of $t (team.sh init $t $eng)"
    [ -d "$dir" ] || die "no workdir $dir"
    dir=$(cd "$dir" && pwd)
    if [ -z "$session" ]; then
        local controller=${AKAO_CONTROLLER:-$(basename "$(dirname "$t")")} team
        team=$(basename "$t"); team=${team#[0-9][0-9][0-9]_}
        session="$controller-$team"
    fi
    local cmd="" a
    for a in "$@"; do  # the raw arguments: quoting would disguise the value
        if [ -n "${AMD_LLM_API_KEY:-}" ] && [[ $a == *"$AMD_LLM_API_KEY"* ]]; then
            die "the agent command contains the key's value; agents read it from the environment"
        fi
        cmd+="${cmd:+ }$(printf '%q' "$a")"
    done
    logs_writable "$t"
    check_key "$session" || [ "$force" = 1 ] || exit 1

    local full="$cmd; exec bash" wid
    if tmux has-session -t "=$session" 2>/dev/null; then
        if tmux list-windows -t "=$session" -F '#{window_name}' | grep -qxF -- "$eng"; then
            die "session $session already has a window '$eng'; read it before relaunching"
        fi
        wid=$(tmux new-window -d -P -F '#{window_id}' -t "=$session:" -n "$eng" -c "$dir" "$full")
    else
        wid=$(tmux new-session -d -P -F '#{window_id}' -s "$session" -n "$eng" -c "$dir" "$full")
    fi
    record "$t" "launched" "$eng session=$session window=$wid dirq=$(printf '%q' "$dir") cmd=$cmd"
}

# The controller's own copy of the launch records, beside the team dir: engineers may write
# the team dir, so respawn never takes a command from <team dir>/launch.log.
private_log() { echo "$(dirname "$1")/.$(basename "$1").launch.log"; }

logs_writable() {
    local f
    for f in "$1/launch.log" "$(private_log "$1")"; do
        [ ! -e "$f" ] || [ -f "$f" ] || die "$f is not a file"
        touch "$f" 2>/dev/null || die "cannot write $f"
    done
}

record() {  # record <team dir> <verb> <entry without time>
    local rec; rec="$(now) $3"
    echo "$rec" >>"$1/launch.log"
    echo "$rec" >>"$(private_log "$1")"
    echo "$2: $rec"
}

# Undo printf %q for a word of plain characters and backslash escapes (`\ `, `\'`, ...);
# status 1 for anything else, such as $'...' quoting or an unescaped quote. No eval.
unq() {
    local w=$1 out="" c
    [[ $w != '$'* ]] || return 1
    while [ -n "$w" ]; do
        c=${w:0:1}; w=${w:1}
        case $c in
            \\) [ -n "$w" ] || return 1; c=${w:0:1}; w=${w:1} ;;
            \'|\") return 1 ;;
        esac
        out+=$c
    done
    printf '%s' "$out"
}

# Set L_SESSION, L_WINDOW, L_DIR, L_CMD from <agent>'s last entry in a launch log. Entries name the
# directory as `dirq=<%q word>`, which has no unescaped space, so the command (the rest of
# the line) may contain anything, " cmd=" included. Older entries wrote `dir=<raw path>`:
# for those the first " cmd=" ends the path.
last_launch() {
    local log=$1 eng=$2 line found="" rest
    while IFS= read -r line; do
        [[ $line =~ ^[^\ ]+\ [^\ ]+\ [^\ ]+\ ${eng//./\\.}(\ respawn)?\ session=([^ ]+)(\ window=(@[0-9]+))?\ (dirq?=.*)$ ]] ||
            continue
        L_SESSION=${BASH_REMATCH[2]}; L_WINDOW=${BASH_REMATCH[4]}; rest=${BASH_REMATCH[5]}; found=1
        if [[ $rest =~ ^dirq=((\\.|[^\\ ])+)\ cmd=(.+)$ ]]; then
            L_DIR=$(unq "${BASH_REMATCH[1]}") || die "launch.log: cannot decode the directory of: $line"
            L_CMD=${BASH_REMATCH[3]}
        elif [[ $rest == dir=*" cmd="?* ]]; then
            rest=${rest#dir=}
            L_DIR=${rest%%" cmd="*}; L_CMD=${rest#*" cmd="}
        else
            die "launch.log: unreadable entry: $line"
        fi
    done <"$log"
    [ -n "$found" ]
}

# A window runs "<cmd>; exec bash": while the agent (or a wrapper) runs, the pane's shell has
# a child, or the pane's process is the agent itself (an `exec`); after it exits, the pane is
# an idle shell, or dead. Print what still runs in a live pane ("" if it is an idle shell);
# status 1 if the pane or the process table cannot be read (callers then change nothing).
pane_busy() {
    local pid=$1 table
    [[ $pid =~ ^[1-9][0-9]*$ ]] || return 1
    table=$(ps -e -o pid=,ppid=,comm=) || return 1
    awk -v p="$pid" '$1 == p { seen = 1; self = $3 } $2 == p { k = k (k ? "," : "") $3 }
        END { if (!seen) exit 1
              if (self !~ /^-?(bash|sh|dash|zsh)$/) k = self (k ? "," k : "")
              print k }' <<<"$table"
}

# Refuse unless every pane of window $1 is dead or an idle shell.
window_idle() {
    local w=$1 label=$2 panes line dead pid busy n=0
    panes=$(tmux list-panes -t "$w" -F '#{pane_dead} #{pane_pid}') ||
        die "cannot read the panes of $label; nothing changed"
    while IFS= read -r line; do
        n=$((n + 1))
        read -r dead pid <<<"$line"
        case $dead in
            1) ;;
            0) busy=$(pane_busy "$pid") ||
                   die "cannot tell whether $label still runs an agent (pane pid '$pid'); nothing changed"
               [ -z "$busy" ] ||
                   die "$label still runs '$busy'; read it, and stop that agent first if it is stuck" ;;
            *) die "unexpected pane state '$line' in $label; nothing changed" ;;
        esac
    done <<<"$panes"
    [ "$n" -gt 0 ] && [ -n "$panes" ] || die "no panes listed for $label; nothing changed"
}

READY='^[[:space:]]*(│[[:space:]]*)?(>|›|❯)([[:space:]]|$)'

cmd_respawn() {
    [ $# -ge 2 ] || usage
    local t eng=$2 force=0 open=1 newsess=0 odir="" over=0 ignore_wid=0
    t=$(team_dir "$1"); shift 2
    while [ $# -gt 0 ]; do
        case $1 in
            --force-key) force=1; shift ;;
            --no-open) open=0; shift ;;
            --new-session) newsess=1; shift ;;
            --ignore-recorded-window) ignore_wid=1; shift ;;
            --dir) [ $# -ge 2 ] || usage; odir=$2; shift 2 ;;
            --) shift; over=1; break ;;
            *) die "unknown option '$1' (put a replacement command after --)" ;;
        esac
    done
    check_name "$eng"
    [ -d "$t/$eng" ] || die "'$eng' is not an agent of $t"
    local log session="" wid="" dir="" cmd="" a
    local L_SESSION="" L_WINDOW="" L_DIR="" L_CMD=""
    log=$(private_log "$t")
    if [ -f "$log" ] && last_launch "$log" "$eng"; then
        session=$L_SESSION wid=$L_WINDOW dir=$L_DIR cmd=$L_CMD
    elif [ "$over" = 0 ] || [ -z "$odir" ]; then
        die "no controller launch record for $eng in $log (team.sh launch writes it; $t/launch.log is not trusted): give --dir <workdir> -- <agent command>"
    else
        local controller=${AKAO_CONTROLLER:-$(basename "$(dirname "$t")")} team
        team=$(basename "$t"); team=${team#[0-9][0-9][0-9]_}
        session="$controller-$team"
    fi
    if [ -n "$odir" ]; then
        [ -d "$odir" ] || die "no workdir $odir"
        dir=$(cd "$odir" && pwd)
    fi
    if [ "$over" = 1 ]; then
        [ $# -ge 1 ] || die "no agent command after --"
        cmd=""
        for a in "$@"; do
            if [ -n "${AMD_LLM_API_KEY:-}" ] && [[ $a == *"$AMD_LLM_API_KEY"* ]]; then
                die "the agent command contains the key's value; agents read it from the environment"
            fi
            cmd+="${cmd:+ }$(printf '%q' "$a")"
        done
    elif [ -n "${AMD_LLM_API_KEY:-}" ] && { [[ $cmd == *"$AMD_LLM_API_KEY"* ]] ||
            [[ $cmd == *"$(printf '%q' "$AMD_LLM_API_KEY")"* ]]; }; then
        die "the recorded command contains the key's value; relaunch with -- <agent command>"
    fi
    [ -d "$dir" ] || die "workdir $dir is gone"
    logs_writable "$t"
    check_key "$session" || [ "$force" = 1 ] || exit 1

    local full="$cmd; exec bash" target=""
    # The recorded window, even if renamed. Moved to another session, it may still hold the
    # agent: refuse unless it is idle. (Ids restart with the tmux server, so there it may also
    # be an unrelated window: --ignore-recorded-window.)
    local wsess=""
    [ -z "$wid" ] || wsess=$(tmux display-message -p -t "$wid" '#{session_name}' 2>/dev/null) || wsess=""
    if [ -n "$wsess" ] && [ "$wsess" != "$session" ] && [ "$ignore_wid" = 0 ]; then
        ( window_idle "$wid" "recorded window $wid, now in session $wsess" ) ||
            die "if that is not $eng's window (a tmux restart reuses ids), add --ignore-recorded-window"
    fi
    if [ -n "$wsess" ] && [ "$wsess" = "$session" ]; then
        target=$wid
    elif tmux has-session -t "=$session" 2>/dev/null &&
        tmux list-windows -t "=$session" -F '#{window_name}' | grep -qxF -- "$eng"; then
        target="=$session:=$eng"
    fi
    if [ -n "$target" ]; then
        window_idle "$target" "window $eng ($target)"
        tmux respawn-window -k -t "$target" -c "$dir" "$full"
        wid=$(tmux display-message -p -t "$target" '#{window_id}') || wid=""
    elif tmux has-session -t "=$session" 2>/dev/null; then
        wid=$(tmux new-window -d -P -F '#{window_id}' -t "=$session:" -n "$eng" -c "$dir" "$full")
    elif [ "$newsess" = 1 ]; then
        wid=$(tmux new-session -d -P -F '#{window_id}' -s "$session" -n "$eng" -c "$dir" "$full")
    else
        die "session $session is gone (retired?); nothing started. Use --new-session to recreate it"
    fi
    [[ $wid =~ ^@[0-9]+$ ]] || die "tmux gave no window id for $eng; look at session $session"
    target=$wid
    record "$t" "respawned" "$eng respawn session=$session window=$wid dirq=$(printf '%q' "$dir") cmd=$cmd"

    local msg="$t/brief/open_$eng.txt"
    if [ "$open" = 0 ]; then return 0; fi
    if [ ! -f "$msg" ]; then
        echo "no $msg: send the opening message yourself (tsend.sh '$target' -f <file>)"
        return 0
    fi
    local waited=0 limit=${RESPAWN_WAIT:-90}
    until tmux capture-pane -p -t "$target" 2>/dev/null | grep -Eq "$READY"; do
        [ "$waited" -lt "$limit" ] ||
            die "no input row in $eng after ${limit}s; read the pane, then: tsend.sh '$target' -f $msg"
        sleep 1; waited=$((waited + 1))
    done
    bash "$HERE/tsend.sh" "$target" -f "$msg" ||
        die "the opening message was not confirmed sent (tsend.sh exit $?); read the pane"
}

[ $# -ge 1 ] || usage
sub=$1; shift
case $sub in
    init) cmd_init "$@" ;;
    launch) cmd_launch "$@" ;;
    respawn) cmd_respawn "$@" ;;
    ping) cmd_ping "$@" ;;
    peer) cmd_peer "$@" ;;
    inbox) cmd_inbox "$@" ;;
    ack) cmd_ack "$@" ;;
    -h|--help|help) usage ;;
    *) die "unknown subcommand '$sub'" ;;
esac
