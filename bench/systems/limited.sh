#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# limited.sh MEMORY SECONDS -- COMMAND...: a command that cannot take more memory or time than that,
# whatever it starts. Every program under test runs under it: one that goes wrong can fill a
# machine's memory in seconds.
set -euo pipefail
memory=$1 seconds=$2
[ "$3" = "--" ] || { echo "limited.sh MEMORY SECONDS -- COMMAND..." >&2; exit 2; }
shift 3
exec systemd-run --user --scope --quiet --collect -p MemoryMax="$memory" -p MemorySwapMax=0 \
  -p RuntimeMaxSec="$seconds" -p TasksMax=512 -- "$@"
