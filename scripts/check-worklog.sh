#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

lines=$(wc -l < WORKLOG.md)
bytes=$(wc -c < WORKLOG.md)

if [ "$lines" -gt 60 ] || [ "$bytes" -gt 5000 ]; then
    echo "WORKLOG.md: ${lines} 行 ${bytes} バイト (上限は 60 行、5000 バイト)" >&2
    exit 1
fi
