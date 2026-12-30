#!/bin/bash
# Probe Responses API deployments available to this AMD LLM Gateway key.
# Usage: probe_gateway.sh [deployment ...]   (default: a list of likely names)
#        probe_gateway.sh --stable <deployment>
# Send a 16-token "Say OK" request to each; print HTTP status and served model or error.
# --stable: succeed only if STABLE_PROBES (12) answers in a row name one backend. A URL that
# alternates between backends kills Codex conversations (accident_story.md, "Codex 6.2 sessions
# died"). Four probes are too few: on 12-30, at a 24:16 split, 4 of 37 runs of 4 looked stable.
# The key is read from the environment, never printed.
set -u
: "${AMD_LLM_API_KEY:?AMD_LLM_API_KEY is not set}"
BASE=${GATEWAY_BASE:-https://llm-api.amd.com/openai}
VER=${GATEWAY_API_VERSION:-2025-04-01-preview}
stable=""
if [ "${1:-}" = --stable ]; then
  [ $# -eq 2 ] && [ -n "$2" ] || { echo "usage: probe_gateway.sh --stable <deployment>" >&2; exit 2; }
  stable=$2; shift 2
fi
[ -n "$stable" ] || [ $# -gt 0 ] || set -- gpt-6.1-sol gpt-6-sol gpt-6-luna gpt-6-astra gpt-5.6-sol gpt-5.5 \
  gpt-5.2-codex gpt-5.1-codex gpt-5-codex gpt-5 o3
out=$(mktemp); trap 'rm -f "$out"' EXIT
ask() {  # ask <deployment> <timeout>: the body goes to $out, the HTTP status to stdout
  : >"$out"
  curl -sS -m "$2" -o "$out" -w '%{http_code}' -X POST "$BASE/$1/responses?api-version=$VER" \
    -H "Ocp-Apim-Subscription-Key: $AMD_LLM_API_KEY" -H 'Content-Type: application/json' \
    -d '{"input":"Say OK","max_output_tokens":16}'
}
if [ -n "$stable" ]; then
  first="" n=${STABLE_PROBES:-12}
  for ((i = 1; i <= n; i++)); do
    code=$(ask "$stable" 30)
    [ "$code" = 200 ] || { echo "$stable: not usable: probe $i returned $code"; exit 1; }
    # Only the answer's own model field counts, not a message that mentions one.
    served=$(python3 -I -c 'import json,sys
m = json.load(open(sys.argv[1])).get("model")
print(m if isinstance(m, str) else "")' "$out" 2>/dev/null)
    [[ $served == *"$stable"* ]] || { echo "$stable: not usable: probe $i named no such model"; exit 1; }
    first=${first:-$served}
    [ "$served" = "$first" ] || { echo "$stable: alternates: $first, $served (probe $i)"; exit 1; }
  done
  [ -n "$first" ] || { echo "$stable: no probes made"; exit 1; }
  echo "$stable: stable: $n probes, one backend ($first)"
  exit 0
fi
for d in "$@"; do
  code=$(ask "$d" 60)
  info=$(python3 -I -c 'import json,sys
try:
    d = json.load(open(sys.argv[1])); print(d.get("model") or d.get("message") or json.dumps(d)[:160])
except Exception:
    print(open(sys.argv[1]).read()[:160].replace("\n", " "))' "$out")
  printf '%-16s %s  %s\n' "$d" "$code" "$info"
done
# 200: usable. 400 "not found": absent. 426: retiring; the message gives the date.
