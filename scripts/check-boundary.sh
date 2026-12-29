#!/usr/bin/env bash
# Only a commit whose trailer says `Role: human ...` may change the human parts:
# everything in human/.
# One exception: the agent that writes hidden tests adds them to human/acceptance/.
#
#   scripts/check-boundary.sh [base]     checks the commits since base (default: main)
set -euo pipefail
cd "$(dirname "$0")/.."
bad=0
since=${1:-main}
range=$since..HEAD
git rev-parse -q --verify "$since^{commit}" >/dev/null || { echo "can't read $since, so nobody knows which commits are new"; exit 1; }
# What a commit is compared with. For a merge it is the one that git makes by itself. So a merge that drops a change
# of the person counts, and so does a conflict in the human parts, whoever's side was taken. The person's side solves those.
before() {
  local parents; read -ra parents < <(git show -s --format=%P "$1")
  case ${#parents[@]} in
    0) git hash-object -t tree /dev/null ;;
    1) echo "${parents[0]}" ;;
    2) git merge-tree --write-tree "${parents[@]}" 2>/dev/null | head -1 ;;
  esac
}
# A change that is on main already was checked before.
for commit in $(git rev-list --no-merges "$range"; git rev-list --merges "$since..HEAD"); do
  role=$(git log -1 --format='%(trailers:key=Role,valueonly)' "$commit" | head -1)
  [[ $role == human || $role == "human ("* ]] && continue
  old=$(before "$commit" || true)
  if [[ -z $old ]]; then
    echo "$(git log -1 --format='%h %s' "$commit") joins more than two branches, or git can't repeat it. Merge them one after the other"
    bad=1; continue
  fi
  touched=$(git diff --no-renames --name-only -z "$old" "$commit" -- human | tr '\0' '\n')
  [[ $role == "hidden tester"* ]] && touched=$(grep -v '^human/acceptance/' <<<"$touched" || true)
  if [[ -n ${touched//$'\n'/} ]]; then
    echo "$(git log -1 --format='%h %s' "$commit") has the role '${role:-none}' but changes:"
    sed '/^$/d; s/^/    /' <<<"$touched"
    bad=1
  fi
done
[[ $bad == 0 ]] && echo "ok: only the human role changed the human parts"
exit $bad
