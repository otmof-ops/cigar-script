#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# run-and-render.sh NAME RUN-FOLDER CIG-BIN ZIG RUSTC [run.py options...]
#
# The whole set in one command: every part of run.py into RUN-FOLDER (a folder outside the home, so no row
# carries a home path), the rows kept as bench/systems/results/NAME/rows.jsonl, every number computed
# (numbers.json), docs/systems-speed.md rendered from the template, and all of it computed again by check.py.
# It ends 0 only when check.py finds no difference.
#
#   NAME        what the run is called under results/ (first, 2027-01-quiet, ...)
#   RUN-FOLDER  where the builds, inputs and rows go while it runs; RUN-FOLDER/work is removed at the end
#   CIG-BIN     the folder with cig, cigar and cigcompile
#   ZIG         the zig to use
#   RUSTC       the real rustc (not rustup's proxy)
#
# An earlier run is set beside this one when results/before/numbers.json exists: the template may then
# quote it as {{earlier:before:KEY}}.
# The issues' numbers come from bench/systems/issues.json when it exists ({"NAME": "otmof-ops/...#N", ...}):
# the template's {{issue:NAME}} places are filled from it, and stay as they are written without it.
#
# RENDER_ONLY=1 skips run.py and renders and checks the rows already in results/NAME.
# KEEP_WORK=1 leaves RUN-FOLDER/work (the builds, inputs and expected outputs) in place, so that one part can be
# run again by hand (`run.py --out RUN-FOLDER ... PART`) without building everything again.
here=$(cd "$(dirname "$0")" && pwd) || exit 2
root=$(cd "$here/../.." && pwd) || exit 2
if [ "$#" -lt 5 ]; then
  sed -n '5,25p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
fi
name=$1; run=$2; bin=$3; zig=$4; rustc=$5; shift 5
results=$here/results/$name
mkdir -p "$results" || exit 2
if [ -z "${RENDER_ONLY:-}" ]; then
  python3 "$here/run.py" --out "$run" --cig-bin "$bin" --zig "$zig" --rustc "$rustc" "$@" all || exit 1
  cp "$run/rows.jsonl" "$results/rows.jsonl" || exit 1
  [ -n "${KEEP_WORK:-}" ] || rm -rf "$run/work"
fi
earlier=()
if [ "$name" != before ] && [ -f "$here/results/before/numbers.json" ]; then
  earlier=(--earlier before "$here/results/before/numbers.json")
fi
issues=()
if [ -f "$here/issues.json" ]; then
  issues=(--issues "$here/issues.json")
fi
python3 "$here/report.py" --rows "$results/rows.jsonl" --numbers "$results/numbers.json" \
    --render "$here/systems-speed.template.md" "$root/docs/systems-speed.md" "${earlier[@]}" "${issues[@]}" || exit 1
python3 "$here/check.py" --rows "$results/rows.jsonl" --numbers "$results/numbers.json" \
    --render "$here/systems-speed.template.md" "$root/docs/systems-speed.md" "${earlier[@]}" "${issues[@]}"
