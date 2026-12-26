# The systems set: what is compared, and the numbers made from it

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

This is what `run.py`, `report.py` and `check.py` are written to. `run.py` builds, checks and measures, and writes rows (`rows.jsonl`). `report.py` computes every number from the rows, writes `numbers.json` and renders the paper from its template. `check.py`, written apart from `report.py` and sharing no code with it, computes every number again and renders the paper again. The paper is right when the two agree **byte for byte**.

Part A says what is compared and why it is fair. Part B is exact: where Python is named (a function, a format), that function or format is the definition.

## Part A. What is compared

### A1. The programs

Sixteen programs, each one algorithm, each written for this set in all five languages (`programs/NAME.c`, `.cpp`, `.rs`, `.zig`, `.cigar`). No source is taken from the Benchmarks Game or anywhere else; ten of them do the job a Benchmarks Game program does.

| program | argument | what it does | prints |
|---|---|---|---|
| `hello` | none | prints one line | `hello, world` |
| `nbody` | steps | five bodies, leapfrog, steps of 0.01 days | the energy before and after, each as `floor(e * 1e9 + 0.5)` |
| `spectral-norm` | N | ten rounds of the power method on an N by N matrix | `floor(norm * 1e9 + 0.5)` |
| `fannkuch-redux` | N | every permutation of 1..N, flipped until 1 leads | the checksum and the most flips |
| `mandelbrot` | N | N by N points, 50 turns a point, packed 8 a byte | N, the points inside, a checksum of the bytes |
| `binary-trees` | N | complete binary trees built and counted, one node an allocation | the benchmark's five kinds of line |
| `fasta` | N | 2N, 3N and 5N letters of DNA, 60 a line | the FASTA text |
| `k-nucleotide` | a FASTA file | counts every window of 1, 2, 3, 4, 6, 12 and 18 letters of one sequence in a hash table | the 1- and 2-letter counts, most first, and five counts |
| `reverse-complement` | a FASTA file | each sequence backwards, complemented | the FASTA text |
| `pidigits` | digits | the unbounded spigot on whole numbers of any size | the digits, ten a line |
| `regex-redux` | a FASTA file | nine patterns counted, five rewritten | the counts and three lengths |
| `json` | a JSON file | parsed into a tree, the tree written back | the file again |
| `hashmap` | N | N inserts, 2N lookups, N/2 removals | two sizes, a sum, a count |
| `sort` | N | N generated whole numbers, sorted | the smallest, middle and largest, and a sum |
| `ray-tracer` | N | N by N picture, five spheres, shadows, mirrors three deep | N and a checksum of the picture |
| `tail` | requests | each request builds 32 texts, sums them, answers with one line | a line a request |

**What makes the outputs comparable byte for byte.** Every output is whole numbers and text. A floating-point result is printed as `floor(x * 1e9 + 0.5)`, because the five languages write a fraction in five ways. `mandelbrot` and `ray-tracer` print a checksum of the picture and not the picture: CigarScript has no value for bytes, and every side prints the same thing. The arithmetic is the same on every side: the same operations in the same order, `sqrt` the only library function, and no fused multiply-add (A3).

**Where a language's library has no such thing, the program writes it, in every language the same way.** This holds the comparison to the language and not to its library:

- `pidigits`: Rust, C and C++ have no whole numbers of any size, so every side carries its own: limbs of nine decimal digits in the language's growable list. (CigarScript has no bit operations and stops on overflow, which is why the limbs are decimal.) The state is kept free of negative numbers, so only add, multiply by a small number, compare and one-digit divide are needed.
- `regex-redux`: Rust and Zig have no regular expressions, so every side carries its own matcher for the benchmark's patterns: alternatives of letters and sets, a set repeated with `*`; leftmost match, first alternative, longest repeat. Its counts and lengths agree with Python's `re` on the same input.
- `json`: C, C++ and Rust have no JSON, so every side carries its own parser and writer. The input has only whole numbers, because the check is on bytes. An object keeps its members in order, as a list of pairs.
- `hashmap`, `k-nucleotide`: every side uses its standard hash table with its standard hash (`std::unordered_map`, `HashMap`, `AutoHashMapUnmanaged` / `StringHashMapUnmanaged`, CigarScript's `Map`). C has none, so the C programs carry one (open addressing, linear probing). `k-nucleotide`'s keys are windows of the sequence (slices), not packed numbers.
- `sort`: every side uses its standard sort: `qsort`, `std::sort`, `sort_unstable`, `std.mem.sortUnstable`, `xs.sort()`.

**Two more CigarScript programs do a job with the standard library** instead: `json-lib` (`json.parse`, `json.stringify`) and `regex-redux-lib` (`text.find_all`, `text.replace`). They are what a CigarScript programmer would write, they are checked against the same expected output, and they are **not the same algorithm**: their parser and matcher are the runtime's compiled code. They have a table of their own and are in no ratio and no mean.

**What each language's version is.** What a good programmer of it writes without tricks: the standard containers, no intrinsics, no `unsafe`, no threads, memory given back (C frees, Zig frees through the allocator the program is handed, `init.gpa`). Output goes through the language's usual buffered writer; `tail` writes each answer with one write.

**The CigarScript programs are at `strength full` with every type written:** every `stick` and `roll`, every parameter with its mode, every result. Lists and records are passed as they are. Nothing had to drop to `strength medium`. What full strength cannot say yet is named in a comment in the program: a character from its number (`json.cigar`: `\uXXXX` goes through a table of the 32 characters below U+0020), bytes (the checksums above), `unchecked` and `foreign` (not built, used nowhere).

### A2. The sides

A side is one way of building a program.

| side | built with | notes |
|---|---|---|
| `c` | `gcc -std=c17 -O3 -march=x86-64 -flto -ffp-contract=off` | dynamic glibc |
| `cpp` | `g++ -std=c++20 -O3 -march=x86-64 -flto -ffp-contract=off` | dynamic glibc and libstdc++ |
| `rust` | `rustc --edition 2021 -C opt-level=3 -C target-cpu=x86-64 -C lto=fat -C codegen-units=1 -C panic=abort` | its standard library static, glibc dynamic |
| `zig` | `zig build-exe -OReleaseFast -mcpu=x86_64` | static, no libc; safety checks off |
| `cigar` | `cigcompile build` (the default: native code where cigcompile judges it faster, by the default back end; with `--runtime CIG` when `run.py` is given one) | cig's runtime with the program after it |
| `cig-untyped` | the same, from the program with its types taken off by `untype.py` | see below |
| `c-native`, `cpp-native`, `rust-native`, `zig-native` | the same as the four above with `-march=native`, `-C target-cpu=native`, `-mcpu=native` | a column apart: the machine's own instructions |
| `zig-safe` | `zig build-exe -OReleaseSafe -mcpu=x86_64` | not in a default run; safety checks on |

**One machine for everyone.** cigcompile's code uses nothing beyond the x86-64 baseline (cig-compile's `docs/what-a-back-end-emits.md`, rule H5: no instruction-set flag is set, for either back end). So the main columns hold every compiler to plain x86-64 (`-march=x86-64`, SSE2). The `-native` sides are apart and are never in a ratio with a CigarScript side. The flags govern the code a compiler makes for the program. A library that chooses its instructions when the program runs still does: glibc's `memcpy` in a C program, the hashing in cig's runtime.

**`cig-untyped`** is the same `.cigar` program with its written types taken off: the type of every `stick` and `roll`, the type and mode of every parameter, every result type, and `strength full` turned to `strength medium` (an untyped parameter is an error at full). `untype.py` makes it from the typed file at every build, so the two cannot drift apart. `record` and `enum` declarations keep their field types, and an annotation naming `Map<K, V>` or `Set<T>` stays: such a map exists only through its written type. What differs between `cigar` and `cig-untyped` is therefore the written types and nothing else, and the ratio of the two is what the written types do on the build measured: below 1 where they help the compiler, above 1 where they cost. The untyped program is not CigScript: its records still declare their fields, so a value nobody has typed is checked where it meets one.

### A3. What "fair" was taken to mean

- **The same algorithm,** the same data, the same order of floating-point operations, the same output.
- **The same arithmetic:** `-ffp-contract=off` for gcc and g++. Without it they fuse `a * b + c` into one instruction where the machine has one (the `-native` sides), rustc and zig never do, and the outputs are checked to the last digit.
- **The usual switches of a careful release:** full optimization, link-time optimization where the language has it (`-flto`, `lto=fat` with one codegen unit; a Zig program is one compilation unit already), `panic=abort` for Rust. No profile-guided optimization, no hand-picked allocator, no `-ffast-math`, no `unsafe`.
- **Each language's default linking:** C and C++ dynamic, Rust with glibc dynamic, Zig static. This shows in start-up, size and memory, and the tables say which is which.
- **Not the same:** Rust and CigarScript check every index; C, C++ and Zig at `ReleaseFast` do not. That is the safety metric, and it is left as each language has it.
- **CigarScript's step budget is off** (`--max-steps 0`): the programs run past its default of ten million steps. What having it on costs is the `costs` part.

### A4. Sizes

Each program has two sizes, in `run.py`'s `SIZES`; `--sizes FILE` puts others in for a dry run.

- **`small` is the size every side runs,** so every ratio with a CigarScript side is on one size. It is chosen so that the slower of the two CigarScript sides takes one to five seconds on a quiet machine, and the C program is still millions of instructions.
- **`full` is for the four systems languages** and their `-native` twins: about a second of C. A CigarScript side is not run at `full`.
- **Where one size does for both** (`spectral-norm`, `fannkuch-redux`, `mandelbrot`, `fasta`, `k-nucleotide`, `pidigits`, `hashmap`, `sort`) the two are equal, and "at the full size" then means that size.
- **One size is not where the rule puts it:** `sort` is ten million numbers, the size the issue names, on every side; CigarScript takes under a second of it.
- **The sizes are looked at again when the toolchain changes what a program costs.** The first run held `hashmap` at 20,000 keys and `k-nucleotide` at a sequence of 100,000 letters, because a removal from cig's map cost time in the size of the map and a slice of a text read the whole text; both are fixed in cig (the paper's "What changed since the first run"), and both programs are at the rule's size now.

At `small` a systems-language program can end within a few milliseconds, near what it costs to start any process (the `floor` rows). A ratio of wall times is then pulled toward 1; the ratio of instruction counts has no such floor. The paper prints both and takes its means from the instructions.

### A5. How a run is checked

1. `expect`: the expected output of a program at a size is the output of its C program, and exists only when the Rust program's output is the same bytes. For `json` it also has to be the input file itself. The input files are checked the same way (`inputs`).
2. `check`: every side of every program is run once at every size it has. It is `ok` when it exits 0, its standard output is the expected bytes, and it writes nothing to standard error. Anything else is `WRONG` or `failed`.
3. A pair that is not `ok` is never measured, and a measured run whose output is not the expected one makes the pair invalid (B2).

### A6. How each thing is measured

Every program is started by `launch` (static, in C) under `limited.sh` (a memory and a time limit): pinned to one performance core (CPU 2), with exactly the environment `run.py` lists, its output to a file.

| metric | part | how |
|---|---|---|
| run time | `time` | wall time from just before `fork` until the child is reaped (monotonic clock); user and system time from `wait4`. In each round every pair runs once, in an order drawn from a seeded generator, so drift falls on every pair alike |
| instructions, cycles | `count` | `sudo -n taskset -c 2 perf stat -e cpu_core/instructions/u,cpu_core/cycles/u`, user mode only; `launch -x` drops back to the user and becomes the program, so there is one process in the count. The floor (the launcher's own instructions) is subtracted (B4) |
| peak memory | `time` | `ru_maxrss` from `wait4`. A child's peak carries its parent's memory at the fork; the parent here is `launch`, whose share is the `floor` reading |
| what a start holds | `held` | `hello`, once a side, stopped at its exit (`launch -m`, ptrace) and read in `/proc/PID/status`: `RssAnon`, the program's own memory, and `RssFile`, the pages of files it has mapped, which are its own file's |
| start-up | `startup`, `calls` | `hello`, 200 runs a side, wall time as above; and the system calls of one run of it, by `strace -f -c` (the total, the failed ones, the `open` and `openat` calls) |
| what a program does once | `costs` | the instructions of the smaller of the two runs of a loop turn (B6), less its turns: the start of a program that does something, and whatever it does before and after its loop |
| native code | `build` | what `cigcompile build --json` says of a CigarScript program: whether the top level has native code, how many functions have any (`compiled` of `compiled + left`), how many have an *entry*, and how many of the bodies were compiled with the types the file declares (`guessed`). For a program that comes out with no native code (stage `b`) the kit builds it once more with `--stage c`, untimed, and keeps the note cigcompile gives. cigcompile makes native code of two kinds (its `docs/commands.md`): a **body** is the machine code of a function's loops, run on the frame the VM made, with the interpreter doing whatever in the loop has no machine code; an **entry** is a whole function whose every value is an int, a float, a bool or null. The reasons it prints (`it is called with a list`) are why a function has no entry |
| size | `build` | the program file after `strip --strip-all`. A CigarScript program is cig's runtime with the program appended; `strip` would cut the program off, so its size is as built. The row also holds the size of the runtime file cigcompile says it used, so what a program adds to it is a subtraction |
| build time | `build` | wall time of the compiler, started the same way: `clean` (Zig's local cache removed first; its global cache, which holds its own runtime pieces, is warm), `again` (the same build into another file, made when every program has been built once, so that a second in which the disk is busy does not slow both), `edit` (after one comment line is added to the source; Zig's local cache kept), the last for `hello`, `nbody` and `json` |
| same bytes | `build` | the sha256 of the `clean` and the `again` program |
| SIMD | `simd` | `objdump -d` of the unstripped program; packed arithmetic instructions (B5) in the program's own functions. Not read for a CigarScript side: its native code is in the appended program, not in the ELF file's text |
| the tail | `tail` | `launch -T` reads the program's standard output through a pipe, on a second performance core, without sleeping, and takes the clock at every line. The time between two lines is one request. The first 1,000 requests are not counted |
| a loop turn | `costs` | instructions of a run at size 2s minus at size s, over the turns the loop makes in between (B6) |
| `hashmap`'s phases | `phases` | a copy of `hashmap.cigar` that stops after its inserts, its lookups or its removals (`probes/hashmap-phases.cigar`), counted at each stop; the differences are the phases (B4). CigarScript sides only: it is there to say which part of the map costs what |

## Part B. The numbers

### B1. The input

`rows.jsonl`: one JSON object a line. A row has `part` and `at`; the other members depend on the part. Lines are read in order; "the last row" of a key is the one latest in the file.

| part | key | members used |
|---|---|---|
| `conditions` | none | `cpu`, `cores`, `kernel`, `governor`, `no_turbo`, `load_average`, `temp_c`, `pinned_cpu`, `reader_cpu`, `versions`, `sha256`, `flags`, `sizes`, `parts` |
| `build` | (`program`, `side`, `kind`) | `status`, `wall_ns`, `bytes`, `stripped_bytes`, `sha256`, `stage`, `backend`, `native_compiled`, `native_left`, `native_top`, `native_entries`, `native_guessed`, `native_note`, `runtime_bytes`, `target`, `needs`; and `profile`, the machine's power profile when the build began, where Linux has one (`/sys/firmware/acpi/platform_profile`) |
| `check` | (`program`, `side`, `size`) | `status` |
| `time` | (`program`, `side`, `size`), many | `status`, `wall_ns`, `user_us`, `sys_us`, `peak_kb`, `load`; and `profile`, the same when the round began |
| `count` | (`program`, `side`, `size`), many | `status`, `instructions`, `cycles` |
| `floor`, `floor-count` | none, many | `wall_ns`, `peak_kb`; `instructions`, `cycles` |
| `startup` | `side`, many | `status`, `wall_ns`, `peak_kb` |
| `tail` | `side` | `status`, `requests`, `count`, `median_ns`, `batched`, `top` |
| `simd` | (`program`, `side`) | `packed`, `wide` |
| `costs` | (`program`, `side`, `budget`) | `status`, `turns`, `turns_small`, `instructions_small`, `instructions_large`, `cycles_small`, `cycles_large` |
| `calls` | `side` | `status`, `calls`, `failed`, `opens` |
| `held` | `side` | `status`, `anon_kb`, `file_kb` |
| `phases` | (`side`, `n`) | `status`, `instructions_1`, `instructions_2`, `instructions_3` |

For `build`, `check`, `tail`, `simd`, `costs`, `phases`, `calls` and `held` **the last row of a key is the one that counts.** For `time`, `count`, `startup`, `floor` and `floor-count` every row is a sample.

### B2. Programs, sides, sizes and valid pairs

- **Programs,** in this order everywhere: `nbody`, `spectral-norm`, `fannkuch-redux`, `mandelbrot`, `binary-trees`, `fasta`, `k-nucleotide`, `reverse-complement`, `pidigits`, `regex-redux`, `json`, `hashmap`, `sort`, `ray-tracer` (the **compute set**), then `hello`. `tail` is in the build tables only, after `hello`. The **library programs** are `json-lib` and `regex-redux-lib`.
- **Sides** and their labels: `c` C, `cpp` C++, `rust` Rust, `zig` Zig, `cigar` CigarScript, `cig-untyped` CigarScript, types off, `c-native` C native, `cpp-native` C++ native, `rust-native` Rust native, `zig-native` Zig native, `zig-safe` Zig safe. `SYSTEMS` = `c`, `cpp`, `rust`, `zig`. `NATIVE` = the four `-native` sides, in that order. `CIG` = `cigar`, `cig-untyped`.
- **Sizes:** `small`, `full`.
- A (program, side, size) triple is **valid** when the last `check` row of its key has `status` `ok`, it has at least one `time` row, and every one of its `time` rows has `status` `ok`. Only a valid triple has time, memory and count numbers.

### B3. Statistics

- `median` is `statistics.median`.
- `p10` and `p90` are nearest-rank: with `x = sorted(samples)` and `n = len(x)`, the q-quantile is `x[max(1, math.ceil(q * n)) - 1]`.
- A **ratio** of A to B is A's number divided by B's.
- A **geometric mean** of ratios is `math.exp(math.fsum(math.log(r) for r in ratios) / len(ratios))`.

### B4. The keys

`numbers.json` is one JSON object: each key maps to `{"text": TEXT, "value": VALUE}`, written as `json.dump(obj, f, indent=1, sort_keys=True)` and one newline. `check.py` holds each `text` exactly, an int `value` exactly, a float `value` to a relative difference of 1e-9.

Formats: **ms** `"%.1f"`; **us** (microseconds) `"%.0f"`; **MB** `"%.1f" % (kb * 1024 / 1e6)`; **kB** `"%.0f" % (bytes / 1000)`; **M** (millions) `"%.2f" % m` if `m < 10`, else `"%.1f" % m` if `m < 100`, else `"%.0f" % m`; **ratio** the same three steps as M; **count** `str(n)`; **turn** `"%.1f"`. A missing number in a table is `–` (U+2013).

`floor_instructions` is the smallest `instructions` of the `floor-count` rows, `floor_cycles` the smallest `cycles`; each is 0 when there is no such row.

In what follows `P` is a program, `S` a side, `Z` a size.

**Per valid triple:**

| key | value | text |
|---|---|---|
| `wall.P.S.Z` | the median of `wall_ns / 1e6` over its `time` rows | ms |
| `wall-p10.P.S.Z`, `wall-p90.P.S.Z` | the quantiles of the same | ms |
| `cpu.P.S.Z` | the median of `(user_us + sys_us) / 1e3` | ms |
| `peak.P.S.Z` | the median of `peak_kb` | MB |
| `rounds.P.S.Z` | how many `time` rows | count |
| `instructions.P.S.Z` | when it has a `count` row with `status` `ok`: the smallest `instructions` of those, less `floor_instructions`, in millions | M |
| `cycles.P.S.Z` | the same with `cycles` and `floor_cycles` | M |

**Ratios,** for (A, B, Z) in: (`cigar`, B, `small`) and (`cig-untyped`, B, `small`) for B in `SYSTEMS`; (`cigar`, `cig-untyped`, `small`); (B, `c`, `full`) for B in `cpp`, `rust`, `zig`; (N, its base, `full`) for N in `NATIVE`. For a program whose two sizes are equal, `full` means `small`.

| key | exists when | value | text |
|---|---|---|---|
| `ratio.wall.P.A.B.Z` | `wall.P.A.Z` and `wall.P.B.Z` exist | their ratio | ratio |
| `ratio.instructions.P.A.B.Z` | both `instructions` keys exist | their ratio | ratio |
| `geomean.K.A.B.Z`, K `wall` or `instructions` | at least one compute-set program has `ratio.K.P.A.B.Z` | the geometric mean over those programs | ratio |
| `n.K.A.B.Z` | as above | how many programs | count |

**Start-up,** for each side S with a `startup` row, when every one of its rows has `status` `ok`: `startup.S` (the median of `wall_ns / 1e3`, us), `startup-p10.S`, `startup-p90.S` (us), `startup-peak.S` (the median of `peak_kb`, MB), `startup-runs.S` (count).

**The floor:** `floor.wall` (the median of the `floor` rows' `wall_ns / 1e3`, us), `floor.peak` (the median of their `peak_kb`, in kB, `"%g"`), `floor.instructions` (`floor_instructions`, a count), each when there is such a row.

**Builds,** for each (P, S) whose last `clean` build row has `status` `ok`:

| key | value | text |
|---|---|---|
| `build.clean.P.S` | the smaller `wall_ns / 1e6` of that row and the last `again` row of (P, S) when that one is `ok`: both are clean builds, and the quicker of two is nearer the compiler's own time on a machine that is doing other things | ms |
| `build.edit.P.S` | the `wall_ns / 1e6` of the last `edit` row, when it is `ok` | ms |
| `size.P.S` | `stripped_bytes` when it is a number, else `bytes` | kB |
| `native.P.S` | for a `CIG` side: `none` when `stage` is `b`; else a list of parts joined by `", "`: `the top level` when `native_top` is true; then `C of T functions` when `native_compiled` and `native_left` are both ints and `T = C + left > 0`; then `E whole` when `native_entries` is an int above 0; then `G on declared types` when `native_guessed` is an int above 0. An empty list is `none` | the same string |
| `note.P.S` | for a `CIG` side, when `native_note` is a string: that string | the same string |
| `payload.P.S` | for a `CIG` side, when `runtime_bytes` is an int: `bytes - runtime_bytes` | kB |
| `runtime.size.S`, `runtime.target.S`, `runtime.needs.S` | for a `CIG` side, from the row of `hello`: `runtime_bytes` (when it is an int), `target`, `needs` (a null is `nothing`) | kB; the strings |

Per side S: `build-total.S`, the sum of `build.clean.P.S` over the compute set, `hello` and `tail`, when all sixteen exist (ms); `same.S`, how many of those programs have a `clean` and an `again` row, both `ok`, with the same `sha256`; `built.S`, how many have both rows `ok` (counts).

**SIMD:** `simd.P.S` (`packed`) and `simd-wide.P.S` (`wide`) of the last `simd` row: counts.

**The tail,** for each side S whose last `tail` row has `status` `ok`. With `n = count` and `top` the largest gaps, largest first, the q-quantile is `top[n - max(1, math.ceil(q * n))]`, and exists when that index is inside `top`:

| key | value | text |
|---|---|---|
| `tail.median.S` | `median_ns / 1e3` | `"%.1f"` |
| `tail.p99.S`, `tail.p999.S` | the 0.99 and 0.999 quantiles, `/ 1e3` | `"%.1f"` |
| `tail.max.S` | `top[0] / 1e3` | `"%.1f"` |
| `tail.requests.S`, `tail.batched.S` | `requests`, `batched` | count |

**A loop turn,** for each (P, S, budget) whose last `costs` row is `ok`: the key's last part is `S` when `budget` is null, else `S.budget` (`cigar.off`, `cigar.on`): `turn.P.S` = `(instructions_large - instructions_small) / turns` (turn), `turn-cycles.P.S` the same with cycles (turn), `turn-count.P` = `turns` of the last such row of P (count), and, when the row has `turns_small`, `once.P.S` = `(instructions_small - floor_instructions - turn.P.S * turns_small) / 1e6` (M): what the program does once.

**What `hello` holds,** for each side S whose last `held` row is `ok`: `held-own.S` (`anon_kb`, MB) and `held-file.S` (`file_kb`, MB).

**System calls,** for each side S whose last `calls` row is `ok`: `calls.S` (`calls`), `calls-failed.S` (`failed`), `calls-opens.S` (`opens`): counts.

**`hashmap`, phase by phase,** for each (S, n) whose last `phases` row is `ok`. The row holds the instruction counts of `probes/hashmap-phases.cigar` stopped after its inserts (`instructions_1`), after its lookups (`_2`) and after its removals (`_3`), with n keys: `phase.insert.S.n` = `(instructions_1 - floor_instructions) / n` (it carries the program's start, spread over n inserts), `phase.lookup.S.n` = `(instructions_2 - instructions_1) / (2 * n)`, `phase.removal.S.n` = `(instructions_3 - instructions_2) / ((n + 1) // 2)`; each `"%.0f"`.

**Conditions,** from the **last** `conditions` row unless said: `machine.cpu`, `machine.cores`, `machine.kernel`, `machine.governor`, `machine.pinned`, `machine.reader` (strings and counts, as written; a null is `unknown`); `version.T` for each T in its `versions` (the string, `unknown` for null); `sha256.T` for each T in its `sha256`; `flags.S` for each side; `size.small.P` and `size.full.P` for each program of `sizes` (`str` of the number; `none` for null). `load.min` and `load.max`: the smallest and largest `load` over the `time` rows (`"%.1f"`), when there is one. `load.profile`: the `profile`s of the `time` rows, each once, in the order they come in the file, joined by `, `, when a row has one. `build.profile`: the same of the `build` rows that count (the last row of each key). `date.first` and `date.last`: the `at` of the first and of the last row of the file.

### B5. Packed arithmetic

An instruction is counted when its mnemonic (the first word of the instruction as `objdump -d --no-show-raw-insn` prints it) matches, whole:

```
v?((add|sub|mul|div|sqrt|max|min|hadd|hsub|addsub|fn?m(add|sub)(132|213|231))p[sd]|p(add|sub|mull|mulh|mulu|muld|madd|min|max|abs|avg|sad|sll|srl|sra|cmpeq|cmpgt)[a-z]*)
```

that is, arithmetic on packed floating-point or packed whole numbers; moves, shuffles and bitwise operations are not counted, since compilers use them in code that is not vector code. It is `wide` when an operand is a `ymm` or `zmm` register. A function is the program's own when: for C and C++, it is in `.text` and is none of the C runtime's start-up functions (C and C++ programs are linked dynamically, so nothing else is there but what was compiled for the program); for Rust, its demangled name contains `CRATE::`, the program's name with `_` for `-`; for Zig, its name starts with the program's name and a `.`.

### B6. A loop turn

| program | the two sizes | turns at size n | a turn is |
|---|---|---|---|
| `nbody` | 20,000 and 40,000 | `10 * n` | one pair of bodies in `advance` |
| `spectral-norm` | 100 and 200 | `40 * n * n` | one item of an inner product |
| `mandelbrot` | 200 and 400 | counted by `run.py` with the same arithmetic | one turn of `z = z*z + c` |

The cost of a turn is the difference of the two runs' instruction counts over the difference of their turns, so what a program does once drops out. For a CigarScript side there are two rows: `off` (`--max-steps 0`) and `on` (`--max-steps 1000000000000`, a budget that is never reached).

### B7. The tables

A table is Markdown: a header line, an alignment line (`---` for a text column, `---:` for a number column), a line a row, joined by `\n` with no newline after the last. The first column is text and the rest are numbers unless said. A cell that names a key is the key's text, or `–`. **A row whose every number cell is `–` is left out.** A program's name in a cell is in backticks.

| name | header | rows | cells |
|---|---|---|---|
| `sizes` | `program`, `small`, `full` | the compute set | `size.small.P`, `size.full.P` |
| `wall-small` | `program`, then the labels of `SYSTEMS` and `CIG` | the compute set | `wall.P.S.small` |
| `spread-small` | as `wall-small` | the compute set | the texts of `wall-p10.P.S.small` and `wall-p90.P.S.small` joined by `–`, or `–` |
| `instructions-small` | as `wall-small` | the compute set | `instructions.P.S.small` |
| `ratio-small` | `program`, then for B in `SYSTEMS`: `÷ ` and B's label; then `÷ types off` | the compute set, then a row `**geometric mean**` | `W / I`: the texts of `ratio.wall.P.cigar.B.small` and `ratio.instructions.P.cigar.B.small`, each `–` when missing, the cell `–` when both are; last column the same for B = `cig-untyped`. The last row has the `geomean` keys the same way |
| `ratio-untyped` | `program`, then for B in `SYSTEMS`: `÷ ` and B's label | as `ratio-small` | the same with A = `cig-untyped` |
| `wall-full` | `program`, then the labels of `SYSTEMS`, then of `NATIVE` | the compute set | `wall.P.S.full` (for a program with one size, `.small`) |
| `spread-full` | as `wall-full` | the compute set | p10–p90 as in `spread-small` |
| `ratio-full` | `program`, `C++ ÷ C`, `Rust ÷ C`, `Zig ÷ C`, then for N in `NATIVE`: N's label, ` ÷ `, its base's label | the compute set, then `**geometric mean**` | `W / I` as in `ratio-small`, of `ratio.wall.P.A.B.full` and `ratio.instructions.P.A.B.full`; last row the two `geomean` keys |
| `instructions-full` | as `wall-full` | the compute set | `instructions.P.S.full` |
| `memory-small` | as `wall-small` | the compute set, then `hello` | `peak.P.S.small` |
| `memory-full` | `program`, then the labels of `SYSTEMS` | the compute set | `peak.P.S.full` |
| `held` | `side`, `its own memory`, `pages of its file` | `SYSTEMS`, `CIG` that have `held-own.S` | `held-own.S`, `held-file.S` |
| `startup` | `side`, `median, us`, `p10–p90, us`, `instructions, M`, `system calls`, `peak, MB`, `runs` | `SYSTEMS`, `CIG`, `NATIVE` that have `startup.S` | `startup.S`, p10–p90 joined by `–`, `instructions.hello.S.small`, `calls.S`, `startup-peak.S`, `startup-runs.S` |
| `once` | `program`, `C`, `Rust`, `CigarScript, types off`, `CigarScript` | `nbody`, `spectral-norm`, `mandelbrot` | `once.P.c`, `once.P.rust`, `once.P.cig-untyped.off`, `once.P.cigar.off` |
| `payload` | `program`, then the labels of `CIG` | the compute set, `hello`, `tail` | `payload.P.S` |
| `stage-b` | `program`, `what cigcompile says`. **All text.** | the compute set, `hello`, `tail` that have `note.P.cigar` | `note.P.cigar` |
| `changed` | `program`, `÷ C, first run`, `÷ C, now`, `÷ types off, first run`, `÷ types off, now` | the compute set, then `**geometric mean**` | for K = `ratio.instructions.P.cigar.c.small` and then `ratio.instructions.P.cigar.cig-untyped.small`: the text of K in the earlier run named `before` (or `–`), then this run's; the last row the same with the two `geomean.instructions` keys. Without `--earlier before` the table is an error |
| `size` | `program`, then the labels of `SYSTEMS` and `CIG` | the compute set, `hello`, `tail` | `size.P.S` |
| `build` | `program`, then the labels of `SYSTEMS` and `CIG` | the compute set, `hello`, `tail`, then `**all sixteen**` | `build.clean.P.S`; last row `build-total.S` |
| `build-edit` | `program`, then for S in `SYSTEMS` and `CIG`: S's label | `hello`, `nbody`, `json` | `C / E`: the texts of `build.clean.P.S` and `build.edit.P.S`, as in `ratio-small` |
| `same` | `side`, `built twice`, `same bytes` | `SYSTEMS`, `CIG` that have `built.S` | `built.S`, `same.S` |
| `simd` | `program`, then the labels of `SYSTEMS`, then of `NATIVE` | the compute set | `simd.P.S`; for a `NATIVE` side `P (W wide)` with `simd-wide.P.S` when that is above 0 |
| `tail` | `side`, `requests`, `median, us`, `p99, us`, `p99.9, us`, `longest, us`, `answers read two at once` | `SYSTEMS`, `CIG` that have `tail.median.S` | `tail.requests.S`, `tail.median.S`, `tail.p99.S`, `tail.p999.S`, `tail.max.S`, `tail.batched.S` |
| `native` | `program`, `CigarScript`, `CigarScript, types off`. **All text.** | the compute set, `hello`, `tail` | `native.P.cigar`, `native.P.cig-untyped` |
| `costs` | `program`, `turns`, `C`, `Rust`, `types off, budget off`, `types off, budget on`, `typed, budget off`, `typed, budget on` | `nbody`, `spectral-norm`, `mandelbrot` | `turn-count.P`, `turn.P.c`, `turn.P.rust`, `turn.P.cig-untyped.off`, `turn.P.cig-untyped.on`, `turn.P.cigar.off`, `turn.P.cigar.on` |
| `hashmap-phases` | `side`, `keys`, `an insert`, `a lookup`, `a removal` | for S in `CIG`, for each n it has, smallest first | S's label, `str(n)`, `phase.insert.S.n`, `phase.lookup.S.n`, `phase.removal.S.n` |
| `library` | `program`, `own code, ms`, `library, ms`, `C, ms`, `own code, M instructions`, `library, M instructions`, `C, M instructions` | `json`, `regex-redux` | `wall.P.cigar.small`, `wall.P-lib.cigar.small`, `wall.P.c.small`, then the three `instructions` keys the same way |
| `conditions` | (empty), `value`. **All text.** | see below | see below |

**`conditions`, its rows:** `processor` (`machine.cpu`); `logical cores` (`machine.cores`); `kernel` (`machine.kernel`); `CPU governor` (`machine.governor`); `measured programs pinned to CPU` (`machine.pinned`); `the tail's reader on CPU` (`machine.reader`); `load average during the rounds, lowest` (`load.min`); `load average during the rounds, highest` (`load.max`); `power profile during the rounds` (`load.profile`); `power profile during the builds` (`build.profile`); `first row (UTC)` (`date.first`); `last row (UTC)` (`date.last`); `launcher's floor: wall, us` (`floor.wall`); `launcher's floor: peak, kB` (`floor.peak`); `launcher's floor: instructions` (`floor.instructions`); then a row for each T in `gcc`, `g++`, `rustc`, `zig`, `cig`, `cigar`, `cigcompile`, `perf` (label T, `version.T`); then for each T in `cig`, `cigar`, `cigcompile` a row `` sha256 of `T` `` with `sha256.T` in backticks; then for each side in `SYSTEMS`, `CIG`, `NATIVE` a row `` flags of `S` `` with `flags.S` in backticks. A row whose key does not exist is left out.

### B8. Rendering a template

Every match of `\{\{([^{}]+)\}\}` in the template is replaced (`re.sub`): `table:NAME` by the table; `earlier:NAME:KEY` by the `text` of KEY in the `numbers.json` of another run, given as `--earlier NAME NUMBERS.json` (NAME is what lies between the first colon and the second, KEY everything after; that run's numbers are not computed again here: its own check does that); `issue:NAME` by what the file given as `--issues FILE` (one JSON object of strings) holds for NAME, and by itself, braces and all, when no such file is given, so that a page made before its issues exist says so on its face; anything else by the text of that key. An unknown table, name or key is an error, and so is a NAME the issues file does not hold. Nothing else changes.

### B9. The programs

```
report.py --rows rows.jsonl --numbers numbers.json [--render TEMPLATE OUT ...] [--earlier NAME NUMBERS.json ...] [--issues FILE]
check.py  --rows rows.jsonl --numbers numbers.json [--render TEMPLATE OUT ...] [--earlier NAME NUMBERS.json ...] [--issues FILE]
```

`check.py` computes the keys itself and compares them with `numbers.json` (the same keys, each text and value as B4 says, the file's bytes as B4 writes it), renders each TEMPLATE itself and compares it with OUT byte for byte, prints every difference, and exits 1 when there is any, 0 when there is none, saying how many keys and documents it checked.
