#!/bin/bash
# Collect workers' task-local english.md logs for the controller's English lessons.
#
#   bash collect_english.sh [week ...]     # e.g. ww40  ww41   (omit = every ww*/)
#   (LOCAL_2026 overrides the root, default /<ISO year>)
#
# Workers append `Original / Better / Why` entries for genuinely awkward prompts
# ($AKAO_REPO_ROOT/skills/worker/SKILL.md). Print each file newest first, with its path
# and modification date, then total files and approximate entries. The controller
# groups recurring issues and selects lessons; this script only collects evidence.
# See $AKAO_REPO_ROOT/skills/controller/SKILL.md, "Teach the user English".
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
LOCAL_2026="${LOCAL_2026:-/$(date +%G)}"
cd "$LOCAL_2026"

# Scan the supplied weeks, or the entire root when no arguments are given.
if [ "$#" -gt 0 ]; then ROOTS=("$@"); else ROOTS=(.); fi

# Sort by epoch; retain the readable date and path. Skip nocopy and artifact-root
# repos/, bin/, misc/ directories (CLAUDE.md, "Where you are").
mapfile -t ROWS < <(
  for r in "${ROOTS[@]}"; do
    find "$r" -type d \( -name nocopy -o -name repos -o -name bin -o -name misc \) -prune \
      -o -type f -name english.md -printf '%T@\t%TY-%Tm-%Td\t%p\n' 2>/dev/null
  done | sort -rn | cut -f2-
)

if [ "${#ROWS[@]}" -eq 0 ]; then
  echo "no english.md found under: ${ROOTS[*]}"
  exit 0
fi

entries=0
for row in "${ROWS[@]}"; do
  d="${row%%$'\t'*}"; f="${row#*$'\t'}"
  echo "=========================================="
  echo "FILE: $f   ($d)"
  echo "=========================================="
  cat "$f"; echo
  n=$(grep -ciE 'original:' "$f" || true)
  entries=$((entries + n))
done

echo "------------------------------------------"
echo "collected ${#ROWS[@]} english.md file(s), ~${entries} entries, from: ${ROOTS[*]}"
