#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
# SPDX-License-Identifier: FSL-1.1-ALv2
"""report.py: every number of a systems-set run, and the paper rendered from them.

    report.py --rows rows.jsonl --numbers numbers.json [--render TEMPLATE OUT ...] [--earlier NAME NUMBERS.json ...]
              [--issues FILE]

Written to SPEC.md, part B. `check.py` computes the same numbers again without this file's code.
"""
import argparse
import json
import math
import re
import statistics

COMPUTE = ["nbody", "spectral-norm", "fannkuch-redux", "mandelbrot", "binary-trees", "fasta", "k-nucleotide",
           "reverse-complement", "pidigits", "regex-redux", "json", "hashmap", "sort", "ray-tracer"]
BUILT = COMPUTE + ["hello", "tail"]
LABEL = {"c": "C", "cpp": "C++", "rust": "Rust", "zig": "Zig", "cigar": "CigarScript",
         "cig-untyped": "CigarScript, types off", "c-native": "C native", "cpp-native": "C++ native",
         "rust-native": "Rust native", "zig-native": "Zig native", "zig-safe": "Zig safe"}
SYSTEMS = ["c", "cpp", "rust", "zig"]
NATIVE = ["c-native", "cpp-native", "rust-native", "zig-native"]
CIG = ["cigar", "cig-untyped"]
DASH = "\u2013"


def ms(v):
    return "%.1f" % v


def us(v):
    return "%.0f" % v


def mb(kb):
    return "%.1f" % (kb * 1024 / 1e6)


def kb(b):
    return "%.0f" % (b / 1000)


def big(m):
    if m < 10:
        return "%.2f" % m
    if m < 100:
        return "%.1f" % m
    return "%.0f" % m


def quantile(samples, q):
    x = sorted(samples)
    return x[max(1, math.ceil(q * len(x))) - 1]


def geomean(ratios):
    return math.exp(math.fsum(math.log(r) for r in ratios) / len(ratios))


class Numbers:
    def __init__(self, rows):
        self.rows = rows
        self.keys = {}
        self.last = {}
        self.samples = {}
        for r in rows:
            part = r.get("part")
            if part in ("build",):
                self.last[(part, r["program"], r["side"], r["kind"])] = r
            elif part == "check":
                self.last[(part, r["program"], r["side"], r["size"])] = r
            elif part == "tail":
                self.last[(part, r["side"])] = r
            elif part == "simd":
                self.last[(part, r["program"], r["side"])] = r
            elif part == "costs":
                self.last[(part, r["program"], r["side"], r.get("budget"))] = r
            elif part == "phases":
                self.last[(part, r["side"], r.get("n"))] = r
            elif part in ("calls", "held"):
                self.last[(part, r["side"])] = r
            elif part in ("time", "count"):
                self.samples.setdefault((part, r["program"], r["side"], r["size"]), []).append(r)
            elif part == "startup":
                self.samples.setdefault((part, r["side"]), []).append(r)
            elif part in ("floor", "floor-count"):
                self.samples.setdefault((part,), []).append(r)
            elif part == "conditions":
                self.last[("conditions",)] = r
        self.sizes = (self.last.get(("conditions",)) or {}).get("sizes") or {}
        self.earlier = None
        self.compute()

    def put(self, key, value, text):
        self.keys[key] = {"text": text, "value": value}

    def text(self, key):
        return self.keys[key]["text"] if key in self.keys else None

    def valid(self, p, s, z):
        check = self.last.get(("check", p, s, z))
        times = self.samples.get(("time", p, s, z), [])
        return bool(check and check["status"] == "ok" and times and all(t["status"] == "ok" for t in times))

    def real_size(self, p, z):
        """`full` for a program with one size means `small`."""
        base = p[:-4] if p.endswith("-lib") else p
        s = self.sizes.get(base) or {}
        return "small" if z == "full" and s.get("small") == s.get("full") else z

    def compute(self):
        floor_counts = self.samples.get(("floor-count",), [])
        floor_i = min([r["instructions"] for r in floor_counts if r.get("instructions")], default=0)
        floor_c = min([r["cycles"] for r in floor_counts if r.get("cycles")], default=0)
        triples = sorted({k[1:] for k in self.samples if k[0] == "time"})
        for p, s, z in triples:
            if not self.valid(p, s, z):
                continue
            t = self.samples[("time", p, s, z)]
            walls = [r["wall_ns"] / 1e6 for r in t]
            name = "%s.%s.%s" % (p, s, z)
            self.put("wall." + name, statistics.median(walls), ms(statistics.median(walls)))
            self.put("wall-p10." + name, quantile(walls, 0.10), ms(quantile(walls, 0.10)))
            self.put("wall-p90." + name, quantile(walls, 0.90), ms(quantile(walls, 0.90)))
            cpu = statistics.median([(r["user_us"] + r["sys_us"]) / 1e3 for r in t])
            self.put("cpu." + name, cpu, ms(cpu))
            peak = statistics.median([r["peak_kb"] for r in t])
            self.put("peak." + name, peak, mb(peak))
            self.put("rounds." + name, len(t), str(len(t)))
            counts = [r for r in self.samples.get(("count", p, s, z), []) if r["status"] == "ok"]
            if counts:
                i = (min(r["instructions"] for r in counts) - floor_i) / 1e6
                c = (min(r["cycles"] for r in counts) - floor_c) / 1e6
                self.put("instructions." + name, i, big(i))
                self.put("cycles." + name, c, big(c))
        pairs = [(a, b, "small") for a in CIG for b in SYSTEMS] + [("cigar", "cig-untyped", "small")]
        pairs += [(b, "c", "full") for b in ("cpp", "rust", "zig")] + [(n, n[:-7], "full") for n in NATIVE]
        for a, b, z in pairs:
            for kind in ("wall", "instructions"):
                ratios = []
                for p in COMPUTE:
                    rz = self.real_size(p, z)
                    x = self.keys.get("%s.%s.%s.%s" % (kind, p, a, rz))
                    y = self.keys.get("%s.%s.%s.%s" % (kind, p, b, rz))
                    if x and y:
                        r = x["value"] / y["value"]
                        self.put("ratio.%s.%s.%s.%s.%s" % (kind, p, a, b, z), r, big(r))
                        ratios.append(r)
                if ratios:
                    g = geomean(ratios)
                    self.put("geomean.%s.%s.%s.%s" % (kind, a, b, z), g, big(g))
                    self.put("n.%s.%s.%s.%s" % (kind, a, b, z), len(ratios), str(len(ratios)))
        for key, rows in self.samples.items():
            if key[0] != "startup" or not all(r["status"] == "ok" for r in rows):
                continue
            s = key[1]
            walls = [r["wall_ns"] / 1e3 for r in rows]
            self.put("startup." + s, statistics.median(walls), us(statistics.median(walls)))
            self.put("startup-p10." + s, quantile(walls, 0.10), us(quantile(walls, 0.10)))
            self.put("startup-p90." + s, quantile(walls, 0.90), us(quantile(walls, 0.90)))
            peak = statistics.median([r["peak_kb"] for r in rows])
            self.put("startup-peak." + s, peak, mb(peak))
            self.put("startup-runs." + s, len(rows), str(len(rows)))
        floors = self.samples.get(("floor",), [])
        if floors:
            w = statistics.median([r["wall_ns"] / 1e3 for r in floors])
            self.put("floor.wall", w, us(w))
            k = statistics.median([r["peak_kb"] for r in floors])
            self.put("floor.peak", k, "%g" % k)
        if floor_counts:
            self.put("floor.instructions", floor_i, str(floor_i))
        self.builds()
        for key, r in self.last.items():
            if key[0] == "simd":
                self.put("simd.%s.%s" % key[1:], r["packed"], str(r["packed"]))
                self.put("simd-wide.%s.%s" % key[1:], r["wide"], str(r["wide"]))
            elif key[0] == "tail" and r["status"] == "ok":
                self.tail(key[1], r)
            elif key[0] == "costs" and r["status"] == "ok":
                name = "%s.%s" % (key[1], key[2]) + ("" if key[3] is None else "." + key[3])
                turn = (r["instructions_large"] - r["instructions_small"]) / r["turns"]
                cycles = (r["cycles_large"] - r["cycles_small"]) / r["turns"]
                self.put("turn." + name, turn, "%.1f" % turn)
                self.put("turn-cycles." + name, cycles, "%.1f" % cycles)
                self.put("turn-count." + key[1], r["turns"], str(r["turns"]))
                if isinstance(r.get("turns_small"), int):
                    once = (r["instructions_small"] - floor_i - turn * r["turns_small"]) / 1e6
                    self.put("once." + name, once, big(once))
            elif key[0] == "calls" and r["status"] == "ok":
                self.put("calls." + key[1], r["calls"], str(r["calls"]))
                self.put("calls-opens." + key[1], r["opens"], str(r["opens"]))
                self.put("calls-failed." + key[1], r["failed"], str(r["failed"]))
            elif key[0] == "held" and r["status"] == "ok":
                self.put("held-own." + key[1], r["anon_kb"], mb(r["anon_kb"]))
                self.put("held-file." + key[1], r["file_kb"], mb(r["file_kb"]))
        for key, r in self.last.items():
            if key[0] == "phases" and r["status"] == "ok":
                s, n = key[1], key[2]
                name = "%s.%d" % (s, n)
                insert = (r["instructions_1"] - floor_i) / n
                lookup = (r["instructions_2"] - r["instructions_1"]) / (2 * n)
                removal = (r["instructions_3"] - r["instructions_2"]) / ((n + 1) // 2)
                self.put("phase.insert." + name, insert, "%.0f" % insert)
                self.put("phase.lookup." + name, lookup, "%.0f" % lookup)
                self.put("phase.removal." + name, removal, "%.0f" % removal)
        self.conditions()

    def builds(self):
        sides = sorted({k[2] for k in self.last if k[0] == "build"})
        programs = sorted({k[1] for k in self.last if k[0] == "build"})
        for s in sides:
            for p in programs:
                clean = self.last.get(("build", p, s, "clean"))
                if not clean or clean["status"] != "ok":
                    continue
                walls = [clean["wall_ns"] / 1e6]
                again = self.last.get(("build", p, s, "again"))
                if again and again["status"] == "ok":
                    walls.append(again["wall_ns"] / 1e6)
                self.put("build.clean.%s.%s" % (p, s), min(walls), ms(min(walls)))
                edit = self.last.get(("build", p, s, "edit"))
                if edit and edit["status"] == "ok":
                    self.put("build.edit.%s.%s" % (p, s), edit["wall_ns"] / 1e6, ms(edit["wall_ns"] / 1e6))
                stripped = clean.get("stripped_bytes")
                size = stripped if isinstance(stripped, int) else clean["bytes"]
                self.put("size.%s.%s" % (p, s), size, kb(size))
                if s in CIG:
                    parts = []
                    if clean.get("stage") != "b":
                        if clean.get("native_top") is True:
                            parts.append("the top level")
                        c, left = clean.get("native_compiled"), clean.get("native_left")
                        if isinstance(c, int) and isinstance(left, int) and c + left > 0:
                            parts.append("%d of %d functions" % (c, c + left))
                        for member, words in (("native_entries", "%d whole"), ("native_guessed", "%d on declared types")):
                            n = clean.get(member)
                            if isinstance(n, int) and not isinstance(n, bool) and n > 0:
                                parts.append(words % n)
                    summary = ", ".join(parts) if parts else "none"
                    self.put("native.%s.%s" % (p, s), summary, summary)
                    if isinstance(clean.get("native_note"), str):
                        self.put("note.%s.%s" % (p, s), clean["native_note"], clean["native_note"])
                    held = clean.get("runtime_bytes")
                    if isinstance(held, int) and not isinstance(held, bool):
                        rest = clean["bytes"] - held
                        self.put("payload.%s.%s" % (p, s), rest, kb(rest))
                        if p == "hello":
                            self.put("runtime.size." + s, held, kb(held))
                            for member in ("target", "needs"):
                                v = clean.get(member)
                                self.put("runtime.%s.%s" % (member, s), v or "nothing", v or "nothing")
            cleans = [self.keys.get("build.clean.%s.%s" % (p, s)) for p in BUILT]
            if all(cleans):
                total = math.fsum(c["value"] for c in cleans)
                self.put("build-total." + s, total, ms(total))
            built = same = 0
            for p in BUILT:
                a, b = self.last.get(("build", p, s, "clean")), self.last.get(("build", p, s, "again"))
                if a and b and a["status"] == "ok" and b["status"] == "ok":
                    built += 1
                    same += a["sha256"] == b["sha256"]
            if built:
                self.put("built." + s, built, str(built))
                self.put("same." + s, same, str(same))

    def tail(self, s, r):
        n, top = r["count"], r["top"]
        self.put("tail.median." + s, r["median_ns"] / 1e3, "%.1f" % (r["median_ns"] / 1e3))
        for name, q in (("p99", 0.99), ("p999", 0.999)):
            at = n - max(1, math.ceil(q * n))
            if 0 <= at < len(top):
                self.put("tail.%s.%s" % (name, s), top[at] / 1e3, "%.1f" % (top[at] / 1e3))
        self.put("tail.max." + s, top[0] / 1e3, "%.1f" % (top[0] / 1e3))
        self.put("tail.requests." + s, r["requests"], str(r["requests"]))
        self.put("tail.batched." + s, r["batched"], str(r["batched"]))

    def conditions(self):
        c = self.last.get(("conditions",))
        if c:
            for key, member in (("cpu", "cpu"), ("cores", "cores"), ("kernel", "kernel"), ("governor", "governor"),
                                ("pinned", "pinned_cpu"), ("reader", "reader_cpu")):
                v = c.get(member)
                self.put("machine." + key, "unknown" if v is None else v, "unknown" if v is None else str(v))
            for t, v in (c.get("versions") or {}).items():
                self.put("version." + t, v or "unknown", v or "unknown")
            for t, v in (c.get("sha256") or {}).items():
                self.put("sha256." + t, v, v)
            for s, v in (c.get("flags") or {}).items():
                self.put("flags." + s, v, v)
            for p, sizes in (c.get("sizes") or {}).items():
                for z in ("small", "full"):
                    v = sizes.get(z)
                    self.put("size.%s.%s" % (z, p), "none" if v is None else v, "none" if v is None else str(v))
        loads = [r["load"] for k, rows in self.samples.items() if k[0] == "time" for r in rows if "load" in r]
        if loads:
            self.put("load.min", min(loads), "%.1f" % min(loads))
            self.put("load.max", max(loads), "%.1f" % max(loads))
        profiles = []
        for r in self.rows:
            if r["part"] == "time" and r.get("profile") and r["profile"] not in profiles:
                profiles.append(r["profile"])
        if profiles:
            self.put("load.profile", ", ".join(profiles), ", ".join(profiles))
        profiles = []
        for r in self.rows:
            if r["part"] == "build" and self.last[("build", r["program"], r["side"], r["kind"])] is r:
                if r.get("profile") and r["profile"] not in profiles:
                    profiles.append(r["profile"])
        if profiles:
            self.put("build.profile", ", ".join(profiles), ", ".join(profiles))
        if self.rows:
            self.put("date.first", self.rows[0]["at"], self.rows[0]["at"])
            self.put("date.last", self.rows[-1]["at"], self.rows[-1]["at"])

    # ---- tables

    def cell(self, key):
        return self.text(key) or DASH

    def both(self, a, b):
        x, y = self.text(a), self.text(b)
        if x is None and y is None:
            return DASH
        return "%s / %s" % (x or DASH, y or DASH)

    def spread(self, name):
        lo, hi = self.text("wall-p10." + name), self.text("wall-p90." + name)
        return DASH if lo is None else lo + DASH + hi

    def make(self, header, rows, text_columns=1):
        lines = ["| " + " | ".join(header) + " |",
                 "|" + "|".join("---" if i < text_columns else "---:" for i in range(len(header))) + "|"]
        for row in rows:
            numbers = row[text_columns:]
            if numbers and all(c == DASH for c in numbers):
                continue
            lines.append("| " + " | ".join(row) + " |")
        return "\n".join(lines)

    def per_program(self, programs, sides, cell):
        return self.make(["program"] + [LABEL[s] for s in sides],
                         [["`%s`" % p] + [cell(p, s) for s in sides] for p in programs])

    def table(self, name):
        small = SYSTEMS + CIG
        if name == "sizes":
            return self.make(["program", "small", "full"],
                             [["`%s`" % p, self.cell("size.small." + p), self.cell("size.full." + p)] for p in COMPUTE])
        if name == "wall-small":
            return self.per_program(COMPUTE, small, lambda p, s: self.cell("wall.%s.%s.small" % (p, s)))
        if name == "spread-small":
            return self.per_program(COMPUTE, small, lambda p, s: self.spread("%s.%s.small" % (p, s)))
        if name == "instructions-small":
            return self.per_program(COMPUTE, small, lambda p, s: self.cell("instructions.%s.%s.small" % (p, s)))
        if name in ("ratio-small", "ratio-untyped"):
            a = "cigar" if name == "ratio-small" else "cig-untyped"
            others = SYSTEMS + (["cig-untyped"] if a == "cigar" else [])
            header = ["program"] + ["\u00f7 " + ("types off" if b == "cig-untyped" else LABEL[b]) for b in others]
            rows = [["`%s`" % p] + [self.both("ratio.wall.%s.%s.%s.small" % (p, a, b),
                                              "ratio.instructions.%s.%s.%s.small" % (p, a, b)) for b in others]
                    for p in COMPUTE]
            rows.append(["**geometric mean**"] + [self.both("geomean.wall.%s.%s.small" % (a, b),
                                                            "geomean.instructions.%s.%s.small" % (a, b)) for b in others])
            return self.make(header, rows)
        full = SYSTEMS + NATIVE
        if name == "wall-full":
            return self.per_program(COMPUTE, full, lambda p, s: self.cell("wall.%s.%s.%s" % (p, s, self.real_size(p, "full"))))
        if name == "spread-full":
            return self.per_program(COMPUTE, full, lambda p, s: self.spread("%s.%s.%s" % (p, s, self.real_size(p, "full"))))
        if name == "instructions-full":
            return self.per_program(COMPUTE, full,
                                    lambda p, s: self.cell("instructions.%s.%s.%s" % (p, s, self.real_size(p, "full"))))
        if name == "ratio-full":
            pairs = [(b, "c") for b in ("cpp", "rust", "zig")] + [(n, n[:-7]) for n in NATIVE]
            header = ["program"] + ["%s \u00f7 %s" % (LABEL[a], LABEL[b]) for a, b in pairs]
            rows = [["`%s`" % p] + [self.both("ratio.wall.%s.%s.%s.full" % (p, a, b),
                                              "ratio.instructions.%s.%s.%s.full" % (p, a, b)) for a, b in pairs]
                    for p in COMPUTE]
            rows.append(["**geometric mean**"] + [self.both("geomean.wall.%s.%s.full" % (a, b),
                                                            "geomean.instructions.%s.%s.full" % (a, b)) for a, b in pairs])
            return self.make(header, rows)
        if name == "memory-small":
            return self.per_program(COMPUTE + ["hello"], small, lambda p, s: self.cell("peak.%s.%s.small" % (p, s)))
        if name == "memory-full":
            return self.per_program(COMPUTE, SYSTEMS, lambda p, s: self.cell("peak.%s.%s.%s" % (p, s, self.real_size(p, "full"))))
        if name == "held":
            return self.make(["side", "its own memory", "pages of its file"],
                             [[LABEL[s], self.cell("held-own." + s), self.cell("held-file." + s)]
                              for s in SYSTEMS + CIG if "held-own." + s in self.keys])
        if name == "startup":
            rows = []
            for s in SYSTEMS + CIG + NATIVE:
                if "startup." + s in self.keys:
                    rows.append([LABEL[s], self.cell("startup." + s),
                                 self.text("startup-p10." + s) + DASH + self.text("startup-p90." + s),
                                 self.cell("instructions.hello.%s.small" % s), self.cell("calls." + s),
                                 self.cell("startup-peak." + s), self.cell("startup-runs." + s)])
            return self.make(["side", "median, us", "p10" + DASH + "p90, us", "instructions, M", "system calls",
                              "peak, MB", "runs"], rows)
        if name == "size":
            return self.per_program(BUILT, small, lambda p, s: self.cell("size.%s.%s" % (p, s)))
        if name == "build":
            rows = [["`%s`" % p] + [self.cell("build.clean.%s.%s" % (p, s)) for s in small] for p in BUILT]
            rows.append(["**all sixteen**"] + [self.cell("build-total." + s) for s in small])
            return self.make(["program"] + [LABEL[s] for s in small], rows)
        if name == "build-edit":
            return self.per_program(["hello", "nbody", "json"], small,
                                    lambda p, s: self.both("build.clean.%s.%s" % (p, s), "build.edit.%s.%s" % (p, s)))
        if name == "same":
            rows = [[LABEL[s], self.cell("built." + s), self.cell("same." + s)] for s in small if "built." + s in self.keys]
            return self.make(["side", "built twice", "same bytes"], rows)
        if name == "simd":
            def simd(p, s):
                packed = self.text("simd.%s.%s" % (p, s))
                if packed is None:
                    return DASH
                wide = self.keys["simd-wide.%s.%s" % (p, s)]["value"]
                return "%s (%d wide)" % (packed, wide) if s in NATIVE and wide > 0 else packed
            return self.per_program(COMPUTE, full, simd)
        if name == "tail":
            rows = [[LABEL[s]] + [self.cell("tail.%s.%s" % (k, s)) for k in ("requests", "median", "p99", "p999", "max", "batched")]
                    for s in small if "tail.median." + s in self.keys]
            return self.make(["side", "requests", "median, us", "p99, us", "p99.9, us", "longest, us",
                              "answers read two at once"], rows)
        if name == "native":
            rows = [["`%s`" % p, self.cell("native.%s.cigar" % p), self.cell("native.%s.cig-untyped" % p)] for p in BUILT]
            return self.make(["program", "CigarScript", "CigarScript, types off"], rows, text_columns=3)
        if name == "costs":
            rows = [["`%s`" % p, self.cell("turn-count." + p)] +
                    [self.cell("turn.%s.%s" % (p, s)) for s in ("c", "rust", "cig-untyped.off", "cig-untyped.on",
                                                               "cigar.off", "cigar.on")]
                    for p in ("nbody", "spectral-norm", "mandelbrot")]
            return self.make(["program", "turns", "C", "Rust", "types off, budget off", "types off, budget on",
                              "typed, budget off", "typed, budget on"], rows)
        if name == "once":
            rows = [["`%s`" % p] + [self.cell("once.%s.%s" % (p, s)) for s in ("c", "rust", "cig-untyped.off", "cigar.off")]
                    for p in ("nbody", "spectral-norm", "mandelbrot")]
            return self.make(["program", "C", "Rust", "CigarScript, types off", "CigarScript"], rows)
        if name == "payload":
            return self.per_program(BUILT, CIG, lambda p, s: self.cell("payload.%s.%s" % (p, s)))
        if name == "stage-b":
            rows = [["`%s`" % p, self.keys["note.%s.cigar" % p]["text"]] for p in BUILT if "note.%s.cigar" % p in self.keys]
            return self.make(["program", "what cigcompile says"], rows, text_columns=2)
        if name == "changed":
            before = (self.earlier or {}).get("before")
            if before is None:
                raise SystemExit("report.py: the table `changed` needs --earlier before NUMBERS.json")

            def then(key):
                return before[key]["text"] if key in before else DASH
            rows = []
            for p in COMPUTE:
                rows.append(["`%s`" % p, then("ratio.instructions.%s.cigar.c.small" % p),
                             self.cell("ratio.instructions.%s.cigar.c.small" % p),
                             then("ratio.instructions.%s.cigar.cig-untyped.small" % p),
                             self.cell("ratio.instructions.%s.cigar.cig-untyped.small" % p)])
            rows.append(["**geometric mean**", then("geomean.instructions.cigar.c.small"),
                         self.cell("geomean.instructions.cigar.c.small"),
                         then("geomean.instructions.cigar.cig-untyped.small"),
                         self.cell("geomean.instructions.cigar.cig-untyped.small")])
            return self.make(["program", "\u00f7 C, first run", "\u00f7 C, now", "\u00f7 types off, first run",
                              "\u00f7 types off, now"], rows)
        if name == "hashmap-phases":
            rows = []
            for s in CIG:
                for n in sorted(k[2] for k, r in self.last.items() if k[0] == "phases" and k[1] == s and r["status"] == "ok"):
                    rows.append([LABEL[s], str(n)] + [self.cell("phase.%s.%s.%d" % (what, s, n))
                                                      for what in ("insert", "lookup", "removal")])
            return self.make(["side", "keys", "an insert", "a lookup", "a removal"], rows)
        if name == "library":
            rows = []
            for p in ("json", "regex-redux"):
                row = ["`%s`" % p]
                for kind in ("wall", "instructions"):
                    row += [self.cell("%s.%s.cigar.small" % (kind, p)), self.cell("%s.%s-lib.cigar.small" % (kind, p)),
                            self.cell("%s.%s.c.small" % (kind, p))]
                rows.append(row)
            return self.make(["program", "own code, ms", "library, ms", "C, ms", "own code, M instructions",
                              "library, M instructions", "C, M instructions"], rows)
        if name == "conditions":
            listed = [("processor", "machine.cpu"), ("logical cores", "machine.cores"), ("kernel", "machine.kernel"),
                      ("CPU governor", "machine.governor"), ("measured programs pinned to CPU", "machine.pinned"),
                      ("the tail's reader on CPU", "machine.reader"),
                      ("load average during the rounds, lowest", "load.min"),
                      ("load average during the rounds, highest", "load.max"),
                      ("power profile during the rounds", "load.profile"),
                      ("power profile during the builds", "build.profile"),
                      ("first row (UTC)", "date.first"), ("last row (UTC)", "date.last"),
                      ("launcher's floor: wall, us", "floor.wall"), ("launcher's floor: peak, kB", "floor.peak"),
                      ("launcher's floor: instructions", "floor.instructions")]
            listed += [(t, "version." + t) for t in ("gcc", "g++", "rustc", "zig", "cig", "cigar", "cigcompile", "perf")]
            rows = [[label, self.text(key)] for label, key in listed if key in self.keys]
            rows += [["sha256 of `%s`" % t, "`%s`" % self.text("sha256." + t)] for t in ("cig", "cigar", "cigcompile")
                     if "sha256." + t in self.keys]
            rows += [["flags of `%s`" % s, "`%s`" % self.text("flags." + s)] for s in SYSTEMS + CIG + NATIVE
                     if "flags." + s in self.keys]
            return self.make(["", "value"], rows, text_columns=2)
        raise SystemExit("report.py: no table named %s" % name)

    def render(self, template, earlier=None, issues=None):
        self.earlier = earlier

        def fill(found):
            inside = found.group(1)
            if inside.startswith("table:"):
                return self.table(inside[6:])
            if inside.startswith("issue:"):
                if issues is None:
                    return found.group(0)
                if inside[6:] not in issues:
                    raise SystemExit("report.py: the issues file has no %s" % inside[6:])
                return issues[inside[6:]]
            if inside.startswith("earlier:"):
                parts = inside.split(":", 2)
                if len(parts) != 3 or parts[1] not in (earlier or {}) or parts[2] not in earlier[parts[1]]:
                    raise SystemExit("report.py: no earlier run has this: %s" % inside)
                return earlier[parts[1]][parts[2]]["text"]
            if inside not in self.keys:
                raise SystemExit("report.py: the template names a key that does not exist: %s" % inside)
            return self.keys[inside]["text"]
        return re.sub(r"\{\{([^{}]+)\}\}", fill, template)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rows", required=True)
    ap.add_argument("--numbers", required=True)
    ap.add_argument("--render", nargs=2, action="append", default=[], metavar=("TEMPLATE", "OUT"))
    ap.add_argument("--issues", metavar="FILE", help="a JSON object of names and what stands for {{issue:NAME}}")
    ap.add_argument("--earlier", nargs=2, action="append", default=[], metavar=("NAME", "NUMBERS"),
                    help="another run's numbers.json, quoted in a template as {{earlier:NAME:KEY}}")
    a = ap.parse_args()
    earlier = {}
    for name, path in a.earlier:
        with open(path, encoding="utf-8") as f:
            earlier[name] = json.load(f)
    issues = None
    if a.issues:
        with open(a.issues, encoding="utf-8") as f:
            issues = json.load(f)
    with open(a.rows, encoding="utf-8") as f:
        rows = [json.loads(line) for line in f if line.strip()]
    numbers = Numbers(rows)
    with open(a.numbers, "w", encoding="utf-8") as f:
        json.dump(numbers.keys, f, indent=1, sort_keys=True)
        f.write("\n")
    for template, out in a.render:
        with open(template, encoding="utf-8") as f:
            text = f.read()
        with open(out, "w", encoding="utf-8", newline="") as f:
            f.write(numbers.render(text, earlier, issues))
    print("report.py: %d keys, %d documents" % (len(numbers.keys), len(a.render)))


if __name__ == "__main__":
    main()
