<!-- SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script) -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Systems speed: CigarScript beside Rust, C, C++ and Zig, first run

The same sixteen programs in CigarScript, Rust, C, C++ and Zig, on one machine, every output checked, every metric of otmof-ops/cigar-script#49 that could be measured, measured. This is the **first column**: CigarScript as it compiles today, before declared types reach the back end. It is meant to be run again when they have.

Every number below is made by a named part of `bench/systems/run.py` from the rows in `bench/systems/results/before/rows.jsonl`, and `bench/systems/check.py` recomputes each of them and this whole page. `bench/systems/SPEC.md` says what is compared, why it is fair, and how each number is defined. A metric where CigarScript loses stays in its table, with what it comes from.

## What to take from it

- **Every output is right.** Every side of every program printed the expected bytes, and the expected bytes are what the C and the Rust program agree on.
- **CigarScript with its types written is {{geomean.instructions.cigar.c.small}} times C's instructions** (geometric mean of {{n.instructions.cigar.c.small}} programs; {{geomean.instructions.cigar.rust.small}} times Rust's). **With the types taken off it is {{geomean.instructions.cig-untyped.c.small}} times.** The written types themselves cost a factor of {{geomean.instructions.cigar.cig-untyped.small}}: today a typed place is checked while the program runs, by code written in CigScript, at every call and every annotated declaration. That is the largest single thing in this run, and it is the thing declared types in the back end remove.
- **The rest of the gap is that most of a program is not native code yet.** A function that takes a list or a record is never native as a whole: at most its loops are, and what a loop does with a list or a record it hands back to the interpreter (the `native` table).
- **Memory, start-up and size are the runtime's:** a CigarScript program is cig's whole runtime with the program after it.
- **Build time is where it already stands beside them,** and two builds are the same bytes.
- **This machine was busy while it ran** (load average {{load.min}} to {{load.max}} during the rounds, on {{machine.cores}} cores). Wall times, spreads, start-up and the tail carry that; instruction counts do not, which is why every ratio is given both ways and the means above are of instructions. The times want a quiet machine before anyone quotes them.

## Conditions

{{table:conditions}}

**Which build made the CigarScript numbers, on every table of this page:** `cigcompile` and `cigar` of the hashes above, built with the fast profile (no link-time optimization) from the integration trees of 2026-12-25; the runtime inside every CigarScript program is the `cig` of the hash above, a release build of the same trees (static, with its symbols), not a release asset. A released cigcompile and runtime will give other sizes and start-up times, and somewhat other run times.

The four systems languages are held to plain x86-64, because that is what cigcompile's code uses. The `native` columns (`-march=native` and its like) are apart and are never set against CigarScript.

## The sizes

Each program has two sizes. Every side runs `small`: it is chosen so that today's typed CigarScript program ends within about 20 seconds. The systems languages also run `full`. For a program that reads a file, the size is the argument of what makes the file (`fasta N`, or JSON records).

{{table:sizes}}

At `small` a systems-language program often ends within a few milliseconds, which is near what it costs to start any process here ({{floor.wall}} us for a program that only exits). A ratio of wall times at `small` is therefore pulled toward 1; the ratio of instructions has no such floor.

## Run time, every side, at the small size

Wall time, median of the rounds, milliseconds.

{{table:wall-small}}

The 10th to 90th percentile of the same rounds:

{{table:spread-small}}

Instructions in user mode, millions, on one performance core (the launcher's {{floor.instructions}} taken off):

{{table:instructions-small}}

**CigarScript, types written, over each other side.** Each cell is wall time / instructions.

{{table:ratio-small}}

**CigarScript with its types taken off, over each systems language.**

{{table:ratio-untyped}}

### Where it comes from

1. **A typed place is checked while the program runs.** The last column of the first ratio table is this and nothing else: the two sides are one file, with and without its written types. The lowering turns every typed parameter, every result and every annotated `stick` and `roll` into a call of `_cg_fits`, a CigScript function that takes a description of the type and looks at the value; a `List<T>` is read item by item, at every call. `regex-redux` passes its text to the matcher as a `List<Text>`, as a program should, and so every try at a match reads the whole text: that program is quadratic today, and its small size is small for that reason. Nothing here is slow in the machine sense; the work should not exist. It goes when a check stands only where an `Any` meets a declared type.
2. **Most of a program is bytecode.** cigcompile makes native code of two kinds: of a function's loops (a *body*, which runs on the frame the VM made and leaves to the interpreter whatever it has no machine code for), and of a whole function whose every value is a number, a bool or null (an *entry*). How much of each program has either, and how many functions are whole:

{{table:native}}

   A count followed by `whole` is how many functions have an entry; a row with no such count has none. For each function with no entry cigcompile says why: "it is called with a list", "it is called with a map", "it is called with an argument that is not of one type". The hot function of nearly every program here takes a list or a record, so no hot function is native as a whole; where its loop has a body, each read of a list item or a record's field still goes back to the runtime. `mandelbrot` is the exception worth reading: its loop is at the top level and uses only numbers, and with the types off a turn of it is within a few times of C's (the costs table below).
3. **What a turn of a hot loop costs,** in machine instructions, found by running two sizes and subtracting (so that what a program does once drops out):

{{table:costs}}

   The step budget: `budget on` is the same program with a budget that is never reached (`--max-steps 1000000000000`), `budget off` is `--max-steps 0`; the difference of the two columns is what counting steps costs a turn in today's build. cigcompile has no way to build a program with no budget in it at all, so `off` still carries whatever the count costs when it is not being compared. The bounds checks cannot be taken out of a CigarScript program today (`unchecked` is not built, and there is no switch), so their cost alone is not in this table. What can be said: Rust checks every index and C checks none, and the `Rust` and `C` columns are that difference for a compiler that proves most checks away.
4. **`hashmap` is the runtime's map, not the back end and not the types.** cig's map keeps its keys in the order they were put in, and a removal moves every entry behind the removed one, so a removal costs time in the size of the map. The same program stopped after its inserts, after its lookups and after its removals (`probes/hashmap-phases.cigar`), in instructions an operation, at the small size and at twice it:

{{table:hashmap-phases}}

   An insert and a lookup cost the same at both sizes; a removal's cost grows with the map. `hashmap`'s row above is its removals, and its small size is small because of them. What an insert and a lookup cost at any size is the other thing in this table: a `Map<K, V>` whose keys are not text is kept in a cig map under each key's `hash()` text, by code the lowering adds (`docs/LANGUAGE.md`), so every operation makes a text and runs CigScript code before it reaches the map.
5. **A record is a map and a number in a list is a two-word value.** `nbody` reads `b.vx` through a map's key; the C program reads a `double` at a fixed place. This is the data layout the issue names (typed records and lists, otmof-ops/cig-compile#34 and #35), and it is the part of the gap that remains with the types off.

## Run time, the systems languages, at the full size

Wall time, median, milliseconds. The four `native` columns are the same programs built for this machine's own instructions.

{{table:wall-full}}

{{table:spread-full}}

Each cell is wall time / instructions:

{{table:ratio-full}}

Instructions, millions:

{{table:instructions-full}}

Nothing here is about CigarScript; it is the scale the set is on, and the check that the four are doing the same work: where the program is all its own code (`json`, `nbody`, `mandelbrot`, `pidigits`) the four instruction counts are close. Two rows are a library's and not a language's: `sort` is `qsort`, which calls a comparison function for every pair, against three sorts that have theirs built in; `hashmap` and `k-nucleotide` are four hash tables with four hashes (Rust's default is SipHash, made to resist chosen keys; C's table is this set's own). The other differences between the four were not looked into: this page is about the fifth.

## The standard library doing the job

`json` and `regex-redux` are each written twice in CigarScript: with the program's own parser or matcher, as every other side has it, and with `json.parse` and `json.stringify`, or `text.find_all` and `text.replace`. The second is what a CigarScript programmer would write. It is **not the same algorithm** (the parser is the runtime's compiled code), so it is in no ratio above.

{{table:library}}

## Peak memory

Megabytes, median, from `wait4`. The launcher leaves {{floor.peak}} kB under every reading.

{{table:memory-small}}

At the full size, the four systems languages:

{{table:memory-full}}

**Where CigarScript's comes from.** The first megabytes are the runtime: `hello` is the floor of every CigarScript program, and the systems languages' `hello` is the floor of theirs. Above that, every value in a list is two words, a text of one letter is a value of its own (`fasta`, `reverse-complement`, `regex-redux` and `json` hold their text as a list of letters, since a text cannot be indexed in constant time or changed in place), and a record is a map.

## Start-up

`hello`, {{startup-runs.c}} runs a side: wall time from before the fork until the child is reaped, microseconds, and the instructions of one run (the launcher's taken off).

{{table:startup}}

**Where CigarScript's comes from.** A CigarScript program is cig's runtime: it places itself in memory (it is a static, position-independent program), opens itself, finds the program after the runtime, checks its hashes, verifies the bytecode, looks at its home, runs, and writes a run record. The systems languages map a file and call `main`. The run records also grow: each of the 200 runs adds one to the scratch home, as a person's runs do. The wall times here are mostly this machine's load: the launcher's own floor, a program that only exits, took {{floor.wall}} us. The instruction column is the one to compare.

## Size

The program file after `strip`, kilobytes. A CigarScript program cannot be stripped (the program is after the runtime, and `strip` would cut it off), so its size is as built.

{{table:size}}

**Where it comes from.** All of it but a few tens of kilobytes is the runtime: every program carries the whole of cig, whatever it uses. The runtime in this run has its symbols; taking them off would not change the picture (measured apart: `strip` takes 2 MB off its 18.9). The size of a released runtime is cig-compile's budget (otmof-ops/cig-compile#36), and this set can only speak to it when it is run on one. C and C++ are small because their libraries are not in the file; Rust carries its standard library, Zig carries everything it uses.

## Build time

Wall time of the compiler for a clean build, milliseconds. Zig's own runtime pieces are in its cache already (a first use of Zig pays for them once); rustc's standard library comes compiled.

{{table:build}}

A clean build / a build after one line is added, for three programs:

{{table:build-edit}}

CigarScript's build is short because cigcompile does not compile a runtime: it lowers the program and appends it. The other side of that is every table above.

## The same bytes twice

Each program built twice, the two files compared.

{{table:same}}

This is one machine and one folder. "The same bytes on every machine" is a wider claim, and this run does not test it.

## SIMD

Packed arithmetic instructions in each program's own functions (`SPEC.md` B5), at the baseline and built for this machine. `wide` counts those on 256-bit registers or wider.

{{table:simd}}

CigarScript is not in this table: its native code is in the appended program, not in the file's text, so `objdump` does not see it. The back end that made every program here, cig's own, has no vectorizer and its instruction table has only the scalar forms (`addsd`, `mulsd`, `sqrtsd`; cig-compile's `crates/cig-codegen/src/own/x64.rs`). That is a reading of its source, not a count; the count is owed.

## The tail

`tail`: equal small requests, each building a list of 32 texts, summing them, and answering with one line. The time from one answer to the next, microseconds, the first 1,000 left out. `launch` reads the answers on a second core without sleeping.

{{table:tail}}

The last column says how often the reader fell behind (two answers arrived in one read, so one gap is long and the next is zero): on a quiet machine it should be near zero, and on this run it is not, so the percentiles above the median are this machine's other work as much as the programs'. What the table can carry today is the median.

## What was not measured

- **A quiet machine.** Every time on this page was taken beside other builds.
- **Parallel scaling.** `parallel` runs its turns in order on one thread today, so there is nothing to scale; the set is single-threaded on every side.
- **Safety** is not a measurement: Rust and CigarScript check every index and have no undefined behavior outside `unsafe` and `unchecked`; C, C++ and Zig at `ReleaseFast` do not. The kit has a `zig-safe` side (`ReleaseSafe`) that was not run.
- **The bounds checks alone,** and a program built with no step budget in it (see the costs table).
- **SIMD in CigarScript's native code** (see above).
- **What a CigarScript program's peak memory is made of:** the runtime's own pages against the program's heap.
- **Where the tail's median goes** in a CigarScript program, and whether it has a tail of its own.
- **Cranelift and LLVM as back ends.** Every CigarScript program here was made by the default back end.
- **The released toolchain:** a static runtime, stripped, with its own allocator.
- **The other strengths** as sides of their own. `cig-untyped` is the typed program with its types off, which is what separates the cost of the types; a mild version of each program was not written.
- **The rest of the issue's list:** copying and hashing 1 GB, a compressor, an HTTP server, cig-compile compiling itself, and the libraries' own JSON and regular expressions in Rust, C++ and Zig (`serde_json`, `simdjson`, `std::regex`, `std.json`).
- **Floating-point numbers in JSON,** and binary output.
