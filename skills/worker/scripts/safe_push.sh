#!/bin/bash
# Push a user-requested fork/PR branch from the worker; GH_TOKEN stays in its environment.
# WT=<repo> BRANCH=<branch> FORK=<owner/repo> MODE=new|amend [LEASE=<sha>] bash safe_push.sh
# gh's Git credential helper authenticates a token-free remote. All output is masked here.
# new requires an absent remote branch; amend pins force-with-lease to the supplied SHA.
set -euo pipefail
: "${GH_TOKEN:?GH_TOKEN must be set in the worker environment}"
command -v python3 >/dev/null
exec > >(python3 -u -c 'import os,sys
key=os.environ["GH_TOKEN"]
for line in sys.stdin:
    sys.stdout.write(line.replace(key, "<masked>")); sys.stdout.flush()') 2>&1

WT=${WT:?set WT to the repo path}
BRANCH=${BRANCH:?set BRANCH}
FORK=${FORK:?set FORK as owner/repo}
MODE=${MODE:?set MODE=new or MODE=amend}
REMOTE=${REMOTE:-akao-push-$$}
case $MODE in new|amend) ;; *) echo "invalid MODE: use new or amend" >&2; exit 2 ;; esac
[[ $FORK =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || { echo "invalid FORK" >&2; exit 2; }
if [ "$MODE" = amend ]; then : "${LEASE:?MODE=amend needs LEASE}"; fi
cd "$WT"
git check-ref-format --branch "$BRANCH" >/dev/null
[ "$BRANCH" != main ] || { echo "use the worker's fast-forward main workflow" >&2; exit 2; }
COMMON_DIR=$(cd "$(git rev-parse --git-common-dir)" && pwd)
created=0
finish() {
    local rc=$?
    trap - EXIT
    if [ "$created" = 1 ]; then
        git remote remove "$REMOTE" || { [ "$rc" != 0 ] || rc=1; }
    fi
    if grep -qE 'ghp_|github_pat_|gho_|https?://[^/[:space:]]+@github\.com' "$COMMON_DIR/config"; then
        echo "credential marker remains in shared Git config" >&2
        [ "$rc" != 0 ] || rc=1
    fi
    exit "$rc"
}
trap finish EXIT
if git remote get-url "$REMOTE" >/dev/null 2>&1; then
    echo "remote $REMOTE already exists; choose another REMOTE" >&2; exit 2
fi
LOCAL_SHA=$(git rev-parse "$BRANCH")
if [ -n "${EXPECT_LOCAL:-}" ] && [ "$LOCAL_SHA" != "$EXPECT_LOCAL" ]; then
    echo "local branch is not EXPECT_LOCAL; refusing" >&2; exit 2
fi
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "tracked modifications; refusing" >&2; exit 2; }
git show -s --format='commit: %H%nsubject: %s%nauthor: %an <%ae>%ncommitter: %cn <%ce>' "$BRANCH"
gh auth setup-git
git remote add "$REMOTE" "https://github.com/${FORK}.git"
created=1
git fetch -q "$REMOTE" "+refs/heads/*:refs/remotes/$REMOTE/*"
revs=$(git rev-list "$BRANCH" --topo-order --reverse --not --remotes="$REMOTE")
first=${revs%%$'\n'*}
if [ -n "$first" ] && ! git rev-parse "$first^" >/dev/null 2>&1; then
    echo "hook range starts at a root commit; refusing" >&2; exit 5
fi
REMOTE_NOW=$(git ls-remote "$REMOTE" "refs/heads/$BRANCH" | cut -f1)
if [ "$MODE" = new ]; then
    [ -z "$REMOTE_NOW" ] || { echo "branch already exists remotely; refusing" >&2; exit 3; }
    # An empty lease atomically guards creation if another publisher races this check.
    git push --force-with-lease="refs/heads/$BRANCH:" "$REMOTE" "$BRANCH:$BRANCH"
else
    [ -n "$REMOTE_NOW" ] && [ "$REMOTE_NOW" = "$LEASE" ] || { echo "remote branch moved or disappeared; refusing" >&2; exit 3; }
    git push --force-with-lease="refs/heads/$BRANCH:$LEASE" "$REMOTE" "$BRANCH:$BRANCH"
fi
PUSHED=$(git ls-remote "$REMOTE" "refs/heads/$BRANCH" | cut -f1)
[ "$PUSHED" = "$LOCAL_SHA" ] || { echo "remote SHA mismatch" >&2; exit 4; }
printf 'push confirmed: %s %s\n' "$BRANCH" "$LOCAL_SHA"
