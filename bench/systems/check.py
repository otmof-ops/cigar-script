#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
# SPDX-License-Identifier: FSL-1.1-ALv2
"""check.py: compute every number of a systems-set run again, and hold the paper to them.

    check.py --rows rows.jsonl --numbers numbers.json [--render TEMPLATE OUT ...] [--earlier NAME NUMBERS.json ...]
             [--issues FILE]

Written to SPEC.md part B, apart from report.py: no code is shared. It prints every difference it finds
and exits 1 when there is one.
"""
import json
import math
import re
import statistics as st
import sys

SET = ("nbody spectral-norm fannkuch-redux mandelbrot binary-trees fasta k-nucleotide reverse-complement "
       "pidigits regex-redux json hashmap sort ray-tracer").split()
SIXTEEN = SET + ["hello", "tail"]
SYS = ["c", "cpp", "rust", "zig"]
NAT = [s + "-native" for s in SYS]
CG = ["cigar", "cig-untyped"]
NAMES = dict(zip(SYS + CG + NAT + ["zig-safe"],
                 ["C", "C++", "Rust", "Zig", "CigarScript", "CigarScript, types off", "C native", "C++ native",
                  "Rust native", "Zig native", "Zig safe"]))
EN = "\u2013"
DIV = "\u00f7"


def three_steps(v):
    return "%.2f" % v if v < 10 else "%.1f" % v if v < 100 else "%.0f" % v


def nearest_rank(values, q):
    ordered = sorted(values)
    return ordered[max(1, math.ceil(q * len(ordered))) - 1]


def compute(rows):
    """SPEC B4: every key, as {key: (text, value)}."""
    k = {}
    last, many = {}, {}
    conditions = None
    for r in rows:
        part = r.get("part")
        if part == "conditions":
            conditions = r
        elif part == "build":
            last["build", r["program"], r["side"], r["kind"]] = r
        elif part == "check":
            last["check", r["program"], r["side"], r["size"]] = r
        elif part == "tail":
            last["tail", r["side"]] = r
        elif part == "simd":
            last["simd", r["program"], r["side"]] = r
        elif part == "costs":
            last["costs", r["program"], r["side"], r.get("budget")] = r
        elif part == "phases":
            last["phases", r["side"], r.get("n")] = r
        elif part == "calls":
            last["calls", r["side"]] = r
        elif part == "held":
            last["held", r["side"]] = r
        elif part in ("time", "count"):
            many.setdefault((part, r["program"], r["side"], r["size"]), []).append(r)
        elif part == "startup":
            many.setdefault(("startup", r["side"]), []).append(r)
        elif part in ("floor", "floor-count"):
            many.setdefault((part,), []).append(r)
    sizes = (conditions or {}).get("sizes") or {}

    def one_size(program):
        s = sizes.get(program) or {}
        return s.get("small") == s.get("full")

    floor_rows = many.get(("floor-count",), [])
    floor_instructions = min((r["instructions"] for r in floor_rows if r.get("instructions")), default=0)
    floor_cycles = min((r["cycles"] for r in floor_rows if r.get("cycles")), default=0)

    # per valid triple
    for key, samples in many.items():
        if key[0] != "time":
            continue
        p, s, z = key[1:]
        verdict = last.get(("check", p, s, z))
        if verdict is None or verdict["status"] != "ok" or any(r["status"] != "ok" for r in samples):
            continue
        tag = ".".join((p, s, z))
        wall = [r["wall_ns"] / 1e6 for r in samples]
        k["wall." + tag] = ("%.1f" % st.median(wall), st.median(wall))
        for name, q in (("wall-p10.", 0.10), ("wall-p90.", 0.90)):
            k[name + tag] = ("%.1f" % nearest_rank(wall, q), nearest_rank(wall, q))
        cpu = st.median([(r["user_us"] + r["sys_us"]) / 1e3 for r in samples])
        k["cpu." + tag] = ("%.1f" % cpu, cpu)
        peak = st.median([r["peak_kb"] for r in samples])
        k["peak." + tag] = ("%.1f" % (peak * 1024 / 1e6), peak)
        k["rounds." + tag] = (str(len(samples)), len(samples))
        good = [r for r in many.get(("count", p, s, z), []) if r["status"] == "ok"]
        if good:
            for name, member, floor in (("instructions.", "instructions", floor_instructions),
                                        ("cycles.", "cycles", floor_cycles)):
                millions = (min(r[member] for r in good) - floor) / 1e6
                k[name + tag] = (three_steps(millions), millions)

    # ratios and their means
    wanted = [(a, b, "small") for a in CG for b in SYS] + [("cigar", "cig-untyped", "small")]
    wanted += [(b, "c", "full") for b in SYS[1:]] + [(n, n[: -len("-native")], "full") for n in NAT]
    for a, b, z in wanted:
        for kind in ("wall", "instructions"):
            found = []
            for p in SET:
                at = "small" if z == "full" and one_size(p) else z
                top, bottom = k.get("%s.%s.%s.%s" % (kind, p, a, at)), k.get("%s.%s.%s.%s" % (kind, p, b, at))
                if top is None or bottom is None:
                    continue
                ratio = top[1] / bottom[1]
                k["ratio.%s.%s.%s.%s.%s" % (kind, p, a, b, z)] = (three_steps(ratio), ratio)
                found.append(ratio)
            if found:
                mean = math.exp(math.fsum(math.log(r) for r in found) / len(found))
                k["geomean.%s.%s.%s.%s" % (kind, a, b, z)] = (three_steps(mean), mean)
                k["n.%s.%s.%s.%s" % (kind, a, b, z)] = (str(len(found)), len(found))

    # start-up and the floor
    for key, samples in many.items():
        if key[0] == "startup" and all(r["status"] == "ok" for r in samples):
            s = key[1]
            wall = [r["wall_ns"] / 1e3 for r in samples]
            k["startup." + s] = ("%.0f" % st.median(wall), st.median(wall))
            k["startup-p10." + s] = ("%.0f" % nearest_rank(wall, 0.10), nearest_rank(wall, 0.10))
            k["startup-p90." + s] = ("%.0f" % nearest_rank(wall, 0.90), nearest_rank(wall, 0.90))
            peak = st.median([r["peak_kb"] for r in samples])
            k["startup-peak." + s] = ("%.1f" % (peak * 1024 / 1e6), peak)
            k["startup-runs." + s] = (str(len(samples)), len(samples))
    if ("floor",) in many:
        wall = st.median([r["wall_ns"] / 1e3 for r in many["floor",]])
        k["floor.wall"] = ("%.0f" % wall, wall)
        peak = st.median([r["peak_kb"] for r in many["floor",]])
        k["floor.peak"] = ("%g" % peak, peak)
    if floor_rows:
        k["floor.instructions"] = (str(floor_instructions), floor_instructions)

    # builds
    build_sides = {key[2] for key in last if key[0] == "build"}
    build_programs = {key[1] for key in last if key[0] == "build"}
    for s in build_sides:
        for p in build_programs:
            clean = last.get(("build", p, s, "clean"))
            if clean is None or clean["status"] != "ok":
                continue
            fastest = clean["wall_ns"]
            second = last.get(("build", p, s, "again"))
            if second is not None and second["status"] == "ok" and second["wall_ns"] < fastest:
                fastest = second["wall_ns"]
            k["build.clean.%s.%s" % (p, s)] = ("%.1f" % (fastest / 1e6), fastest / 1e6)
            edited = last.get(("build", p, s, "edit"))
            if edited is not None and edited["status"] == "ok":
                k["build.edit.%s.%s" % (p, s)] = ("%.1f" % (edited["wall_ns"] / 1e6), edited["wall_ns"] / 1e6)
            size = clean["stripped_bytes"] if isinstance(clean.get("stripped_bytes"), int) else clean["bytes"]
            k["size.%s.%s" % (p, s)] = ("%.0f" % (size / 1000), size)
            if s in CG:
                said = []
                if clean.get("stage") != "b":
                    if clean.get("native_top") is True:
                        said.append("the top level")
                    done, left = clean.get("native_compiled"), clean.get("native_left")
                    if isinstance(done, int) and isinstance(left, int) and done + left > 0:
                        said.append("%d of %d functions" % (done, done + left))
                    whole, guessed = clean.get("native_entries"), clean.get("native_guessed")
                    if type(whole) is int and whole > 0:
                        said.append("%d whole" % whole)
                    if type(guessed) is int and guessed > 0:
                        said.append("%d on declared types" % guessed)
                words = ", ".join(said) or "none"
                k["native.%s.%s" % (p, s)] = (words, words)
                if type(clean.get("native_note")) is str:
                    k["note.%s.%s" % (p, s)] = (clean["native_note"], clean["native_note"])
                if type(clean.get("runtime_bytes")) is int:
                    payload = clean["bytes"] - clean["runtime_bytes"]
                    k["payload.%s.%s" % (p, s)] = ("%.0f" % (payload / 1000), payload)
                    if p == "hello":
                        k["runtime.size." + s] = ("%.0f" % (clean["runtime_bytes"] / 1000), clean["runtime_bytes"])
                        k["runtime.target." + s] = (clean.get("target") or "nothing",) * 2
                        k["runtime.needs." + s] = (clean.get("needs") or "nothing",) * 2
        if all("build.clean.%s.%s" % (p, s) in k for p in SIXTEEN):
            total = math.fsum(k["build.clean.%s.%s" % (p, s)][1] for p in SIXTEEN)
            k["build-total." + s] = ("%.1f" % total, total)
        twice = [(last.get(("build", p, s, "clean")), last.get(("build", p, s, "again"))) for p in SIXTEEN]
        twice = [(a, b) for a, b in twice if a and b and a["status"] == "ok" and b["status"] == "ok"]
        if twice:
            k["built." + s] = (str(len(twice)), len(twice))
            equal = sum(1 for a, b in twice if a["sha256"] == b["sha256"])
            k["same." + s] = (str(equal), equal)

    # SIMD, the tail, a loop turn
    for key, r in last.items():
        if key[0] == "simd":
            k["simd.%s.%s" % (key[1], key[2])] = (str(r["packed"]), r["packed"])
            k["simd-wide.%s.%s" % (key[1], key[2])] = (str(r["wide"]), r["wide"])
        if key[0] == "tail" and r["status"] == "ok":
            s, n, top = key[1], r["count"], r["top"]
            k["tail.median." + s] = ("%.1f" % (r["median_ns"] / 1e3), r["median_ns"] / 1e3)
            for name, q in (("p99", 0.99), ("p999", 0.999)):
                index = n - max(1, math.ceil(q * n))
                if 0 <= index < len(top):
                    k["tail.%s.%s" % (name, s)] = ("%.1f" % (top[index] / 1e3), top[index] / 1e3)
            k["tail.max." + s] = ("%.1f" % (top[0] / 1e3), top[0] / 1e3)
            k["tail.requests." + s] = (str(r["requests"]), r["requests"])
            k["tail.batched." + s] = (str(r["batched"]), r["batched"])
        if key[0] == "costs" and r["status"] == "ok":
            end = key[2] if key[3] is None else key[2] + "." + key[3]
            for name, member in (("turn.", "instructions"), ("turn-cycles.", "cycles")):
                per = (r[member + "_large"] - r[member + "_small"]) / r["turns"]
                k["%s%s.%s" % (name, key[1], end)] = ("%.1f" % per, per)
            k["turn-count." + key[1]] = (str(r["turns"]), r["turns"])
            if type(r.get("turns_small")) is int:
                a_turn = (r["instructions_large"] - r["instructions_small"]) / r["turns"]
                once = (r["instructions_small"] - floor_instructions - a_turn * r["turns_small"]) / 1e6
                k["once.%s.%s" % (key[1], end)] = (three_steps(once), once)
        if key[0] == "calls" and r["status"] == "ok":
            k["calls." + key[1]] = (str(r["calls"]), r["calls"])
            k["calls-opens." + key[1]] = (str(r["opens"]), r["opens"])
            k["calls-failed." + key[1]] = (str(r["failed"]), r["failed"])
        if key[0] == "held" and r["status"] == "ok":
            for name, member in (("own", "anon_kb"), ("file", "file_kb")):
                k["held-%s.%s" % (name, key[1])] = ("%.1f" % (r[member] * 1024 / 1e6), r[member])

    # hashmap, phase by phase
    phase_sizes = {}
    for key, r in last.items():
        if key[0] != "phases" or r["status"] != "ok":
            continue
        side, n = key[1], key[2]
        phase_sizes.setdefault(side, []).append(n)
        each = {"insert": (r["instructions_1"] - floor_instructions) / n,
                "lookup": (r["instructions_2"] - r["instructions_1"]) / (2 * n),
                "removal": (r["instructions_3"] - r["instructions_2"]) / ((n + 1) // 2)}
        for what, v in each.items():
            k["phase.%s.%s.%d" % (what, side, n)] = ("%.0f" % v, v)

    # conditions
    if conditions is not None:
        for name, member in (("cpu", "cpu"), ("cores", "cores"), ("kernel", "kernel"), ("governor", "governor"),
                             ("pinned", "pinned_cpu"), ("reader", "reader_cpu")):
            v = conditions.get(member)
            k["machine." + name] = ("unknown", "unknown") if v is None else (str(v), v)
        for tool, v in (conditions.get("versions") or {}).items():
            k["version." + tool] = (v or "unknown", v or "unknown")
        for tool, v in (conditions.get("sha256") or {}).items():
            k["sha256." + tool] = (v, v)
        for side, v in (conditions.get("flags") or {}).items():
            k["flags." + side] = (v, v)
        for p, both in sizes.items():
            for z in ("small", "full"):
                v = both.get(z)
                k["size.%s.%s" % (z, p)] = ("none", "none") if v is None else (str(v), v)
    loads = [r["load"] for key, samples in many.items() if key[0] == "time" for r in samples if "load" in r]
    if loads:
        k["load.min"] = ("%.1f" % min(loads), min(loads))
        k["load.max"] = ("%.1f" % max(loads), max(loads))
    seen = list(dict.fromkeys(r["profile"] for r in rows if r["part"] == "time" and r.get("profile")))
    if seen:
        k["load.profile"] = (", ".join(seen), ", ".join(seen))
    counted = [r for r in rows if r.get("part") == "build" and last["build", r["program"], r["side"], r["kind"]] is r]
    seen = list(dict.fromkeys(r["profile"] for r in counted if r.get("profile")))
    if seen:
        k["build.profile"] = (", ".join(seen), ", ".join(seen))
    if rows:
        k["date.first"] = (rows[0]["at"], rows[0]["at"])
        k["date.last"] = (rows[-1]["at"], rows[-1]["at"])
    return k, sizes, phase_sizes


def tables(k, sizes, phase_sizes, earlier):
    """SPEC B7: a function from a table's name to its Markdown."""
    def t(key):
        return k[key][0] if key in k else None

    def cell(key):
        return t(key) or EN

    def pair(first, second):
        a, b = t(first), t(second)
        return EN if a is None and b is None else "%s / %s" % (a or EN, b or EN)

    def spread(tag):
        return EN if t("wall-p10." + tag) is None else t("wall-p10." + tag) + EN + t("wall-p90." + tag)

    def full_of(p):
        s = sizes.get(p) or {}
        return "small" if s.get("small") == s.get("full") else "full"

    def markdown(header, body, text=1):
        marks = ["---"] * text + ["---:"] * (len(header) - text)
        lines = ["| %s |" % " | ".join(header), "|%s|" % "|".join(marks)]
        for row in body:
            if len(row) > text and all(c == EN for c in row[text:]):
                continue
            lines.append("| %s |" % " | ".join(row))
        return "\n".join(lines)

    def grid(programs, sides, what):
        return markdown(["program"] + [NAMES[s] for s in sides],
                        [["`" + p + "`"] + [what(p, s) for s in sides] for p in programs])

    small_sides, full_sides = SYS + CG, SYS + NAT

    def ratio_table(a, others):
        header = ["program"] + [DIV + " " + ("types off" if b == "cig-untyped" else NAMES[b]) for b in others]
        body = [["`" + p + "`"] + [pair("ratio.wall.%s.%s.%s.small" % (p, a, b),
                                        "ratio.instructions.%s.%s.%s.small" % (p, a, b)) for b in others] for p in SET]
        body.append(["**geometric mean**"] + [pair("geomean.wall.%s.%s.small" % (a, b),
                                                   "geomean.instructions.%s.%s.small" % (a, b)) for b in others])
        return markdown(header, body)

    def ratio_full():
        pairs = [(b, "c") for b in SYS[1:]] + [(n, n[:-7]) for n in NAT]
        header = ["program"] + ["%s %s %s" % (NAMES[a], DIV, NAMES[b]) for a, b in pairs]
        body = [["`" + p + "`"] + [pair("ratio.wall.%s.%s.%s.full" % (p, a, b),
                                        "ratio.instructions.%s.%s.%s.full" % (p, a, b)) for a, b in pairs] for p in SET]
        body.append(["**geometric mean**"] + [pair("geomean.wall.%s.%s.full" % (a, b),
                                                   "geomean.instructions.%s.%s.full" % (a, b)) for a, b in pairs])
        return markdown(header, body)

    def startup():
        body = [[NAMES[s], cell("startup." + s), t("startup-p10." + s) + EN + t("startup-p90." + s),
                 cell("instructions.hello.%s.small" % s), cell("calls." + s), cell("startup-peak." + s),
                 cell("startup-runs." + s)]
                for s in SYS + CG + NAT if "startup." + s in k]
        return markdown(["side", "median, us", "p10" + EN + "p90, us", "instructions, M", "system calls", "peak, MB",
                         "runs"], body)

    def build():
        body = [["`" + p + "`"] + [cell("build.clean.%s.%s" % (p, s)) for s in small_sides] for p in SIXTEEN]
        body.append(["**all sixteen**"] + [cell("build-total." + s) for s in small_sides])
        return markdown(["program"] + [NAMES[s] for s in small_sides], body)

    def simd(p, s):
        if "simd.%s.%s" % (p, s) not in k:
            return EN
        wide = k["simd-wide.%s.%s" % (p, s)][1]
        packed = t("simd.%s.%s" % (p, s))
        return "%s (%d wide)" % (packed, wide) if s in NAT and wide > 0 else packed

    def tail():
        columns = ("requests", "median", "p99", "p999", "max", "batched")
        body = [[NAMES[s]] + [cell("tail.%s.%s" % (c, s)) for c in columns] for s in small_sides if "tail.median." + s in k]
        return markdown(["side", "requests", "median, us", "p99, us", "p99.9, us", "longest, us",
                         "answers read two at once"], body)

    def costs():
        columns = ("c", "rust", "cig-untyped.off", "cig-untyped.on", "cigar.off", "cigar.on")
        body = [["`" + p + "`", cell("turn-count." + p)] + [cell("turn.%s.%s" % (p, c)) for c in columns]
                for p in ("nbody", "spectral-norm", "mandelbrot")]
        return markdown(["program", "turns", "C", "Rust", "types off, budget off", "types off, budget on",
                         "typed, budget off", "typed, budget on"], body)

    def library():
        body = []
        for p in ("json", "regex-redux"):
            row = ["`" + p + "`"]
            for kind in ("wall", "instructions"):
                row += [cell("%s.%s.cigar.small" % (kind, p)), cell("%s.%s-lib.cigar.small" % (kind, p)),
                        cell("%s.%s.c.small" % (kind, p))]
            body.append(row)
        return markdown(["program", "own code, ms", "library, ms", "C, ms", "own code, M instructions",
                         "library, M instructions", "C, M instructions"], body)

    def once():
        columns = ("c", "rust", "cig-untyped.off", "cigar.off")
        body = [["`" + p + "`"] + [cell("once.%s.%s" % (p, c)) for c in columns] for p in ("nbody", "spectral-norm", "mandelbrot")]
        return markdown(["program", "C", "Rust", "CigarScript, types off", "CigarScript"], body)

    def stage_b():
        body = [["`" + p + "`", t("note.%s.cigar" % p)] for p in SIXTEEN if "note.%s.cigar" % p in k]
        return markdown(["program", "what cigcompile says"], body, text=2)

    def changed():
        if "before" not in earlier:
            raise SystemExit("check.py: the table `changed` needs --earlier before NUMBERS.json")
        first = earlier["before"]

        def then(key):
            return first[key]["text"] if key in first else EN
        body = []
        for p in SET:
            c, u = "ratio.instructions.%s.cigar.c.small" % p, "ratio.instructions.%s.cigar.cig-untyped.small" % p
            body.append(["`" + p + "`", then(c), cell(c), then(u), cell(u)])
        c, u = "geomean.instructions.cigar.c.small", "geomean.instructions.cigar.cig-untyped.small"
        body.append(["**geometric mean**", then(c), cell(c), then(u), cell(u)])
        return markdown(["program", DIV + " C, first run", DIV + " C, now", DIV + " types off, first run",
                         DIV + " types off, now"], body)

    def phases():
        body = [[NAMES[s], str(n)] + [cell("phase.%s.%s.%d" % (what, s, n)) for what in ("insert", "lookup", "removal")]
                for s in CG for n in sorted(phase_sizes.get(s, []))]
        return markdown(["side", "keys", "an insert", "a lookup", "a removal"], body)

    def conditions():
        plain = [("processor", "machine.cpu"), ("logical cores", "machine.cores"), ("kernel", "machine.kernel"),
                 ("CPU governor", "machine.governor"), ("measured programs pinned to CPU", "machine.pinned"),
                 ("the tail's reader on CPU", "machine.reader"),
                 ("load average during the rounds, lowest", "load.min"),
                 ("load average during the rounds, highest", "load.max"),
                 ("power profile during the rounds", "load.profile"),
                 ("power profile during the builds", "build.profile"),
                 ("first row (UTC)", "date.first"), ("last row (UTC)", "date.last"),
                 ("launcher's floor: wall, us", "floor.wall"), ("launcher's floor: peak, kB", "floor.peak"),
                 ("launcher's floor: instructions", "floor.instructions")]
        plain += [(tool, "version." + tool) for tool in "gcc g++ rustc zig cig cigar cigcompile perf".split()]
        body = [[label, t(key)] for label, key in plain if key in k]
        body += [["sha256 of `%s`" % tool, "`%s`" % t("sha256." + tool)] for tool in ("cig", "cigar", "cigcompile")
                 if "sha256." + tool in k]
        body += [["flags of `%s`" % s, "`%s`" % t("flags." + s)] for s in SYS + CG + NAT if "flags." + s in k]
        return markdown(["", "value"], body, text=2)

    made = {
        "sizes": lambda: markdown(["program", "small", "full"],
                                  [["`" + p + "`", cell("size.small." + p), cell("size.full." + p)] for p in SET]),
        "wall-small": lambda: grid(SET, small_sides, lambda p, s: cell("wall.%s.%s.small" % (p, s))),
        "spread-small": lambda: grid(SET, small_sides, lambda p, s: spread("%s.%s.small" % (p, s))),
        "instructions-small": lambda: grid(SET, small_sides, lambda p, s: cell("instructions.%s.%s.small" % (p, s))),
        "ratio-small": lambda: ratio_table("cigar", SYS + ["cig-untyped"]),
        "ratio-untyped": lambda: ratio_table("cig-untyped", SYS),
        "wall-full": lambda: grid(SET, full_sides, lambda p, s: cell("wall.%s.%s.%s" % (p, s, full_of(p)))),
        "spread-full": lambda: grid(SET, full_sides, lambda p, s: spread("%s.%s.%s" % (p, s, full_of(p)))),
        "instructions-full": lambda: grid(SET, full_sides, lambda p, s: cell("instructions.%s.%s.%s" % (p, s, full_of(p)))),
        "ratio-full": ratio_full,
        "memory-small": lambda: grid(SET + ["hello"], small_sides, lambda p, s: cell("peak.%s.%s.small" % (p, s))),
        "memory-full": lambda: grid(SET, SYS, lambda p, s: cell("peak.%s.%s.%s" % (p, s, full_of(p)))),
        "held": lambda: markdown(["side", "its own memory", "pages of its file"],
                                 [[NAMES[s], cell("held-own." + s), cell("held-file." + s)]
                                  for s in SYS + CG if "held-own." + s in k]),
        "startup": startup,
        "size": lambda: grid(SIXTEEN, small_sides, lambda p, s: cell("size.%s.%s" % (p, s))),
        "build": build,
        "build-edit": lambda: grid(["hello", "nbody", "json"], small_sides,
                                   lambda p, s: pair("build.clean.%s.%s" % (p, s), "build.edit.%s.%s" % (p, s))),
        "same": lambda: markdown(["side", "built twice", "same bytes"],
                                 [[NAMES[s], cell("built." + s), cell("same." + s)] for s in small_sides if "built." + s in k]),
        "simd": lambda: grid(SET, full_sides, simd),
        "tail": tail,
        "native": lambda: markdown(["program", "CigarScript", "CigarScript, types off"],
                                   [["`" + p + "`", cell("native.%s.cigar" % p), cell("native.%s.cig-untyped" % p)]
                                    for p in SIXTEEN], text=3),
        "costs": costs,
        "library": library,
        "hashmap-phases": phases,
        "once": once,
        "payload": lambda: grid(SIXTEEN, CG, lambda p, s: cell("payload.%s.%s" % (p, s))),
        "stage-b": stage_b,
        "changed": changed,
        "conditions": conditions,
    }
    return made


def main(argv):
    rows_path = numbers_path = None
    renders = []
    earlier = {}
    issues = None
    i = 0
    while i < len(argv):
        if argv[i] == "--rows":
            rows_path, i = argv[i + 1], i + 2
        elif argv[i] == "--numbers":
            numbers_path, i = argv[i + 1], i + 2
        elif argv[i] == "--render":
            renders.append((argv[i + 1], argv[i + 2]))
            i += 3
        elif argv[i] == "--issues":
            with open(argv[i + 1], encoding="utf-8") as f:
                issues = json.load(f)
            i += 2
        elif argv[i] == "--earlier":
            with open(argv[i + 2], encoding="utf-8") as f:
                earlier[argv[i + 1]] = json.load(f)
            i += 3
        else:
            raise SystemExit(__doc__)
    if not rows_path or not numbers_path:
        raise SystemExit(__doc__)
    with open(rows_path, encoding="utf-8") as f:
        rows = [json.loads(line) for line in f if line.strip()]
    k, sizes, phase_sizes = compute(rows)
    differences = []
    with open(numbers_path, encoding="utf-8") as f:
        raw = f.read()
    given = json.loads(raw)
    for key in sorted(set(k) | set(given)):
        if key not in given:
            differences.append("%s: computed here, not in the numbers file" % key)
        elif key not in k:
            differences.append("%s: in the numbers file, not computed here" % key)
        else:
            text, value = k[key]
            theirs = given[key]
            if set(theirs) != {"text", "value"} or theirs["text"] != text:
                differences.append("%s: text %r here, %r there" % (key, text, theirs.get("text")))
            elif isinstance(value, float):
                other = theirs["value"]
                if not isinstance(other, (int, float)) or isinstance(other, bool) or \
                        abs(other - value) > 1e-9 * max(abs(value), abs(other)):
                    differences.append("%s: value %r here, %r there" % (key, value, other))
            elif theirs["value"] != value or isinstance(theirs["value"], bool) != isinstance(value, bool):
                differences.append("%s: value %r here, %r there" % (key, value, theirs["value"]))
    canonical = json.dumps(given, indent=1, sort_keys=True) + "\n"
    if raw != canonical:
        differences.append("the numbers file is not written as SPEC B4 says (indent 1, sorted keys, one newline)")
    made = tables(k, sizes, phase_sizes, earlier)

    def fill(found):
        inside = found.group(1)
        if inside.startswith("table:"):
            if inside[6:] not in made:
                raise SystemExit("check.py: the template names a table that does not exist: %s" % inside[6:])
            return made[inside[6:]]()
        if inside.startswith("issue:"):
            if issues is None:
                return found.group(0)
            if inside[6:] not in issues:
                raise SystemExit("check.py: the issues file has no %s" % inside[6:])
            return issues[inside[6:]]
        if inside.startswith("earlier:"):
            parts = inside.split(":", 2)
            if len(parts) != 3 or parts[1] not in earlier or parts[2] not in earlier[parts[1]]:
                raise SystemExit("check.py: no earlier run has this: %s" % inside)
            return earlier[parts[1]][parts[2]]["text"]
        if inside not in k:
            raise SystemExit("check.py: the template names a key that does not exist: %s" % inside)
        return k[inside][0]

    for template, out in renders:
        with open(template, encoding="utf-8") as f:
            mine = re.sub(r"\{\{([^{}]+)\}\}", fill, f.read())
        with open(out, encoding="utf-8", newline="") as f:
            theirs = f.read()
        if mine != theirs:
            a, b = mine.split("\n"), theirs.split("\n")
            for n in range(max(len(a), len(b))):
                x = a[n] if n < len(a) else "(no line)"
                y = b[n] if n < len(b) else "(no line)"
                if x != y:
                    differences.append("%s: line %d: rendered here as %r, the document has %r" % (out, n + 1, x, y))
                    break
    for d in differences:
        print(d)
    print("check.py: %d keys, %d documents, %d differences" % (len(k), len(renders), len(differences)))
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
