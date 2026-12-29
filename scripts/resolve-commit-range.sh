#!/usr/bin/env bash
# resolve-commit-range.sh
# Prints "FROM TO": the range of commits a commit-lint run has to check.
#
#   pull_request        base sha .. head sha
#   push                before .. after (for a new branch: where it leaves main)
#   workflow_dispatch   where HEAD leaves main .. HEAD
#
# Both endpoints are verified to exist in the repository; an endpoint that is
# unknown (a force push removed it, a fork pull request's base was not
# fetched) falls back to the merge base with the main branch, so the output
# is never an empty string and git never sees a bare "..".
set -euo pipefail

main_ref="${MAIN_REF:-origin/main}"

event_name="${GITHUB_EVENT_NAME:-}"
event_path="${GITHUB_EVENT_PATH:-}"

jq_or_empty() {
    if [[ -n "$event_path" && -f "$event_path" ]] && command -v jq >/dev/null 2>&1; then
        jq -r "$1" "$event_path" 2>/dev/null || true
    fi
}

is_null_sha() {
    [[ -z "$1" || "$1" =~ ^0+$ || "$1" == null ]]
}

has_commit() {
    git cat-file -e "$1^{commit}" 2>/dev/null
}

merge_base_with_main() {
    if ! git rev-parse --verify -q "$main_ref" >/dev/null; then
        git fetch --quiet origin main
    fi
    git merge-base "$main_ref" "${1:-HEAD}"
}

from=""
to=""

if [[ "$event_name" == pull_request ]]; then
    from="$(jq_or_empty .pull_request.base.sha)"
    to="$(jq_or_empty .pull_request.head.sha)"
elif [[ -n "$event_name" ]]; then
    # push: the event payload is authoritative; the GITHUB_EVENT_BEFORE/AFTER
    # variables have been observed to be empty on some push runs.
    from="$(jq_or_empty .before)"
    to="$(jq_or_empty .after)"
    is_null_sha "$from" && from="${GITHUB_EVENT_BEFORE:-}"
    is_null_sha "$to" && to="${GITHUB_EVENT_AFTER:-}"
fi

# Anything unresolved (workflow_dispatch, a payload without the fields) ends
# at the checked-out commit and starts where it leaves main.
is_null_sha "$to" && to="$(git rev-parse HEAD)"
is_null_sha "$from" && from="$(merge_base_with_main "$to")"

if ! has_commit "$to"; then
    echo "::error title=Cannot resolve the commits to check::Commit $to is not in the repository."
    exit 1
fi

if ! has_commit "$from"; then
    echo "::notice title=Commit range fallback::$from is not in the repository (force push or not fetched); starting at the merge base with $main_ref instead."
    from="$(merge_base_with_main "$to")"
fi

echo "$from $to"
