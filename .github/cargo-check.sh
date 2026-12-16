#!/usr/bin/env bash
# Keep the compiler diagnostic visible on the check even when zipped logs expire.
set -euo pipefail
log=$(mktemp)
cargo +stable "$@" 2>&1 | tee "$log" || {
    summary=$({ grep -i -m 5 -A 6 -E '(^error|fatal error|error [CL][0-9]+|error LNK)' "$log" || tail -25 "$log"; } | tr -d '\r' | tr '\n' ' ')
    echo "::error::${summary:0:3500}"
    exit 1
}
