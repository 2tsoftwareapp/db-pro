#!/usr/bin/env bash
# Check the blobs that would enter Git in the next commit.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
limit=1000000

git diff --cached --no-renames --name-only --diff-filter=ACMT -z -- docs/ |
    (
        failed=0
        while IFS= read -r -d '' path; do
            size=$(git cat-file -s ":$path")
            if ((size > limit)); then
                printf 'Oversized staged docs file: %q (%s bytes, limit %s)\n' "$path" "$size" "$limit" >&2
                failed=1
            fi
        done
        if ((failed)); then
            printf 'See docs/ARTIFACT_POLICY.md for evidence storage options.\n' >&2
        fi
        exit "$failed"
    )
