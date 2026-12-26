<!-- SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script) -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Systems speed: CigarScript beside Rust, C, C++ and Zig

The same sixteen programs in CigarScript, Rust, C, C++ and Zig, on one machine, every output checked, and every metric of otmof-ops/cigar-script#49 that could be measured, measured. A metric where CigarScript loses stays in its table, with what it comes from and the issue that holds it.

Every number below is made by a named part of `bench/systems/run.py` from the rows of one run, and `bench/systems/check.py` computes each of them, and this whole page, again. `bench/systems/SPEC.md` says what is compared, why it is fair, and how each number is defined.

## How to read this

- **All five compile ahead of time, and they do not make the same kind of program.** gcc, g++, rustc and zig turn the whole program into machine code. cigcompile writes cig's runtime with the program after it: the program's bytecode, and beside it machine code for the loops, and the functions on numbers alone, that it judges faster as machine code. Everything else runs on the runtime's virtual machine. So a CigarScript program is at once a compiled program and an interpreted one, and for each program the `native` table says how much of it is which.
- **What the runtime carries** is cig itself: the virtual machine, the standard library (JSON, regular expressions, hashing, files, processes), and the kernel that journals a burn and can roll it back. Every program has all of it whether it uses it or not, which is what the size, start-up and memory tables show.
- **Instructions before milliseconds.** Wall time is given for everything, and so is the count of machine instructions the program ran in user mode on one core. The count repeats from run to run and does not care what else the machine is doing; a time does. Every ratio is printed as *wall time / instructions*, and the means are of instructions.
- **Two CigarScript columns.** `CigarScript` is the program as it is written, at `strength full` with every type. `CigarScript, types off` is the same file with its written types taken off by a script. The second is there for one purpose: the ratio of the two is what the written types do.
- **Two sizes.** Every side runs the `small` size; the four systems languages also run a `full` size, where C takes about a second. A ratio with CigarScript in it is always at `small`.
- **A loss is named.** Where CigarScript is behind, the section says what the time or the bytes go to, as far as it was looked into, and names the issue: {{issue:native-whole}}, {{issue:native-loops}}, {{issue:map-keys}}, {{issue:peak-memory}}, {{issue:start-up}}, {{issue:size}}, {{issue:tail}}, {{issue:simd}}.

## What to take from it

- **Every output is right.** Every side of every program printed the expected bytes, and the expected bytes are what the C and the Rust program agree on.
- **CigarScript is {{geomean.instructions.cigar.c.small}} times C's instructions and {{geomean.instructions.cigar.rust.small}} times Rust's** (geometric mean of {{n.instructions.cigar.c.small}} programs; by wall time {{geomean.wall.cigar.c.small}} and {{geomean.wall.cigar.rust.small}}). The typed program runs {{geomean.instructions.cigar.cig-untyped.small}} of the instructions of the same program with its types off.
- **How far a program is from C goes with how much of it is machine code.** The programs whose loops are machine code on numbers are nearest. The ones built on a function that calls itself run those calls on the virtual machine. A program can have no machine code of its own at all. The `native` table says which is which.
- **`hashmap` is the runtime's map and not the compiler:** its keys are whole numbers, and a `Map` with keys that are not text is kept under each key's `hash()` text. The phases' table says what an insert, a lookup and a removal cost.
- **Two costs the first run found are gone from cig:** a removal from a map cost time in the size of the map, and a slice of a text read the whole text. `hashmap` and `k-nucleotide` run at the rule's size now ("What changed since the first run").
- **Memory, start-up and size are the runtime's:** a CigarScript program is all of cig with the program after it.
- **Build time is where it stands beside the others,** and two builds are the same bytes.
- **The load average during the rounds was {{load.min}} to {{load.max}},** on {{machine.cores}} cores. The laptop's power profile was {{load.profile}} in the rounds and {{build.profile}} in the builds. Read the times with that in mind.

## Conditions

{{table:conditions}}

**Which build made the CigarScript numbers, on every table of this page:** the `cigcompile` and `cigar` of the hashes above. The runtime inside every CigarScript program is the one cigcompile was given or pins: built for `{{runtime.target.cigar}}`, needing {{runtime.needs.cigar}} from the machine it starts on, {{runtime.size.cigar}} kB.

The four systems languages are held to plain x86-64, because that is what cigcompile's machine code uses. The `native` columns (`-march=native` and its like) are apart and are never set against CigarScript.

## The sizes

{{table:sizes}}

`small` is chosen so that the slower of the two CigarScript sides takes one to five seconds on a quiet machine while C's side is still millions of instructions. One is not where that rule puts it: `sort` is the ten million numbers the issue names, on every side. For a program that reads a file, the size is the argument of what makes the file (`fasta N`, or JSON records).

A systems-language program at `small` can end within a few milliseconds, which is near what it costs to start any process here ({{floor.wall}} us for a program that only exits). A ratio of wall times is then pulled toward 1; the ratio of instructions has no such floor.

## Run time, every side, at the small size

Wall time, median of the rounds, milliseconds.

{{table:wall-small}}

The 10th to 90th percentile of the same rounds:

{{table:spread-small}}

Instructions in user mode, millions, on one performance core (the launcher's {{floor.instructions}} taken off):

{{table:instructions-small}}

**CigarScript over each other side.** Each cell is wall time / instructions.

{{table:ratio-small}}

**CigarScript with its types taken off, over each systems language.**

{{table:ratio-untyped}}

### What changed since the first run

The set was first run on 2026-12-26, on the compiler as it was then. By instructions, CigarScript over C and CigarScript over its own types-off twin, then and now. The first run's sizes were smaller (its typed programs took 20 seconds on them), so a row compares two ratios, not two programs of one size.

{{table:changed}}

Two rows of the first run were costs of cig's runtime, which this set found and cig has since fixed:

- **A removal from a map.** It cost {{earlier:before:phase.removal.cigar.20000}} instructions from a map of 20,000 keys and {{earlier:before:phase.removal.cigar.40000}} from one of 40,000: every entry behind the removed one moved up. A removal now leaves a gap where the entry lay, and the keys keep the order they were put in (cig's `src/shape/table.rs`). `hashmap` was held at 20,000 keys for it and was {{earlier:before:ratio.instructions.hashmap.cigar.c.small}} times C's instructions there; at the rule's size it is {{ratio.instructions.hashmap.cigar.c.small}}. What a removal costs now is in the phases' table below.
- **A slice of a text.** `s.slice(i, i + w)` read the whole text before it cut, so `k-nucleotide`, which slices once for every window, cost the square of its sequence: {{earlier:before:ratio.instructions.k-nucleotide.cigar.c.small}} times C's instructions on a sequence of 100,000 letters. A text now knows whether each of its characters is one byte, and `slice`, `len` and an index read their part. At the rule's size `k-nucleotide` is {{ratio.instructions.k-nucleotide.cigar.c.small}} times C's.

`ray-tracer` had no machine code in the first run; the `native` table says what it has now, and item 1 below why.

### Where it comes from

1. **How much of each program is machine code.** cigcompile makes machine code of two kinds: of a function's loops (a *body*, which runs on the frame the virtual machine made and leaves to the interpreter whatever it has no machine code for), and of a whole function whose every value is a number, a bool or null (an *entry*). For each program: whether the top level has a body, how many functions have one, how many functions are whole (a count followed by `whole`; a row with no such count has none), and how many bodies were made with the types the file declares.

{{table:native}}

   Every CigarScript program's count holds functions the lowering adds, whether the program calls them or not: `hello`'s row is those alone ({{native.hello.cigar}}), and a program with that row has no machine code of its own. A program that comes out with none at all gets a row in the next table, with what cigcompile says when it is asked for some; with no such program the table has no row.

{{table:stage-b}}

   What the table does not show is how much a loop with a body still leaves to the runtime. In `fannkuch-redux`, `mandelbrot` and `nbody` most of the instructions are the body's own. In `spectral-norm`, `fasta` and `pidigits` the body shares them with the runtime's functions it calls: for a built-in (`float`, once a turn of `spectral-norm`'s inner loop), to append to a list, to get at a list. And a body stops at a call it cannot write in place. cigcompile writes a small function in where it is called, and what that function calls with it (its decisions 0017 and 0018); a function that calls itself is not one of those. `regex-redux`, `json` and `binary-trees` are each built on one (`match_here`, `parse_value`, `build` and `count`), so they have bodies and still spend most of their instructions in the interpreter. A function with no loop gets a body when its straight code pays for one, and where its types are declared, its calls of small functions are written in place there too (cig-compile's decision 0022, section 4): that is what `ray-tracer`'s `hit` and `trace` are, and what the first run did not have.
2. **What the written types do.** A declared type is checked where a value nobody has proven meets it, and nowhere else (`docs/decisions/0003-checks-at-boundaries.md`), so a typed program's loops carry no checks; and what a file declares reaches the back end, which makes its machine code for the declared type behind a compare (cig-compile's decision 0022). The types-off program is not the same program less that help. Its records still declare their fields, the values put into them are no longer proven, and so each record is built by a function that checks what it is handed, where the typed program writes the record out as it is. `nbody` shows what follows from that: the bytecode of `advance` is the same with the types and without, yet the typed program's machine code reads a field itself, and the untyped one's calls the runtime for every field. The last column of the first ratio table is all of this together, for every program: under 1, the typed program does less.
3. **What a turn of a hot loop costs,** in machine instructions, found by running two sizes and subtracting (so that what a program does once drops out):

{{table:costs}}

   `budget on` is the same program with a step budget that is never reached (`--max-steps 1000000000000`), `budget off` is `--max-steps 0`; the difference of the two columns is what the limit costs a turn. cigcompile has no way to build a program with no step count in it at all, so `off` still carries whatever the count costs. The bounds checks cannot be taken out of a CigarScript program (`unchecked` is not built, and there is no switch), so their cost alone is not in this table; Rust checks every index and C checks none, and the `Rust` and `C` columns are that difference for a compiler that proves most checks away. All three loops are machine code in CigarScript. What its instructions are, beyond their number, was not read: the kit cannot print a program's machine code. {{issue:native-loops}} holds the turn; {{issue:native-whole}} holds what has no machine code.
4. **`hashmap` is the runtime's map.** The same program stopped after its inserts, after its lookups and after its removals (`probes/hashmap-phases.cigar`), in instructions an operation, at the small size and at twice it:

{{table:hashmap-phases}}

   The first run found the removal: {{earlier:before:phase.removal.cigar.20000}} instructions from a map of 20,000 keys and {{earlier:before:phase.removal.cigar.40000}} from one of 40,000. The last column is what one costs now; where a side's two rows are near each other, a removal no longer costs the size of the map. What is left is the other thing in this table, what an insert and a lookup cost at any size: a `Map<K, V>` whose keys are not text is kept in a cig map under each key's `hash()` text, by code the lowering adds (`docs/LANGUAGE.md`). {{issue:map-keys}}
5. **`k-nucleotide` has no machine code of its own, and that is not what it lacks.** The program counts every window of a sequence with `seq.slice(i, i + width)` and a map from the window to its count: a method of a text and two of a map for every window, each a call of the runtime. In the first run the slice was most of its time; it reads its part now. The loop around those calls runs on the virtual machine (the `native` table). {{issue:native-whole}}

## Run time, the systems languages, at the full size

Wall time, median, milliseconds. The four `native` columns are the same programs built for this machine's own instructions.

{{table:wall-full}}

{{table:spread-full}}

Each cell is wall time / instructions:

{{table:ratio-full}}

Instructions, millions:

{{table:instructions-full}}

Nothing here is about CigarScript; it is the scale the set is on, and the check that the four are doing the same work. Two rows are a library's and not a language's: `sort` is `qsort`, which calls a comparison function for every pair, against three sorts that have theirs built in; `hashmap` and `k-nucleotide` are four hash tables with four hashes (Rust's default is SipHash, made to resist chosen keys; C's table is this set's own). The other differences between the four were not looked into: this page is about the fifth.

## The standard library doing the job

`json` and `regex-redux` are each written twice in CigarScript: with the program's own parser or matcher, as every other side has it, and with `json.parse` and `json.stringify`, or `text.find_all` and `text.replace`. The second is what a CigarScript programmer would write. It is **not the same algorithm** (the parser is the runtime's compiled code), so it is in no ratio above.

{{table:library}}

## Peak memory

Megabytes, median, from `wait4`. The launcher leaves {{floor.peak}} kB under every reading.

{{table:memory-small}}

`wait4` counts every page a program has mapped, pages of its own file among them, and a CigarScript program is a file of 19 MB. What one `hello` holds as it ends, in megabytes:

{{table:held}}

How many pages of a file are mapped is the kernel's doing: it maps at once what lies together in its cache. The same bytes in a file that was written anew can read as half of that or twice it. Its own memory is what a program asked for.

At the full size, the four systems languages:

{{table:memory-full}}

**Where CigarScript's comes from.** `hello` is the floor of every CigarScript program: {{held-own.cigar}} MB of the runtime's own and the rest pages of the file; the systems languages' `hello` is the floor of theirs. Above that floor: every value in a list is sixteen bytes, a whole number included (cig-compile's decision 0015); `xs.sort()` gives a second list beside the first; and a text cannot be changed in place, so the programs that build a text or turn one round (`fasta`, `reverse-complement`, `regex-redux`, `json`) hold it as a list of one-letter texts, sixteen bytes and more for each letter the others hold in one. A record is a map. {{issue:peak-memory}}

## Start-up

`hello`, {{startup-runs.c}} runs a side: wall time from before the fork until the child is reaped, microseconds; the instructions of one run (the launcher's taken off); and the system calls of one run.

{{table:startup}}

`hello` has no machine code of its own in CigarScript. What a program with a loop does once, its start included, falls out of the loop-turn measurement above (millions of instructions; for `nbody` it also holds two sums over the bodies, for the others a little more than the start):

{{table:once}}

**Where CigarScript's comes from.** A CigarScript program is cig's runtime: before the first line of the program runs, it finds the program after the runtime in its own file, checks the program's hashes (its machine code among them: a SHA-256 over all of it at every start, about three instructions a byte by cig-compile's own count, `docs/research/data/plan-costs`), verifies the bytecode it is about to run, and looks at its home; when the program ends it writes a run record. The systems languages map a file and call `main`. The system-calls column is the part of that the kernel sees. The run records also grow: each of the {{startup-runs.c}} runs adds one to the scratch home, as a person's runs do. {{issue:start-up}}

## Size

The program file after `strip`, kilobytes. A CigarScript program cannot be stripped (the program is after the runtime, and `strip` would cut it off), so its size is as built.

{{table:size}}

What a CigarScript program adds to the runtime it is written after, kilobytes:

{{table:payload}}

**Where it comes from.** The runtime is {{runtime.size.cigar}} kB and every program carries the whole of it, whatever it uses; the table above is all that is the program's own: its bytecode, its machine code, the functions the lowering adds, and the file as written (a program shows a run-time error's place from it, `docs/LANGUAGE.md`). C and C++ are small because their libraries are not in the file; Rust carries its standard library, Zig carries everything it uses. {{issue:size}}

## Build time

Wall time of the compiler for a clean build, milliseconds (the quicker of two). Zig's own runtime pieces are in its cache already (a first use of Zig pays for them once); rustc's standard library comes compiled.

{{table:build}}

A clean build / a build after one line is added, for three programs:

{{table:build-edit}}

CigarScript's build is short because cigcompile does not compile a runtime: it lowers the program, makes its machine code and appends both. The other side of that is the size table.

## The same bytes twice

Each program built twice, the two files compared.

{{table:same}}

This is one machine and one folder. "The same bytes on every machine" is a wider claim, and this run does not test it.

## SIMD

Packed arithmetic instructions in each program's own functions (`SPEC.md` B5), at the baseline and built for this machine. `wide` counts those on 256-bit registers or wider.

{{table:simd}}

CigarScript is not in this table: its machine code is in the appended program, not in the file's text, so `objdump` does not see it. The back end that made every program here, cig Flint, has no vectorizer, and its instruction table has only the scalar forms (`addsd`, `mulsd`, `sqrtsd`; cig-compile's `crates/cig-codegen/src/flint/x64.rs`). That is a reading of its source, not a count; the count is owed. {{issue:simd}}

## The tail

`tail`: equal small requests, each building a list of 32 texts, summing them, and answering with one line. The time from one answer to the next, microseconds, the first 1,000 left out. `launch` reads the answers on a second core without sleeping.

{{table:tail}}

The last column says how often the reader fell behind (two answers arrived in one read, so one gap is long and the next is zero). Where it is near zero the percentiles are the programs'; where it is in the thousands they are this machine's other work as much as the programs', and only the median carries. {{issue:tail}}

## What was not measured

- **Parallel scaling.** `parallel` runs its turns in order on one thread, so there is nothing to scale; the set is single-threaded on every side.
- **Safety** is not a measurement: Rust and CigarScript check every index and have no undefined behavior outside `unsafe` and `unchecked`; C, C++ and Zig at `ReleaseFast` do not. The kit has a `zig-safe` side (`ReleaseSafe`) that is not in a default run.
- **The bounds checks alone,** and a program built with no step count in it (see the costs table).
- **What CigarScript's machine code is,** instruction by instruction, and with it SIMD: the kit reads an ELF file's text and cannot read the code a CigarScript program carries.
- **Where the tail's median goes** in a CigarScript program, and whether it has a tail of its own.
- **Cranelift and LLVM as back ends.** Every CigarScript program here was made by the default one, cig Flint, which is cig's own.
- **The other strengths** as sides of their own. `types off` is the typed program with its types off; a mild version of each program was not written.
- **The rest of the issue's list:** copying and hashing 1 GB, a compressor, an HTTP server, cig-compile compiling itself, and the libraries' own JSON and regular expressions in Rust, C++ and Zig (`serde_json`, `simdjson`, `std::regex`, `std.json`).
- **Floating-point numbers in JSON,** and binary output.
