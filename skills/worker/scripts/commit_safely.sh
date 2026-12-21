#!/bin/bash
# Check a branch's changed files with pre-commit; amend HEAD with hook rewrites.
#
#   WT=<repo> [MAIN=origin/main] bash commit_safely.sh
#
# isort, ruff --fix, ruff-format and trailing-whitespace can rewrite files before
# returning nonzero. A valid pass exits 0 and changes nothing. Try up to four passes;
# exhaustion fails; success requires an exit-0 pass that changes nothing.
# SGLang runs the same hooks on PRs.
#
# Install commit and pre-push hooks. Scope checks with --files to this branch's
# changes versus MAIN; --all-files would reformat unrelated code.
#
# Fold rewrites into HEAD with `git commit --amend --no-edit`, preserving message
# and author instead of adding a separate lint-fix commit.
#
# Python-only files trigger Python hooks here. A new branch's pre-push commit
# range can also include others' .rs files and trigger clippy/rustfmt. Install Rust
# before pushing a new branch, even for Python-only work.
# See $AKAO_REPO_ROOT/skills/worker/SKILL.md.
set -eu
WT="${WT:?set WT to the repo path}"
MAIN="${MAIN:-origin/main}"
cd "$WT"

# Reject unset or root/localdomain email identity. Fresh container homes otherwise
# risk root-authored commits on the fork and PR.
EMAIL="$(git config user.email || true)"
if [ -z "$EMAIL" ] || printf '%s' "$EMAIL" | grep -qiE '^root@|localdomain'; then
  echo "!! git identity is unset or root ($EMAIL). Set it before committing:"
  echo "     git config --global user.name  'Alan Kao'"
  echo "     git config --global user.email 'akao@amd.com'"
  echo "   (already committed as root? fix with: git commit --amend --reset-author --no-edit)"
  exit 2
fi
echo "identity: $(git config user.name) <$EMAIL>"

echo "=== pre-commit available? ==="
python -m pip install -q pre-commit 2>&1 | tail -2 || true
pre-commit --version

echo
echo "=== install both hooks ==="
pre-commit install
pre-commit install --hook-type pre-push
ls -l .git/hooks/pre-commit .git/hooks/pre-push 2>/dev/null | sed 's/^/  /' || true

FILES=$(git diff --name-only "$MAIN" HEAD)
if [ -z "$FILES" ]; then echo "no files differ from $MAIN -- nothing to check"; exit 0; fi
echo
echo "=== scope: files this branch changes vs $MAIN ==="
echo "$FILES" | sed 's/^/  /'

PASSED=0
for attempt in 1 2 3 4; do
  echo
  echo "=== pre-commit pass $attempt ==="
  set +e
  pre-commit run --files $FILES
  RC=$?
  set -e
  DIRTY=$(git status --porcelain -- $FILES)
  echo "  exit=$RC  worktree-modified-by-this-pass=$([ -n "$DIRTY" ] && echo yes || echo no)"
  if [ -n "$DIRTY" ]; then
    echo "  a hook rewrote the file; folding into the commit and re-running"
    git diff -- $FILES | sed 's/^/    /'
    git add $FILES
    git commit -q --amend --no-edit
    echo "  amended -> $(git rev-parse --short HEAD)"
    continue
  fi
  if [ $RC -eq 0 ]; then
    echo "  PASS: exit 0 and nothing changed. Verdict reached on pass $attempt."
    PASSED=1
    break
  fi
  echo "  !! exit $RC with no file change -- a real lint failure, not a rewrite."
  exit 4
done

if [ "$PASSED" -ne 1 ]; then
  echo "  !! four passes ended without a clean pass -- NOT a successful check."
  exit 4
fi

echo
echo "=== final state ==="
echo "  commit  = $(git rev-parse HEAD)"
git log -1 --format='  author  = %an <%ae>%n  subject = %s'
echo "  clean?  = $(git status --porcelain | grep -v '^??' | wc -l) tracked modifications"
