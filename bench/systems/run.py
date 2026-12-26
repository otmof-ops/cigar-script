#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
# SPDX-License-Identifier: FSL-1.1-ALv2
"""run.py: build, check and measure the systems set (otmof-ops/cigar-script#49).

    run.py --out DIR [--work DIR] PART [PART ...]
           [--only NAMES] [--sides NAMES] [--rounds N] [--seed N] [--cpu N] [--reader-cpu N]
           [--cig-bin DIR] [--zig PATH] [--rustc PATH] [--runtime PATH] [--limited PATH] [--runs N] [--requests N]
           [--count-runs N] [--sizes FILE]

The same sixteen programs in CigarScript, Rust, C, C++ and Zig (`programs/`), one algorithm each. A *side*
is one way of building a program; SPEC.md names them, their flags, and every number made from what this
file writes. It writes one thing: `DIR/rows.jsonl`, one JSON object a line, appended to. Every invocation
starts with a `conditions` row (the machine, the load, every tool's version), so a file of rows says what
made each of them.

The parts, each asked for by name, in the order they are usually run:

    tools     the conditions row and nothing else (every other part writes one too)
    build     every side of every program: a clean build, the same build again into another file (are the
              two the same bytes?), and for three programs a build after a one-line edit. Time, size as
              built, size stripped. For a CigarScript side also how much of it became native code
    inputs    the input files: FASTA files from the C `fasta` (the Rust one has to write the same bytes),
              JSON files from make-json.py
    expect    the expected output of every program at every size: the C and the Rust program have to
              agree byte for byte, or there is no expected output and nothing below runs for it
    check     every side of every program, once, against the expected output: exit 0, the same bytes on
              standard output, nothing on standard error
    floor     the launcher's own share: a program that only exits, timed and counted like any other
    time      rounds: in each, every (program, side, size) pair once, in an order drawn from the seed.
              Wall, user and system time and peak memory of each run, all from `launch` (wait4)
    count     instructions and cycles of one performance core, under `sudo -n perf stat`
    startup   `hello`, many runs of each side
    calls     the system calls one `hello` makes, by `strace -c`
    held      what one `hello` holds as it ends: its own memory, and pages of its file
    tail      100,000 equal small requests: the time between one answer and the next
    simd      packed SIMD arithmetic in each program's own functions (objdump)
    costs     what a loop turn costs in machine instructions, by running two sizes and subtracting; for
              CigarScript with the step budget off and on
    phases    `hashmap` in CigarScript, phase by phase (probes/hashmap-phases.cigar): the instructions of an
              insert, a lookup and a removal, at the small size and at twice it
    all       every part above, in that order

A pair that failed its check is never measured: its rows would be the time of a wrong program.

Every program under test, and every compiler, is started through `limited.sh` (a memory ceiling and a time
limit that end the whole group) and through `launch` (bench/systems/launch.c), which pins it, gives it
exactly the environment listed here, and reports what `wait4` says. Nothing is started any other way.
A CigarScript program gets a scratch home of its own; the real home is never used.
"""
import argparse
import datetime
import hashlib
import json
import os
import random
import re
import shutil
import statistics
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PROGRAMS = os.path.join(HERE, "programs")

# Sizes: the argument each program is run with. `small` is the size every side runs: chosen so that the
# slower of the two CigarScript sides takes one to five seconds on a quiet machine while C's side is still
# millions of instructions. `full` is for the four systems languages, about a second of C. Where the two
# are equal there is one size. For a program that reads a file the size is the argument of what makes the
# file (`fasta N`, `make-json.py RECORDS`). SPEC.md A4 says why each is what it is; `--sizes FILE` puts
# other numbers in (a dry run of the kit at tiny sizes).
SIZES = {
    "hello": {"small": None, "full": None},
    "nbody": {"small": 300000, "full": 5000000},
    "spectral-norm": {"small": 2000, "full": 2000},
    "fannkuch-redux": {"small": 11, "full": 11},
    "mandelbrot": {"small": 4500, "full": 4500},
    "binary-trees": {"small": 16, "full": 17},
    "fasta": {"small": 3000000, "full": 3000000},
    "k-nucleotide": {"small": 500000, "full": 500000, "input": "fasta"},
    "reverse-complement": {"small": 1500000, "full": 5000000, "input": "fasta"},
    "pidigits": {"small": 2000, "full": 2000},
    "regex-redux": {"small": 20000, "full": 200000, "input": "fasta"},
    "json": {"small": 10000, "full": 195000, "input": "json"},
    "hashmap": {"small": 1000000, "full": 1000000},
    "sort": {"small": 10000000, "full": 10000000},
    "ray-tracer": {"small": 360, "full": 2048},
    "tail": {"small": 100000, "full": 100000},
}
# CigarScript programs that do a set's job with the standard library instead of their own code. Each is
# checked against the expected output of the program it stands beside, and is in no ratio with it.
LIBRARY = {"json-lib": "json", "regex-redux-lib": "regex-redux"}
# The programs whose sizes are timed; `tail` has a part of its own and `hello` is the start-up.
TIMED = [p for p in SIZES if p != "tail"]
EDITED = ["hello", "nbody", "json"]

SYSTEMS = ["c", "cpp", "rust", "zig"]
NATIVE = ["c-native", "cpp-native", "rust-native", "zig-native"]
CIG = ["cigar", "cig-untyped"]
ALL_SIDES = SYSTEMS + CIG + NATIVE + ["zig-safe"]
DEFAULT_SIDES = SYSTEMS + CIG + NATIVE
EXT = {"c": ".c", "cpp": ".cpp", "rust": ".rs", "zig": ".zig", "cigar": ".cigar"}

MEMORY = "3G"
BUILD_MEMORY = "6G"
RUN_SECONDS = 240
BUILD_SECONDS = 900
EVENTS = "cpu_core/instructions/u,cpu_core/cycles/u"
WARM_GAPS = 1000
TOP_GAPS = 1000

CRT = {"_start", "_init", "_fini", "deregister_tm_clones", "register_tm_clones", "__do_global_dtors_aux",
       "frame_dummy", "_dl_relocate_static_pie"}
PACKED = re.compile(
    r"^v?(?:(?:add|sub|mul|div|sqrt|max|min|hadd|hsub|addsub|fn?m(?:add|sub)(?:132|213|231))p[sd]"
    r"|p(?:add|sub|mull|mulh|mulu|muld|madd|min|max|abs|avg|sad|sll|srl|sra|cmpeq|cmpgt)[a-z]*)$")
WIDE = re.compile(r"%[yz]mm")


def language(side):
    if side in CIG:
        return "cigar"
    return side.split("-")[0]


def utc():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def power_profile():
    """The machine's own power setting, or "" where Linux has none: it decides how fast a core runs, the
    governor does not say it, and something may change it between two builds or two rounds."""
    return read("/sys/firmware/acpi/platform_profile").strip()


class Kit:
    def __init__(self, a):
        self.a = a
        self.out = os.path.abspath(a.out)
        self.work = os.path.abspath(a.work or os.path.join(self.out, "work"))
        for d in (self.out, self.work, self.dir("bin"), self.dir("inputs"), self.dir("expect"),
                  self.dir("runs"), self.dir("src"), self.dir("homes")):
            os.makedirs(d, exist_ok=True)
        self.rows = open(os.path.join(self.out, "rows.jsonl"), "a", encoding="utf-8")
        self.programs = [p for p in list(SIZES) + list(LIBRARY) if not a.only or p in a.only.split(",")]
        self.sides = a.sides.split(",") if a.sides else list(DEFAULT_SIDES)
        for s in self.sides:
            if s not in ALL_SIDES:
                raise SystemExit("run.py: no side named %s (there are: %s)" % (s, ", ".join(ALL_SIDES)))
        self.limited = a.limited
        self.runtime = os.path.abspath(a.runtime) if a.runtime else None
        self.tools = self.find_tools()
        self.launch = os.path.join(self.dir("bin"), "launch")
        self.floor = os.path.join(self.dir("bin"), "floor")
        self.uid, self.gid = os.getuid(), os.getgid()
        self.failed = self.load_failed()

    def dir(self, *parts):
        return os.path.join(self.work, *parts)

    # ---- rows

    def row(self, part, **fields):
        fields = {"part": part, "at": utc(), **fields}
        self.rows.write(json.dumps(fields, sort_keys=True) + "\n")
        self.rows.flush()
        return fields

    def load_failed(self):
        """The (program, side, size) pairs whose latest check in this folder was not ok."""
        latest = {}
        path = os.path.join(self.out, "rows.jsonl")
        with open(path, encoding="utf-8") as f:
            for line in f:
                r = json.loads(line)
                if r.get("part") == "check":
                    latest[(r["program"], r["side"], r["size"])] = r["status"]
        return {k for k, v in latest.items() if v != "ok"}

    # ---- tools

    def find_tools(self):
        a = self.a
        cig_bin = os.path.abspath(a.cig_bin) if a.cig_bin else None
        tools = {
            "gcc": shutil.which("gcc"), "g++": shutil.which("g++"), "strip": shutil.which("strip"),
            "objdump": shutil.which("objdump"), "perf": shutil.which("perf"),
            "zig": os.path.abspath(a.zig) if a.zig else shutil.which("zig"),
            "rustc": os.path.abspath(a.rustc) if a.rustc else shutil.which("rustc"),
        }
        for name in ("cig", "cigar", "cigcompile"):
            tools[name] = os.path.join(cig_bin, name) if cig_bin else shutil.which(name)
        return tools

    def version(self, tool, *args):
        path = self.tools.get(tool)
        if not path or not os.path.exists(path):
            return None
        env = {"PATH": "/usr/bin:/bin", "HOME": self.home("tools"), "CIG_SEAL_KEY": "file", "NO_COLOR": "1"}
        got = subprocess.run([self.limited, "1G", "60", "--", "env", "-i"] +
                             ["%s=%s" % kv for kv in env.items()] + [path] + list(args),
                             capture_output=True, text=True)
        lines = (got.stdout or got.stderr).strip().splitlines()
        return lines[0] if lines else None

    def conditions(self, parts):
        def sysfile(path):
            try:
                with open(path) as f:
                    return f.read().strip()
            except OSError:
                return None
        cpu = None
        for line in read("/proc/cpuinfo").splitlines():
            if line.startswith("model name"):
                cpu = line.split(":", 1)[1].strip()
                break
        temp = None
        for zone in sorted(os.listdir("/sys/class/thermal")) if os.path.isdir("/sys/class/thermal") else []:
            if sysfile("/sys/class/thermal/%s/type" % zone) == "x86_pkg_temp":
                raw = sysfile("/sys/class/thermal/%s/temp" % zone)
                temp = int(raw) // 1000 if raw else None
        versions = {
            "gcc": self.version("gcc", "--version"), "g++": self.version("g++", "--version"),
            "rustc": self.version("rustc", "--version"), "zig": self.version("zig", "version"),
            "cig": self.version("cig", "--version"), "cigar": self.version("cigar", "--version"),
            "cigcompile": self.version("cigcompile", "--version"), "perf": self.version("perf", "--version"),
            "objdump": self.version("objdump", "--version"), "python": sys.version.split()[0],
        }
        hashes = {name: sha256_file(self.tools[name]) for name in ("cig", "cigar", "cigcompile")
                  if self.tools.get(name) and os.path.exists(self.tools[name])}
        self.row("conditions", parts=parts, cpu=cpu, cores=os.cpu_count(), kernel=os.uname().release,
                 performance_cpus=sysfile("/sys/devices/cpu_core/cpus"),
                 governor=sysfile("/sys/devices/system/cpu/cpu%d/cpufreq/scaling_governor" % self.a.cpu),
                 no_turbo=sysfile("/sys/devices/system/cpu/intel_pstate/no_turbo"),
                 load_average=sysfile("/proc/loadavg"), temp_c=temp, pinned_cpu=self.a.cpu,
                 reader_cpu=self.a.reader_cpu, rounds=self.a.rounds, seed=self.a.seed, versions=versions,
                 sha256=hashes, flags={s: " ".join(self.flags(s)) for s in ALL_SIDES},
                 sizes=SIZES, harness_sha256=sha256_file(os.path.abspath(__file__)))

    # ---- starting things

    def home(self, name):
        """A scratch home, made once, private: cig refuses a keys folder others can write."""
        path = self.dir("homes", name)
        if not os.path.isdir(path):
            os.makedirs(path, mode=0o700)
            os.chmod(path, 0o700)
        return path

    def cig_env(self, name):
        h = self.home(name)
        return {"HOME": h, "CIGSCRIPT_HOME": h + "/.cigscript", "CIGO_HOME": h + "/.cig-orchestrator",
                "XDG_CONFIG_HOME": h + "/.config", "XDG_DATA_HOME": h + "/.local/share",
                "XDG_CACHE_HOME": h + "/.cache", "XDG_STATE_HOME": h + "/.local/state",
                "CIG_SEAL_KEY": "file", "CIG_REPORTS": "never", "CIG_DOCTOR": "0", "NO_COLOR": "1"}

    def start(self, command, env, *, memory=MEMORY, seconds=RUN_SECONDS, cpu=None, count=1, perf=False,
              gaps=None, stdin=None, held=False, tag="run"):
        """One program through limited.sh and launch. Returns (reports, stdout path, stderr text, counts)."""
        base = self.dir("runs", tag)
        out, err, report, perf_out = base + ".out", base + ".err", base + ".report", base + ".perf"
        for path in (out, err, report, perf_out):
            if os.path.lexists(path):
                os.remove(path)
        launch = [self.launch]
        if cpu is not None:
            launch += ["-c", str(cpu)]
        if stdin:
            launch += ["-i", stdin]
        launch += ["-o", out, "-e", err]
        for k, v in env.items():
            launch += ["-E", "%s=%s" % (k, v)]
        if perf:
            launch += ["-x", "-u", str(self.uid), "-g", str(self.gid)]
        else:
            launch += ["-n", str(count), "-r", report]
        if gaps:
            launch += ["-T", gaps, "-C", str(self.a.reader_cpu)]
        if held:
            launch += ["-m"]
        full = [self.limited, memory, str(seconds), "--"]
        if perf:
            full += ["sudo", "-n", "taskset", "-c", str(cpu), self.tools["perf"], "stat", "-x,", "-e", EVENTS,
                     "-o", perf_out, "--"]
        got = subprocess.run(full + launch + ["--"] + command, capture_output=True, text=True)
        reports = []
        for line in read(report).splitlines():
            f = line.split("\t")
            reports.append({"wall_ns": int(f[0]), "user_us": int(f[1]), "sys_us": int(f[2]),
                            "peak_kb": int(f[3]), "minor_faults": int(f[4]), "major_faults": int(f[5]),
                            "status": int(f[6]),
                            **({"anon_kb": int(f[7]), "file_kb": int(f[8])} if len(f) > 8 else {})})
        counts = {}
        for line in read(perf_out).splitlines():
            f = line.split(",")
            if len(f) > 4 and f[0].isdigit():
                counts[f[2].split("/")[1]] = int(f[0])
                counts["counted_percent"] = min(counts.get("counted_percent", 100.0), float(f[4] or 0))
        if perf:
            counts["exit"] = got.returncode
        if os.path.lexists(perf_out):
            os.remove(perf_out)
        return reports, out, read(err) + got.stderr, counts

    # ---- building

    def flags(self, side):
        cpu = "native" if side.endswith("-native") else None
        lang = language(side)
        if lang == "c":
            return ["-std=c17", "-O3", "-march=%s" % (cpu or "x86-64"), "-flto", "-ffp-contract=off"]
        if lang == "cpp":
            return ["-std=c++20", "-O3", "-march=%s" % (cpu or "x86-64"), "-flto", "-ffp-contract=off"]
        if lang == "rust":
            return ["--edition", "2021", "-C", "opt-level=3", "-C", "target-cpu=%s" % (cpu or "x86-64"),
                    "-C", "lto=fat", "-C", "codegen-units=1", "-C", "panic=abort"]
        if lang == "zig":
            return ["-OReleaseSafe" if side == "zig-safe" else "-OReleaseFast",
                    "-mcpu=%s" % (cpu or "x86_64")]
        return ["build", "--json"] + (["--runtime", "CIG"] if self.runtime else [])

    def exists(self, program, side):
        if program in LIBRARY:
            return side == "cigar"
        return True

    def source(self, program, side, edited=False):
        """The file a side is built from: the program's own, or for an edit build a copy with one line more."""
        lang = language(side)
        src = os.path.join(PROGRAMS, program + EXT[lang])
        folder = self.dir("src", side + ("-edit" if edited else ""))
        os.makedirs(folder, exist_ok=True)
        if side == "cig-untyped":
            made = os.path.join(folder, program + ".cigar")
            got = subprocess.run([sys.executable, os.path.join(HERE, "untype.py"), src, made],
                                 capture_output=True, text=True)
            if got.returncode != 0:
                raise SystemExit(got.stderr)
            src = made
        if edited:
            copy = os.path.join(folder, program + EXT[lang])
            with open(src, encoding="utf-8") as f:
                text = f.read()
            with open(copy, "w", encoding="utf-8") as f:
                f.write(text + ("# one line more\n" if lang == "cigar" else "// one line more\n"))
            src = copy
        return src

    def build_command(self, program, side, src, exe):
        lang = language(side)
        t = self.tools
        if lang == "c":
            return [t["gcc"]] + self.flags(side) + ["-o", exe, src, "-lm"], {"PATH": "/usr/bin:/bin"}
        if lang == "cpp":
            return [t["g++"]] + self.flags(side) + ["-o", exe, src], {"PATH": "/usr/bin:/bin"}
        if lang == "rust":
            return ([t["rustc"]] + self.flags(side) + ["--crate-name", program.replace("-", "_"), "-o", exe, src],
                    {"PATH": "/usr/bin:/bin"})
        if lang == "zig":
            return ([t["zig"], "build-exe"] + self.flags(side) +
                    ["--cache-dir", self.dir("zig-cache", side, program), "--global-cache-dir",
                     self.dir("zig-global"), "-femit-bin=" + exe, src],
                    {"PATH": "/usr/bin:/bin", "HOME": self.home("zig")})
        env = self.cig_env("build")
        env["PATH"] = os.path.dirname(t["cigcompile"]) + ":/usr/bin:/bin"
        named = ["--runtime", self.runtime] if self.runtime else []
        return [t["cigcompile"], "build", "--json"] + named + [src, "-o", exe], env

    def exe(self, program, side, kind="clean"):
        folder = self.dir("bin", side if kind == "clean" else side + "-" + kind)
        os.makedirs(folder, exist_ok=True)
        return os.path.join(folder, program)

    def build_one(self, program, side, kind):
        src = self.source(program, side, edited=(kind == "edit"))
        exe = self.exe(program, side, kind)
        lang = language(side)
        if lang == "zig" and kind in ("clean", "again"):
            shutil.rmtree(self.dir("zig-cache", side, program), ignore_errors=True)
        if os.path.lexists(exe):
            os.remove(exe)
        command, env = self.build_command(program, side, src, exe)
        profile = power_profile()
        reports, out, err, _ = self.start(command, env, memory=BUILD_MEMORY, seconds=BUILD_SECONDS,
                                          tag="build-%s-%s-%s" % (program, side, kind))
        ok = bool(reports) and reports[0]["status"] == 0 and os.path.exists(exe)
        fields = {"program": program, "side": side, "kind": kind, "status": "ok" if ok else "failed",
                  **({"profile": profile} if profile else {})}
        if reports:
            fields.update({k: reports[0][k] for k in ("wall_ns", "user_us", "sys_us", "peak_kb")})
        if not ok:
            fields["why"] = (err or read(out))[-600:]
            self.row("build", **fields)
            return False
        fields["bytes"] = os.path.getsize(exe)
        fields["sha256"] = sha256_file(exe)
        if lang == "cigar":
            # A CigarScript program is cig's runtime with the program after it: `strip` would cut the
            # program off. Its size is the size as built.
            fields["stripped_bytes"] = None
            for line in read(out).splitlines():
                if line.startswith("{"):
                    made = json.loads(line)
                    native = made.get("native") or {}
                    held = (made.get("runtime") or {}).get("path")
                    fields.update(target=made.get("target"), needs=made.get("needs"),
                                  runtime_bytes=os.path.getsize(held) if held and os.path.exists(held) else None,
                                  native_guessed=native.get("guessed"))
                    fields.update(stage=made.get("stage"), backend=made.get("backend"),
                                  native_compiled=native.get("compiled"), native_left=native.get("left"),
                                  native_top=native.get("top"), native_bytes=native.get("bytes"),
                                  native_bodies=native.get("bodies"), native_entries=native.get("typed"),
                                  native_why=(native.get("why") or [])[:12])
        else:
            stripped = exe + ".stripped"
            shutil.copyfile(exe, stripped)
            subprocess.run([self.tools["strip"], "--strip-all", stripped], check=True)
            fields["stripped_bytes"] = os.path.getsize(stripped)
            os.remove(stripped)
        if lang == "cigar" and kind == "clean" and fields.get("stage") == "b":
            fields["native_note"] = self.why_no_native(program, side, src)
        self.row("build", **fields)
        return True

    def why_no_native(self, program, side, src):
        """What cigcompile says when it is asked for native code and gives none: one more build, not timed."""
        spare = self.exe(program, side, "note")
        command, env = self.build_command(program, side, src, spare)
        command.insert(3, "--stage")
        command.insert(4, "c")
        _, out, _, _ = self.start(command, env, memory=BUILD_MEMORY, seconds=BUILD_SECONDS,
                                  tag="build-%s-%s-note" % (program, side))
        note = None
        for line in read(out).splitlines():
            if line.startswith("{"):
                for said in json.loads(line).get("warnings") or []:
                    if said.startswith("note: "):
                        # the note names the file by the path it was given: a row holds the program's name
                        note = said[6:].replace(src, program + ".cigar")
        if os.path.lexists(spare):
            os.remove(spare)
        return note

    def build_helpers(self):
        for name, extra in (("launch", ["-O2", "-static"]), ("floor", ["-O2", "-static", "-nostdlib"])):
            subprocess.run([self.tools["gcc"], "-std=gnu17"] + extra +
                           ["-o", os.path.join(self.dir("bin"), name), os.path.join(HERE, name + ".c")], check=True)

    def part_build(self):
        timed_sides = [s for s in self.sides if s in SYSTEMS + CIG]
        if any(language(s) == "zig" for s in self.sides):
            # zig builds its own runtime pieces into its global cache the first time it is used in a
            # mode; that is not this program's build, so it happens here, before anything is timed
            for side in [s for s in self.sides if language(s) == "zig"]:
                warm = os.path.join(self.dir("bin"), "warm-" + side)
                command, env = self.build_command("hello", side, self.source("hello", side), warm)
                self.start(command, env, memory=BUILD_MEMORY, seconds=BUILD_SECONDS, tag="build-warm")
                if os.path.exists(warm):
                    os.remove(warm)
        # Everything once, and then everything again: a disk that is busy for a second would slow both
        # builds of a program made one after the other, and the quicker of them would hide nothing.
        failed = set()
        for program in self.programs:
            for side in self.sides:
                if not self.exists(program, side):
                    continue
                if not self.build_one(program, side, "clean"):
                    print("build failed: %s %s" % (program, side), flush=True)
                    failed.add((program, side))
                elif side in timed_sides and program in EDITED:
                    self.build_one(program, side, "edit")
            print("built %s" % program, flush=True)
        for program in self.programs:
            for side in timed_sides:
                if self.exists(program, side) and (program, side) not in failed:
                    self.build_one(program, side, "again")
        print("built again", flush=True)

    # ---- inputs and expected outputs

    def sizes_of(self, program):
        base = LIBRARY.get(program, program)
        s = SIZES[base]
        return ["small"] if s["small"] == s["full"] else ["small", "full"]

    def argument(self, program, size):
        base = LIBRARY.get(program, program)
        s = SIZES[base]
        n = s[size]
        if "input" in s:
            return os.path.join(self.dir("inputs"), "%s-%d.%s" % (s["input"], n, "json" if s["input"] == "json" else "txt"))
        return None if n is None else str(n)

    def run_args(self, program, side, size):
        arg = self.argument(program, size)
        exe = self.exe(program, side)
        if language(side) == "cigar":
            return [exe, "--max-steps", "0"] + (["--", arg] if arg is not None else [])
        return [exe] + ([arg] if arg is not None else [])

    def run_env(self, program, side):
        return self.cig_env("%s-%s" % (program, side)) if language(side) == "cigar" else {}

    def part_inputs(self):
        wanted = {}
        for program in self.programs:
            s = SIZES[LIBRARY.get(program, program)]
            if "input" in s:
                for size in ("small", "full"):
                    wanted[(s["input"], s[size])] = True
        for kind, n in sorted(wanted):
            if kind == "json":
                path = os.path.join(self.dir("inputs"), "json-%d.json" % n)
                subprocess.run([sys.executable, os.path.join(HERE, "make-json.py"), str(n), path], check=True)
                self.row("input", kind=kind, n=n, bytes=os.path.getsize(path), sha256=sha256_file(path), status="ok")
                continue
            path = os.path.join(self.dir("inputs"), "fasta-%d.txt" % n)
            made = {}
            for side in ("c", "rust"):
                exe = self.exe("fasta", side)
                if not os.path.isfile(exe):
                    raise SystemExit("run.py: fasta %d: %s is not built; a program that reads a FASTA file needs "
                                     "`fasta` built too (name it in --only)" % (n, exe))
                reports, out, err, _ = self.start([exe, str(n)], {}, tag="input-%s" % side)
                # Two programs that both wrote nothing agree as well: an input is a run that ended 0 and has bytes.
                if not reports or reports[0]["status"] != 0 or os.path.getsize(out) == 0:
                    raise SystemExit("run.py: fasta %d: the %s program did not write the file (%s)"
                                     % (n, side, err.strip()[:200] or "no output"))
                made[side] = sha256_file(out)
                if side == "c":
                    shutil.copyfile(out, path)
            ok = made["c"] == made["rust"]
            self.row("input", kind=kind, n=n, bytes=os.path.getsize(path), sha256=made["c"],
                     status="ok" if ok else "the C and the Rust fasta disagree")
            if not ok:
                raise SystemExit("run.py: fasta %d: the C and the Rust program write different files" % n)
        print("inputs made", flush=True)

    def expected(self, program, size):
        return os.path.join(self.dir("expect"), "%s-%s.out" % (LIBRARY.get(program, program), size))

    def part_expect(self):
        for program in self.programs:
            if program in LIBRARY:
                continue
            for size in self.sizes_of(program):
                seen = {}
                for side in ("c", "rust"):
                    reports, out, err, _ = self.start(self.run_args(program, side, size), {},
                                                      tag="expect-%s-%s" % (program, side))
                    if not reports or reports[0]["status"] != 0 or err:
                        seen[side] = "failed"
                        continue
                    seen[side] = sha256_file(out)
                    if side == "c":
                        shutil.copyfile(out, self.expected(program, size))
                ok = seen["c"] == seen["rust"] and seen["c"] != "failed"
                why = None
                if ok and program == "json" and seen["c"] != sha256_file(self.argument(program, size)):
                    ok, why = False, "the output is not the input file"
                if not ok:
                    if os.path.exists(self.expected(program, size)):
                        os.remove(self.expected(program, size))
                    why = why or "the C and the Rust program disagree, or one failed"
                self.row("expect", program=program, size=size, argument=SIZES[program][size],
                         sha256=seen["c"] if ok else None, status="ok" if ok else why,
                         bytes=os.path.getsize(self.expected(program, size)) if ok else None)
                if not ok:
                    print("NO EXPECTED OUTPUT: %s %s: %s" % (program, size, why), flush=True)
        print("expected outputs made", flush=True)

    def pairs(self, programs=None, sizes=("small", "full")):
        """Every (program, side, size) that exists: every side at `small`, the systems sides at `full` too."""
        out = []
        for program in programs or self.programs:
            for side in self.sides:
                if not self.exists(program, side) or not os.path.exists(self.exe(program, side)):
                    continue
                for size in self.sizes_of(program):
                    if size not in sizes:
                        continue
                    if size == "small" and side in NATIVE + ["zig-safe"] and len(self.sizes_of(program)) > 1:
                        continue
                    if size == "full" and language(side) == "cigar":
                        continue
                    out.append((program, side, size))
        return out

    def verdict(self, program, size, reports, out, err):
        if not reports:
            return "failed", "it did not run to its end (the memory ceiling or the time limit)"
        if reports[0]["status"] != 0:
            return "failed", "exit %d: %s" % (reports[0]["status"], err[-300:])
        if not os.path.exists(self.expected(program, size)):
            return "failed", "no expected output"
        if sha256_file(out) != sha256_file(self.expected(program, size)):
            return "WRONG", "its output is not the expected one"
        if err:
            return "WRONG", "it wrote to standard error: %s" % err[-300:]
        return "ok", None

    def part_check(self):
        bad = 0
        for program, side, size in self.pairs():
            reports, out, err, _ = self.start(self.run_args(program, side, size), self.run_env(program, side),
                                              tag="check-%s-%s" % (program, side))
            status, why = self.verdict(program, size, reports, out, err)
            fields = {"program": program, "side": side, "size": size, "status": status}
            if why:
                fields["why"] = why
            if reports:
                fields["wall_ns"] = reports[0]["wall_ns"]
            self.row("check", **fields)
            if status == "ok":
                self.failed.discard((program, side, size))
            else:
                self.failed.add((program, side, size))
                bad += 1
                print("%s: %s %s %s: %s" % (status, program, side, size, why), flush=True)
        print("checked: %d not ok" % bad, flush=True)

    def measured(self, programs=None, sizes=("small", "full")):
        return [p for p in self.pairs(programs, sizes) if p not in self.failed]

    # ---- measuring

    def part_floor(self):
        reports, _, _, _ = self.start([self.floor], {}, cpu=self.a.cpu, count=self.a.runs, tag="floor")
        for i, r in enumerate(reports, 1):
            self.row("floor", run=i, **{k: r[k] for k in ("wall_ns", "user_us", "sys_us", "peak_kb")})
        for i in range(1, 4):
            _, _, _, counts = self.start([self.floor], {}, cpu=self.a.cpu, perf=True, tag="floor-count")
            self.row("floor-count", run=i, **counts)

    def part_time(self):
        pairs = self.measured([p for p in self.programs if LIBRARY.get(p, p) in TIMED])
        rng = random.Random(self.a.seed)
        for rnd in range(1, self.a.rounds + 1):
            order = list(pairs)
            rng.shuffle(order)
            load = read("/proc/loadavg").split()[0]
            profile = power_profile()
            for program, side, size in order:
                reports, out, err, _ = self.start(self.run_args(program, side, size), self.run_env(program, side),
                                                  cpu=self.a.cpu, tag="time")
                status, why = self.verdict(program, size, reports, out, err)
                fields = {"program": program, "side": side, "size": size, "round": rnd, "status": status,
                          "load": float(load), **({"profile": profile} if profile else {})}
                if reports:
                    fields.update({k: reports[0][k] for k in ("wall_ns", "user_us", "sys_us", "peak_kb",
                                                              "minor_faults", "major_faults")})
                self.row("time", **fields)
            print("round %d of %d done (load %s)" % (rnd, self.a.rounds, load), flush=True)

    def part_count(self):
        for program, side, size in self.measured([p for p in self.programs if LIBRARY.get(p, p) in TIMED]):
            for run in range(1, self.a.count_runs + 1):
                _, out, err, counts = self.start(self.run_args(program, side, size), self.run_env(program, side),
                                                 cpu=self.a.cpu, perf=True, tag="count")
                ok = os.path.exists(self.expected(program, size)) and os.path.exists(out) and \
                    sha256_file(out) == sha256_file(self.expected(program, size))
                self.row("count", program=program, side=side, size=size, run=run,
                         status="ok" if ok and counts.get("exit") == 0 and counts.get("instructions") else "failed",
                         **counts)
        print("counted", flush=True)

    def part_startup(self):
        for program, side, size in self.measured(["hello"], sizes=("small",)):
            reports, out, err, _ = self.start(self.run_args(program, side, size), self.run_env(program, side),
                                              cpu=self.a.cpu, count=self.a.runs, tag="startup")
            for i, r in enumerate(reports, 1):
                self.row("startup", side=side, run=i, status="ok" if r["status"] == 0 else "failed",
                         **{k: r[k] for k in ("wall_ns", "user_us", "sys_us", "peak_kb")})
        print("start-up timed", flush=True)

    def part_calls(self):
        """The system calls one `hello` makes, counted by strace: what a start asks of the kernel."""
        strace = shutil.which("strace")
        if not strace:
            print("no strace: the calls part is left out", flush=True)
            return
        for program, side, size in self.measured(["hello"], sizes=("small",)):
            table = self.dir("runs", "calls.table")
            command = [strace, "-f", "-c", "-o", table] + self.run_args(program, side, size)
            reports, out, err, _ = self.start(command, self.run_env(program, side), tag="calls")
            calls = failed = opens = None
            for line in read(table).splitlines():
                f = line.split()
                if len(f) >= 4 and f[-1] == "total":
                    calls = int(f[3])
                    failed = int(f[4]) if len(f) > 5 else 0
                elif len(f) >= 5 and f[-1] in ("open", "openat"):
                    opens = (opens or 0) + int(f[3])
            ok = bool(reports) and reports[0]["status"] == 0 and calls is not None
            self.row("calls", side=side, status="ok" if ok else "failed", calls=calls, failed=failed, opens=opens or 0)
        print("system calls counted", flush=True)

    def part_held(self):
        """What `hello` holds as it ends: its own memory, and pages of files, which are its own file's."""
        for program, side, size in self.measured(["hello"], sizes=("small",)):
            reports, out, err, _ = self.start(self.run_args(program, side, size), self.run_env(program, side),
                                              cpu=self.a.cpu, held=True, tag="held")
            status, why = self.verdict(program, size, reports, out, err)
            fields = {k: reports[0].get(k) for k in ("anon_kb", "file_kb")} if reports else {}
            if status == "ok" and min((v if v is not None else -1) for v in fields.values()) < 0:
                status, why = "failed", "/proc said nothing at its exit"
            self.row("held", side=side, status=status, **fields, **({"why": why} if status != "ok" else {}))
        print("what hello holds read", flush=True)

    def part_tail(self):
        n = self.a.requests
        for side in self.sides:
            exe = self.exe("tail", side)
            if not os.path.exists(exe) or ("tail", side, "small") in self.failed:
                continue
            command = [exe, "--max-steps", "0", "--", str(n)] if language(side) == "cigar" else [exe, str(n)]
            want = "small" if n == SIZES["tail"]["small"] else None
            gaps_path = self.dir("runs", "tail-%s.gaps" % side)
            reports, out, err, _ = self.start(command, self.run_env("tail", side), cpu=self.a.cpu, gaps=gaps_path,
                                              seconds=600, tag="tail")
            gaps = [int(x) for x in read(gaps_path).split()]
            ok = bool(reports) and reports[0]["status"] == 0 and not err and len(gaps) == int(command[-1])
            if ok and want and os.path.exists(self.expected("tail", want)):
                ok = sha256_file(out) == sha256_file(self.expected("tail", want))
            steady = sorted(gaps[WARM_GAPS:])
            fields = {"side": side, "requests": int(command[-1]), "status": "ok" if ok and steady else "failed"}
            if steady:
                fields.update(count=len(steady), median_ns=statistics.median(steady),
                              mean_ns=statistics.fmean(steady), batched=sum(1 for g in steady if g == 0),
                              first_ns=gaps[0], top=steady[-TOP_GAPS:][::-1])
            self.row("tail", **fields)
            if os.path.exists(gaps_path):
                os.remove(gaps_path)
        print("tail timed", flush=True)

    def own_function(self, name, program, side):
        lang = language(side)
        if lang in ("c", "cpp"):
            return name not in CRT and not name.startswith("__libc") and "@plt" not in name
        if lang == "rust":
            return (program.replace("-", "_") + "::") in name
        if lang == "zig":
            return name.startswith(program + ".") or name.startswith(program.replace("-", "_") + ".")
        return False

    def part_simd(self):
        for program in self.programs:
            for side in self.sides:
                exe = self.exe(program, side)
                if not os.path.exists(exe) or language(side) == "cigar":
                    continue
                got = subprocess.run([self.tools["objdump"], "-d", "-C", "--no-show-raw-insn", "-j", ".text", exe],
                                     capture_output=True, text=True)
                functions = packed = wide = total = 0
                own = False
                for line in got.stdout.splitlines():
                    head = re.match(r"^[0-9a-f]+ <(.*)>:$", line)
                    if head:
                        own = self.own_function(head.group(1), program, side)
                        functions += own
                        continue
                    f = line.split("\t")
                    if not own or len(f) < 2 or not f[1].strip():
                        continue
                    words = f[1].split(None, 1)
                    total += 1
                    if PACKED.match(words[0]):
                        packed += 1
                        wide += bool(len(words) > 1 and WIDE.search(words[1]))
                self.row("simd", program=program, side=side, functions=int(functions), instructions=total,
                         packed=packed, wide=wide)
        print("SIMD counted", flush=True)

    def part_costs(self):
        """Machine instructions a loop turn, by two sizes and a subtraction, so that the start drops out."""
        loops = {
            "nbody": {"sizes": (20000, 40000), "turns": lambda n: 10 * n,
                      "turn": "one pair of bodies in `advance` (ten a step)"},
            "spectral-norm": {"sizes": (100, 200), "turns": lambda n: 40 * n * n,
                              "turn": "one item of an inner product (4 products a round, 10 rounds, N by N)"},
            "mandelbrot": {"sizes": (200, 400), "turns": mandelbrot_turns,
                           "turn": "one turn of z = z*z + c"},
        }
        budgets = {"off": "0", "on": "1000000000000"}
        for program, loop in loops.items():
            if program not in self.programs:
                continue
            small, large = loop["sizes"]
            turns = loop["turns"](large) - loop["turns"](small)
            for side in self.sides:
                exe = self.exe(program, side)
                if not os.path.exists(exe) or (program, side, "small") in self.failed:
                    continue
                for budget, steps in (budgets.items() if language(side) == "cigar" else [(None, None)]):
                    seen = {}
                    for n in (small, large):
                        command = [exe, "--max-steps", steps, "--", str(n)] if steps else [exe, str(n)]
                        _, out, err, counts = self.start(command, self.run_env(program, side), cpu=self.a.cpu,
                                                         perf=True, tag="costs")
                        seen[n] = counts
                    if not all(seen[n].get("instructions") for n in (small, large)):
                        self.row("costs", program=program, side=side, budget=budget, status="failed")
                        continue
                    self.row("costs", program=program, side=side, budget=budget, status="ok", turn=loop["turn"],
                             small=small, large=large, turns=turns, turns_small=loop["turns"](small),
                             instructions_small=seen[small]["instructions"],
                             instructions_large=seen[large]["instructions"],
                             cycles_small=seen[small]["cycles"], cycles_large=seen[large]["cycles"])
        print("costs counted", flush=True)

    def part_phases(self):
        """hashmap's inserts, lookups and removals apart, for the CigarScript sides."""
        probe = os.path.join(HERE, "probes", "hashmap-phases.cigar")
        if "hashmap" not in self.programs:
            return
        base = SIZES["hashmap"]["small"]
        for side in [s for s in self.sides if s in CIG]:
            src = probe
            if side == "cig-untyped":
                folder = self.dir("src", side)
                os.makedirs(folder, exist_ok=True)
                src = os.path.join(folder, "hashmap-phases.cigar")
                subprocess.run([sys.executable, os.path.join(HERE, "untype.py"), probe, src], check=True)
            exe = self.exe("hashmap-phases", side)
            if os.path.lexists(exe):
                os.remove(exe)
            command, env = self.build_command("hashmap-phases", side, src, exe)
            self.start(command, env, memory=BUILD_MEMORY, seconds=BUILD_SECONDS, tag="build-phases")
            if not os.path.exists(exe):
                self.row("phases", side=side, status="failed", why="the probe did not build")
                continue
            for n in (base, 2 * base):
                seen = {}
                said = None
                for phases in (1, 2, 3):
                    _, out, err, counts = self.start([exe, "--max-steps", "0", "--", str(n), str(phases)],
                                                     self.run_env("hashmap-phases", side), cpu=self.a.cpu, perf=True,
                                                     seconds=600, tag="phases")
                    seen[phases] = counts
                    said = read(out).split()
                # every key is new (the generator has a full period), so the answer is known without a second program
                right = said == [str(n // 2), str(n * (n - 1) // 2), "0"]
                ok = right and all(seen[p].get("instructions") for p in (1, 2, 3))
                fields = {"side": side, "n": n, "status": "ok" if ok else "failed"}
                if ok:
                    for p in (1, 2, 3):
                        fields["instructions_%d" % p] = seen[p]["instructions"]
                        fields["cycles_%d" % p] = seen[p]["cycles"]
                self.row("phases", **fields)
        print("phases counted", flush=True)

    def close(self):
        self.rows.close()
        shutil.rmtree(self.dir("homes"), ignore_errors=True)
        shutil.rmtree(self.dir("runs"), ignore_errors=True)


def mandelbrot_turns(n):
    """How many times mandelbrot N goes round its inner loop: the same arithmetic, counted here."""
    turns = 0
    for y in range(n):
        ci = 2.0 * y / n - 1.0
        for x in range(n):
            cr = 2.0 * x / n - 1.5
            zr = zi = 0.0
            for _ in range(50):
                tr = zr * zr - zi * zi + cr
                zi = 2.0 * zr * zi + ci
                zr = tr
                turns += 1
                if zr * zr + zi * zi > 4.0:
                    break
    return turns


PARTS = ["tools", "build", "inputs", "expect", "check", "floor", "time", "count", "startup", "calls", "held", "tail", "simd",
         "costs", "phases"]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("parts", nargs="+", metavar="PART", help="one or more of: %s, or all" % ", ".join(PARTS))
    ap.add_argument("--out", required=True, help="where rows.jsonl goes (appended to)")
    ap.add_argument("--work", help="builds, inputs and scratch homes (default OUT/work)")
    ap.add_argument("--only", help="these programs only, comma-separated")
    ap.add_argument("--sides", help="these sides only, comma-separated (default: all but zig-safe)")
    ap.add_argument("--rounds", type=int, default=7)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--cpu", type=int, default=2, help="the performance core every measured program is pinned to")
    ap.add_argument("--reader-cpu", type=int, default=3, help="the core the tail's reader spins on")
    ap.add_argument("--runs", type=int, default=200, help="runs of hello for the start-up")
    ap.add_argument("--requests", type=int, default=SIZES["tail"]["full"], help="requests of the tail")
    ap.add_argument("--count-runs", type=int, default=2, help="counted runs of each pair; the smallest count is used")
    ap.add_argument("--sizes", help="a JSON file of sizes that stand in for this file's ({program: {small, full}}): for a dry run")
    ap.add_argument("--cig-bin", help="the folder with cig, cigar and cigcompile (default: PATH)")
    ap.add_argument("--zig", help="the zig to use (default: PATH)")
    ap.add_argument("--rustc", help="the rustc to use: the real binary, not rustup's proxy (default: PATH)")
    ap.add_argument("--runtime", help="the cig a CigarScript program runs on, for a cigcompile whose cig is not released (default: the one it pins)")
    ap.add_argument("--limited", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "limited.sh"))
    a = ap.parse_args()
    parts = PARTS if a.parts == ["all"] else a.parts
    for part in parts:
        if part not in PARTS:
            raise SystemExit("run.py: no part named %s (there are: %s, all)" % (part, ", ".join(PARTS)))
    if a.sizes:
        with open(a.sizes, encoding="utf-8") as f:
            for program, both in json.load(f).items():
                if program not in SIZES:
                    raise SystemExit("run.py: --sizes names a program the set does not have: %s" % program)
                SIZES[program].update(both)
    kit = Kit(a)
    try:
        kit.build_helpers()
        kit.conditions(parts)
        for part in parts:
            if part != "tools":
                getattr(kit, "part_" + part)()
    finally:
        kit.close()


if __name__ == "__main__":
    main()
