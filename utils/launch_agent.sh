#!/bin/bash
# launch_agent.sh: start a console agent (by default a controller) with this repo's settings.
#
#   launch_agent.sh [options] <claude|codex|grok|gemini-neon> [<controller name>] [-- <harness args>...]
#
#   launch_agent.sh codex rocm_updater        a named controller on Codex
#   launch_agent.sh claude rocm_updater       the same on Claude Code
#   launch_agent.sh --dry-run codex x         print the environment and command, start nothing
#
# Options:
#   --model <m>     codex: a profile (gpt61sol, gpt62sol, ...), which skips the probe;
#                   others: the harness's model name
#   --resume <id>   resume that exact conversation; no opening message is sent. Codex keeps the
#                   provider the conversation started on, since another deployment cannot
#                   decrypt it, and refuses a --model on a different one
#   --cwd <dir>     working directory (default: this repo)
#   --network       codex: let sandboxed commands use the network without review. Off by
#                   default: GH_TOKEN is in the environment, so a `git push` would run unchecked
#   --no-role       a plain agent: no controller name, record root or opening message
#   --dry-run       print, start nothing (codex still probes the gateway)
#
# What it sets, and why:
#   all      ~/.local/bin first on PATH (akao's ssh wrapper), AKAO_REPO_ROOT, AKAO_CONTROLLER;
#            the opening message that assigns the role; persistent memory off (user rule);
#            the record root as a writable directory
#   codex    --profile, so model and provider URL match: gpt62sol only while 12 probes name one
#            deployment, otherwise gpt61sol (controller skill, "Engineers"); no login shells;
#            automatic approval review; no shared daemon, whose config can be stale; the ledger
#            clone writable too (Claude Code would ask to trust it at every start)
#   claude   auto permission mode; the model saved by /model, which the ~/.local/bin/claude
#            launcher's ANTHROPIC_MODEL default would otherwise hide
# Extra arguments after -- go to the harness last.
set -euo pipefail

SELF=$(readlink -f "${BASH_SOURCE[0]}")
REPO=$(cd "$(dirname "$SELF")/.." && pwd)
LEDGER=${AKAO_LEDGER_CLONE:-/root/script-journal}
# The controller skill's rule says 4. On 12-30, with the URL split 24:16 between two deployments,
# 4 of 37 runs of 4 consecutive probes named only one; no run of 8 did. Alternation ends it early.
PROBES=12

die() { echo "launch_agent.sh: $*" >&2; exit 1; }
note() { echo "launch_agent.sh: $*" >&2; }
usage() { sed -n '2,/^set -euo/p' "$SELF" | sed '$d; s/^# \{0,1\}//'; }

harness="" name="" model="" resume="" cwd="" network=0 role=1 dry=0 extra=()
while [ $# -gt 0 ]; do
    case $1 in
        --model|--resume|--cwd)
            [ $# -ge 2 ] && [ -n "$2" ] && [[ $2 != -* ]] || die "$1 needs a value"
            case $1 in --model) model=$2 ;; --resume) resume=$2 ;; --cwd) cwd=$2 ;; esac
            shift ;;
        --network) network=1 ;;
        --no-role) role=0 ;;
        --dry-run) dry=1 ;;
        -h|--help) usage; exit 0 ;;
        --) shift; extra=("$@"); break ;;
        -*) die "unknown option '$1' (harness arguments go after --; see --help)" ;;
        *)  if [ -z "$harness" ]; then harness=$1
            elif [ -z "$name" ]; then name=$1
            else die "unexpected argument '$1' (harness arguments go after --)"; fi ;;
    esac
    shift
done
case $harness in
    claude|codex|grok|gemini-neon) ;;
    "") usage >&2; exit 2 ;;
    *) die "unknown harness '$harness' (claude, codex, grok or gemini-neon)" ;;
esac
[ "$network" = 0 ] || [ "$harness" = codex ] || die "--network applies to codex only"
[ "$role" = 1 ] || [ -z "$name" ] || die "--no-role takes no controller name"

launcher="$HOME/.local/bin/$harness"
[ -x "$launcher" ] || die "no $launcher; run $REPO/utils/agent.sh first"
[ -n "${AMD_LLM_API_KEY:-}" ] || die "AMD_LLM_API_KEY is not set in this shell"
[ "$AMD_LLM_API_KEY" != your-api-key-here ] || die "AMD_LLM_API_KEY is agent.sh's placeholder, not a key"

# Started from inside another Claude Code session, drop that session's identity and model.
dropped=()
drop() { unset "$1"; dropped+=("$1"); }
if [ -n "${CLAUDECODE:-}" ]; then
    for v in $(compgen -e); do
        case $v in CLAUDECODE|CLAUDE_CODE_*|CLAUDE_PID|CLAUDE_EFFORT|ANTHROPIC_*) drop "$v" ;; esac
    done
fi

export PATH="$HOME/.local/bin:$PATH"
export AKAO_REPO_ROOT="${AKAO_REPO_ROOT:-$REPO}"
cwd=${cwd:-$AKAO_REPO_ROOT}
cd "$cwd" || die "cannot enter $cwd"

# --- role: the name, the record root akao derives from it, and the first message ---
dirs=() message=""
if [ "$role" = 1 ]; then
    name=${name:-${AKAO_CONTROLLER:-}}
    if [ -n "$name" ]; then
        export AKAO_CONTROLLER=$name
    else
        note "no controller name: records go to the week's shared controller/"
    fi
    cfg=$(akao config ls 2>&1) || die "akao config ls failed: $cfg"
    root=$(sed -n 's/^# artifact root \(.*\) ([^()]*)$/\1/p' <<<"$cfg")
    [[ $root == /* ]] || die "akao names no artifact root for controller '$name': $cfg"
    dirs+=("$root")
    [ "$harness" != codex ] || [ ! -d "$LEDGER" ] || dirs+=("$LEDGER")
    if [ -n "$name" ]; then message="You are controller $name."; else message="You are the controller."; fi
    message+=" Read $AKAO_REPO_ROOT/CLAUDE.md, then read and follow the controller"
    message+=" skill in the file $AKAO_REPO_ROOT/skills/controller/SKILL.md. Your record root is $root."
    message+=" Confirm your role and root in a line or two, then wait for my request."
elif [ -n "${AKAO_CONTROLLER+x}" ]; then
    drop AKAO_CONTROLLER
fi
[ -z "$resume" ] || message=""

# --- codex: which profile ---
# gpt62sol only while every probe is served by one deployment: a conversation's encrypted
# reasoning cannot move between deployments (accident_story.md, "Codex 6.2 sessions died").
probe_62() {
    local i code served first=""
    for ((i = 1; i <= PROBES; i++)); do
        read -r _ code served < <(timeout 30 bash "$REPO/skills/bring-codex-back/scripts/probe_gateway.sh" \
            gpt-6.2-sol 2>/dev/null) || { note "gpt-6.2-sol: probe $i gave no answer"; return 1; }
        [ "$code" = 200 ] || { note "gpt-6.2-sol: probe $i returned $code"; return 1; }
        # Without a model in the answer the helper prints a message or JSON instead: accept only
        # a deployment's form, [<backend>-]gpt-6.2-sol[-<date>].
        [[ $served =~ ^([A-Za-z0-9._-]+-)?gpt-6\.2-sol(-[0-9-]+)?$ ]] ||
            { note "gpt-6.2-sol: probe $i named no deployment"; return 1; }
        first=${first:-$served}
        [ "$served" = "$first" ] || { note "gpt-6.2-sol alternates: $first, $served"; return 1; }
    done
    note "gpt-6.2-sol: $PROBES probes, one deployment ($first)"
}

# The profile (or $2, if given and right) whose provider the saved conversation $1 used.
resumed_profile() {
    local f
    f=$(find "${CODEX_HOME:-$HOME/.codex}/sessions" -name "rollout-*-$1.jsonl" -print -quit 2>/dev/null)
    [ -n "$f" ] || die "no Codex conversation $1; give its exact id"
    python3 -I - "$f" "${CODEX_HOME:-$HOME/.codex}" "${2:-}" <<'PY' || die "cannot choose a profile for $1"
import json, pathlib, sys, tomllib
rollout, home, asked = sys.argv[1:]
with open(rollout) as f:
    used = json.loads(f.readline())["payload"].get("model_provider")
if not used:
    sys.exit("the conversation records no provider")
suffix = ".config.toml"
match = []
for p in [pathlib.Path(home, asked + suffix)] if asked else sorted(pathlib.Path(home).glob("*" + suffix)):
    try:
        provider = tomllib.loads(p.read_text()).get("model_provider")
    except (OSError, ValueError) as e:
        print(f"launch_agent.sh: cannot read {p}: {e}", file=sys.stderr)
        continue
    if provider == used:
        match.append(p.name[:-len(suffix)])
if asked and not match:
    sys.exit(f"the conversation used {used}, not the provider of profile {asked}")
if len(match) != 1:
    sys.exit(f"the conversation used {used}; name its profile with --model (profiles: {match})")
print(match[0])
PY
}

# --- the command ---
args=()
if [ "$harness" = codex ]; then
    if [ -n "$resume" ]; then profile=$(resumed_profile "$resume" "$model")
    elif [ -n "$model" ]; then profile=$model
    elif probe_62; then profile=gpt62sol
    else profile=gpt61sol; fi
    [ -f "${CODEX_HOME:-$HOME/.codex}/$profile.config.toml" ] ||
        die "no Codex profile '$profile' in ${CODEX_HOME:-$HOME/.codex}"
    note "codex profile: $profile"
    [ -z "$resume" ] || args+=(resume)
    args+=(--profile "$profile" -c allow_login_shell=false --disable memories --no-daemon --approve-for-me)
    # Always stated: a value saved in ~/.codex would otherwise decide.
    if [ "$network" = 1 ]; then args+=(-c sandbox_workspace_write.network_access=true)
    else args+=(-c sandbox_workspace_write.network_access=false); fi
    # Not --add-dir: `codex resume --help` lists it, but 0.179.0 exits with "Cannot confirm --add-dir
    # in the current workspace before resuming", and a resumed conversation forgets its directories.
    if [ ${#dirs[@]} -gt 0 ]; then
        roots=$(python3 -I -c 'import json, sys; print(json.dumps(sys.argv[1:]))' "${dirs[@]}")
        args+=(-c "sandbox_workspace_write.writable_roots=$roots")
    fi
    [ -z "$resume" ] || args+=("$resume")
else
    export CLAUDE_CODE_DISABLE_AUTO_MEMORY=1
    for d in "${dirs[@]}"; do args+=(--add-dir "$d"); done
    # A single-value option follows --add-dir, which would otherwise take the message as a directory.
    args+=(--permission-mode auto)
    case $harness in
        grok) [ -z "$model" ] || export GROK_MODEL=$model ;;
        gemini-neon) [ -z "$model" ] || export GEMINI_NEON_MODEL=$model ;;
        claude)
            if [ -z "$model" ] && [ -z "${ANTHROPIC_MODEL:-}" ] && [ -f "$HOME/.claude/settings.json" ]; then
                model=$(python3 -I -c 'import json, sys
print(json.load(open(sys.argv[1])).get("model") or "")' "$HOME/.claude/settings.json") ||
                    die "cannot read $HOME/.claude/settings.json"
            fi
            [ -z "$model" ] || args+=(--model "$model") ;;
    esac
    [ -z "${AKAO_CONTROLLER:-}" ] || [ "$role" = 0 ] || args+=(--name "$AKAO_CONTROLLER")
    [ -z "$resume" ] || args+=(--resume "$resume")
fi
[ -z "$message" ] || args+=("$message")
args+=("${extra[@]}")

if [ "$dry" = 1 ]; then
    echo "cd $(printf '%q' "$PWD")"
    [ ${#dropped[@]} -eq 0 ] || echo "unset ${dropped[*]}"
    printf 'export PATH=%q:"$PATH"\n' "$HOME/.local/bin"
    for v in AKAO_REPO_ROOT AKAO_CONTROLLER CLAUDE_CODE_DISABLE_AUTO_MEMORY GROK_MODEL GEMINI_NEON_MODEL; do
        [ -z "${!v:-}" ] || printf 'export %s=%q\n' "$v" "${!v}"
    done
    printf '%q' "$launcher"; printf ' %q' "${args[@]}"; echo
    exit 0
fi
[ "$role" = 0 ] || mkdir -p "$root"
exec "$launcher" "${args[@]}"
