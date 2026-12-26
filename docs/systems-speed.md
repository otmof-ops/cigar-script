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
- **A loss is named.** Where CigarScript is behind, the section says what the time or the bytes go to, as far as it was looked into, and names the issue: otmof-ops/cig-compile#175, otmof-ops/cig-compile#176, otmof-ops/cigar-script#65, otmof-ops/cig-compile#35, otmof-ops/cig-compile#36, otmof-ops/cig-compile#36, otmof-ops/cig-compile#178, otmof-ops/cig-compile#177.

## What to take from it

- **Every output is right.** Every side of every program printed the expected bytes, and the expected bytes are what the C and the Rust program agree on.
- **CigarScript is 25.7 times C's instructions and 20.8 times Rust's** (geometric mean of 14 programs; by wall time 10.5 and 11.5). The typed program runs 0.68 of the instructions of the same program with its types off.
- **How far a program is from C goes with how much of it is machine code.** The programs whose loops are machine code on numbers are nearest. The ones built on a function that calls itself run those calls on the virtual machine. A program can have no machine code of its own at all. The `native` table says which is which.
- **`hashmap` is the runtime's map and not the compiler:** its keys are whole numbers, and a `Map` with keys that are not text is kept under each key's `hash()` text. The phases' table says what an insert, a lookup and a removal cost.
- **Two costs the first run found are gone from cig:** a removal from a map cost time in the size of the map, and a slice of a text read the whole text. `hashmap` and `k-nucleotide` run at the rule's size now ("What changed since the first run").
- **Memory, start-up and size are the runtime's:** a CigarScript program is all of cig with the program after it.
- **Build time is where it stands beside the others,** and two builds are the same bytes.
- **The load average during the rounds was 0.6 to 1.2,** on 16 cores. The laptop's power profile was performance in the rounds and performance in the builds. Read the times with that in mind.

## Conditions

|  | value |
|---|---|
| processor | Intel(R) Core(TM) Ultra 7 255H |
| logical cores | 16 |
| kernel | 7.0.0-44-generic |
| CPU governor | powersave |
| measured programs pinned to CPU | 2 |
| the tail's reader on CPU | 3 |
| load average during the rounds, lowest | 0.6 |
| load average during the rounds, highest | 1.2 |
| power profile during the rounds | performance |
| power profile during the builds | performance |
| first row (UTC) | 2026-12-26T04:00:48Z |
| last row (UTC) | 2026-12-26T05:52:42Z |
| launcher's floor: wall, us | 94 |
| launcher's floor: peak, kB | 128 |
| launcher's floor: instructions | 155306 |
| gcc | gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0 |
| g++ | g++ (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0 |
| rustc | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| zig | 0.17.1 |
| cig | cig 1.26.0 |
| cigar | cigar 0.1.0 |
| cigcompile | cigcompile 0.6.0 (makes programs for cig 1.26.0) |
| perf | perf version 7.0.14 |
| sha256 of `cig` | `bcdb8475ad338eb8e2ec9030f7a09c37b4588e9963600b3686d4d7fd247547ee` |
| sha256 of `cigar` | `e63a5b194cfff6dda4b9c5f3b46cb01017ae1ed9cdc04c7e0c94717a6cad6d04` |
| sha256 of `cigcompile` | `365b602493e65364ba09e7fbc9e95faa1e016aafc44bf21004087a752656d40a` |
| flags of `c` | `-std=c17 -O3 -march=x86-64 -flto -ffp-contract=off` |
| flags of `cpp` | `-std=c++20 -O3 -march=x86-64 -flto -ffp-contract=off` |
| flags of `rust` | `--edition 2021 -C opt-level=3 -C target-cpu=x86-64 -C lto=fat -C codegen-units=1 -C panic=abort` |
| flags of `zig` | `-OReleaseFast -mcpu=x86_64` |
| flags of `cigar` | `build --json --runtime CIG` |
| flags of `cig-untyped` | `build --json --runtime CIG` |
| flags of `c-native` | `-std=c17 -O3 -march=native -flto -ffp-contract=off` |
| flags of `cpp-native` | `-std=c++20 -O3 -march=native -flto -ffp-contract=off` |
| flags of `rust-native` | `--edition 2021 -C opt-level=3 -C target-cpu=native -C lto=fat -C codegen-units=1 -C panic=abort` |
| flags of `zig-native` | `-OReleaseFast -mcpu=native` |

**Which build made the CigarScript numbers, on every table of this page:** the `cigcompile` and `cigar` of the hashes above. The runtime inside every CigarScript program is the one cigcompile was given or pins: built for `x86_64-unknown-linux-musl`, needing nothing from the machine it starts on, 19009 kB.

The four systems languages are held to plain x86-64, because that is what cigcompile's machine code uses. The `native` columns (`-march=native` and its like) are apart and are never set against CigarScript.

## The sizes

| program | small | full |
|---|---:|---:|
| `nbody` | 300000 | 5000000 |
| `spectral-norm` | 2000 | 2000 |
| `fannkuch-redux` | 11 | 11 |
| `mandelbrot` | 4500 | 4500 |
| `binary-trees` | 16 | 17 |
| `fasta` | 3000000 | 3000000 |
| `k-nucleotide` | 500000 | 500000 |
| `reverse-complement` | 1500000 | 5000000 |
| `pidigits` | 2000 | 2000 |
| `regex-redux` | 20000 | 200000 |
| `json` | 10000 | 195000 |
| `hashmap` | 1000000 | 1000000 |
| `sort` | 10000000 | 10000000 |
| `ray-tracer` | 360 | 2048 |

`small` is chosen so that the slower of the two CigarScript sides takes one to five seconds on a quiet machine while C's side is still millions of instructions. One is not where that rule puts it: `sort` is the ten million numbers the issue names, on every side. For a program that reads a file, the size is the argument of what makes the file (`fasta N`, or JSON records).

A systems-language program at `small` can end within a few milliseconds, which is near what it costs to start any process here (94 us for a program that only exits). A ratio of wall times is then pulled toward 1; the ratio of instructions has no such floor.

## Run time, every side, at the small size

Wall time, median of the rounds, milliseconds.

| program | C | C++ | Rust | Zig | CigarScript | CigarScript, types off |
|---|---:|---:|---:|---:|---:|---:|
| `nbody` | 9.8 | 10.2 | 8.8 | 7.5 | 144.3 | 990.8 |
| `spectral-norm` | 113.0 | 115.1 | 80.8 | 116.5 | 3319.6 | 3387.2 |
| `fannkuch-redux` | 1652.0 | 2167.9 | 1888.4 | 2096.7 | 4324.5 | 5318.3 |
| `mandelbrot` | 672.5 | 673.4 | 705.0 | 705.6 | 1187.3 | 1186.1 |
| `binary-trees` | 115.1 | 174.6 | 116.3 | 214.5 | 1648.3 | 1649.5 |
| `fasta` | 310.7 | 350.3 | 317.9 | 303.5 | 1322.8 | 1329.6 |
| `k-nucleotide` | 163.6 | 264.3 | 244.6 | 153.8 | 1028.7 | 1031.9 |
| `reverse-complement` | 21.6 | 29.4 | 25.8 | 19.2 | 1259.9 | 1259.8 |
| `pidigits` | 116.5 | 112.1 | 106.5 | 105.4 | 493.2 | 1646.5 |
| `regex-redux` | 18.9 | 15.5 | 21.5 | 25.8 | 991.0 | 1124.0 |
| `json` | 19.2 | 21.1 | 20.1 | 34.4 | 577.0 | 1217.2 |
| `hashmap` | 133.2 | 285.2 | 139.2 | 97.8 | 1510.8 | 1542.0 |
| `sort` | 1125.9 | 596.8 | 168.1 | 426.4 | 744.0 | 744.3 |
| `ray-tracer` | 5.7 | 6.0 | 6.8 | 7.6 | 508.0 | 1334.8 |

The 10th to 90th percentile of the same rounds:

| program | C | C++ | Rust | Zig | CigarScript | CigarScript, types off |
|---|---:|---:|---:|---:|---:|---:|
| `nbody` | 9.6–10.6 | 10.1–10.3 | 8.7–9.1 | 7.4–7.6 | 143.5–147.4 | 987.1–994.3 |
| `spectral-norm` | 112.7–116.0 | 113.7–115.7 | 80.2–82.0 | 116.3–118.4 | 3305.8–3331.8 | 3369.0–3404.5 |
| `fannkuch-redux` | 1615.9–1667.3 | 2161.6–2174.1 | 1881.2–1909.8 | 2077.1–2109.2 | 4289.7–4350.1 | 5268.2–5362.0 |
| `mandelbrot` | 672.0–675.6 | 672.1–676.4 | 703.2–727.1 | 704.1–709.3 | 1179.5–1205.2 | 1182.5–1187.9 |
| `binary-trees` | 113.5–119.3 | 165.2–185.4 | 115.5–130.0 | 213.1–221.6 | 1639.3–1666.9 | 1640.1–1666.0 |
| `fasta` | 309.2–313.3 | 349.6–351.0 | 316.6–319.6 | 301.9–315.6 | 1275.7–1342.6 | 1325.0–1346.6 |
| `k-nucleotide` | 161.8–164.5 | 261.5–265.2 | 242.8–257.1 | 151.1–155.1 | 1023.8–1042.2 | 1027.0–1051.7 |
| `reverse-complement` | 20.6–22.6 | 29.3–30.4 | 25.2–27.6 | 18.8–20.1 | 1247.0–1275.3 | 1255.2–1265.7 |
| `pidigits` | 116.0–117.3 | 111.1–112.6 | 106.1–110.7 | 105.1–105.6 | 489.5–506.8 | 1636.3–1676.6 |
| `regex-redux` | 18.7–19.1 | 15.3–15.6 | 21.5–22.2 | 25.6–27.0 | 985.8–996.7 | 1121.3–1127.9 |
| `json` | 18.6–19.6 | 20.7–22.1 | 19.7–20.3 | 33.7–35.1 | 573.8–592.2 | 1213.8–1228.5 |
| `hashmap` | 131.9–134.7 | 279.2–288.6 | 136.3–141.2 | 97.3–99.9 | 1507.7–1544.0 | 1529.6–1569.0 |
| `sort` | 1120.2–1135.8 | 591.2–628.8 | 166.0–169.8 | 423.7–431.0 | 741.2–753.6 | 742.7–757.0 |
| `ray-tracer` | 5.5–5.9 | 5.8–6.5 | 6.7–7.0 | 7.6–7.9 | 506.3–525.8 | 1316.7–1406.0 |

Instructions in user mode, millions, on one performance core (the launcher's 155306 taken off):

| program | C | C++ | Rust | Zig | CigarScript | CigarScript, types off |
|---|---:|---:|---:|---:|---:|---:|
| `nbody` | 163 | 163 | 151 | 108 | 3801 | 28514 |
| `spectral-norm` | 2321 | 2323 | 2642 | 2642 | 74575 | 79217 |
| `fannkuch-redux` | 11843 | 17178 | 14590 | 19693 | 152427 | 178928 |
| `mandelbrot` | 8865 | 8866 | 8527 | 8026 | 27848 | 27848 |
| `binary-trees` | 3214 | 4138 | 3276 | 2647 | 39814 | 39814 |
| `fasta` | 844 | 1632 | 1365 | 967 | 24988 | 25513 |
| `k-nucleotide` | 2003 | 2875 | 4999 | 2137 | 27156 | 27292 |
| `reverse-complement` | 165 | 425 | 325 | 106 | 26203 | 26203 |
| `pidigits` | 1438 | 1469 | 1125 | 1118 | 15282 | 46326 |
| `regex-redux` | 239 | 181 | 400 | 383 | 25309 | 28240 |
| `json` | 221 | 226 | 226 | 228 | 11537 | 25329 |
| `hashmap` | 246 | 541 | 628 | 351 | 30653 | 31453 |
| `sort` | 5883 | 1862 | 2363 | 3523 | 13486 | 13486 |
| `ray-tracer` | 78.2 | 80.2 | 109 | 108 | 10794 | 31465 |

**CigarScript over each other side.** Each cell is wall time / instructions.

| program | ÷ C | ÷ C++ | ÷ Rust | ÷ Zig | ÷ types off |
|---|---:|---:|---:|---:|---:|
| `nbody` | 14.7 / 23.3 | 14.1 / 23.3 | 16.3 / 25.2 | 19.3 / 35.1 | 0.15 / 0.13 |
| `spectral-norm` | 29.4 / 32.1 | 28.8 / 32.1 | 41.1 / 28.2 | 28.5 / 28.2 | 0.98 / 0.94 |
| `fannkuch-redux` | 2.62 / 12.9 | 1.99 / 8.87 | 2.29 / 10.4 | 2.06 / 7.74 | 0.81 / 0.85 |
| `mandelbrot` | 1.77 / 3.14 | 1.76 / 3.14 | 1.68 / 3.27 | 1.68 / 3.47 | 1.00 / 1.00 |
| `binary-trees` | 14.3 / 12.4 | 9.44 / 9.62 | 14.2 / 12.2 | 7.68 / 15.0 | 1.00 / 1.00 |
| `fasta` | 4.26 / 29.6 | 3.78 / 15.3 | 4.16 / 18.3 | 4.36 / 25.8 | 0.99 / 0.98 |
| `k-nucleotide` | 6.29 / 13.6 | 3.89 / 9.44 | 4.20 / 5.43 | 6.69 / 12.7 | 1.00 / 1.00 |
| `reverse-complement` | 58.3 / 159 | 42.8 / 61.7 | 48.8 / 80.6 | 65.6 / 247 | 1.00 / 1.00 |
| `pidigits` | 4.23 / 10.6 | 4.40 / 10.4 | 4.63 / 13.6 | 4.68 / 13.7 | 0.30 / 0.33 |
| `regex-redux` | 52.3 / 106 | 64.1 / 140 | 46.0 / 63.3 | 38.4 / 66.0 | 0.88 / 0.90 |
| `json` | 30.1 / 52.1 | 27.4 / 51.1 | 28.8 / 51.0 | 16.8 / 50.5 | 0.47 / 0.46 |
| `hashmap` | 11.3 / 124 | 5.30 / 56.7 | 10.9 / 48.8 | 15.4 / 87.4 | 0.98 / 0.97 |
| `sort` | 0.66 / 2.29 | 1.25 / 7.24 | 4.43 / 5.71 | 1.74 / 3.83 | 1.00 / 1.00 |
| `ray-tracer` | 89.0 / 138 | 84.2 / 135 | 74.4 / 99.1 | 66.5 / 99.7 | 0.38 / 0.34 |
| **geometric mean** | 10.5 / 25.7 | 9.31 / 22.3 | 11.5 / 20.8 | 10.3 / 25.5 | 0.69 / 0.68 |

**CigarScript with its types taken off, over each systems language.**

| program | ÷ C | ÷ C++ | ÷ Rust | ÷ Zig |
|---|---:|---:|---:|---:|
| `nbody` | 101 / 175 | 97.0 / 175 | 112 / 189 | 132 / 263 |
| `spectral-norm` | 30.0 / 34.1 | 29.4 / 34.1 | 41.9 / 30.0 | 29.1 / 30.0 |
| `fannkuch-redux` | 3.22 / 15.1 | 2.45 / 10.4 | 2.82 / 12.3 | 2.54 / 9.09 |
| `mandelbrot` | 1.76 / 3.14 | 1.76 / 3.14 | 1.68 / 3.27 | 1.68 / 3.47 |
| `binary-trees` | 14.3 / 12.4 | 9.45 / 9.62 | 14.2 / 12.2 | 7.69 / 15.0 |
| `fasta` | 4.28 / 30.2 | 3.80 / 15.6 | 4.18 / 18.7 | 4.38 / 26.4 |
| `k-nucleotide` | 6.31 / 13.6 | 3.90 / 9.49 | 4.22 / 5.46 | 6.71 / 12.8 |
| `reverse-complement` | 58.3 / 159 | 42.8 / 61.7 | 48.8 / 80.6 | 65.5 / 247 |
| `pidigits` | 14.1 / 32.2 | 14.7 / 31.5 | 15.5 / 41.2 | 15.6 / 41.5 |
| `regex-redux` | 59.4 / 118 | 72.7 / 156 | 52.2 / 70.6 | 43.6 / 73.7 |
| `json` | 63.5 / 114 | 57.8 / 112 | 60.7 / 112 | 35.3 / 111 |
| `hashmap` | 11.6 / 128 | 5.41 / 58.2 | 11.1 / 50.1 | 15.8 / 89.7 |
| `sort` | 0.66 / 2.29 | 1.25 / 7.24 | 4.43 / 5.71 | 1.75 / 3.83 |
| `ray-tracer` | 234 / 402 | 221 / 393 | 196 / 289 | 175 / 291 |
| **geometric mean** | 15.3 / 37.7 | 13.5 / 32.7 | 16.7 / 30.5 | 15.0 / 37.4 |

### What changed since the first run

The set was first run on 2026-12-26, on the compiler as it was then. By instructions, CigarScript over C and CigarScript over its own types-off twin, then and now. The first run's sizes were smaller (its typed programs took 20 seconds on them), so a row compares two ratios, not two programs of one size.

| program | ÷ C, first run | ÷ C, now | ÷ types off, first run | ÷ types off, now |
|---|---:|---:|---:|---:|
| `nbody` | 473 | 23.3 | 2.67 | 0.13 |
| `spectral-norm` | 548 | 32.1 | 16.0 | 0.94 |
| `fannkuch-redux` | 341 | 12.9 | 23.5 | 0.85 |
| `mandelbrot` | 183 | 3.14 | 56.5 | 1.00 |
| `binary-trees` | 181 | 12.4 | 1.16 | 1.00 |
| `fasta` | 191 | 29.6 | 6.36 | 0.98 |
| `k-nucleotide` | 154 | 13.6 | 1.06 | 1.00 |
| `reverse-complement` | 583 | 159 | 3.88 | 1.00 |
| `pidigits` | 518 | 10.6 | 16.4 | 0.33 |
| `regex-redux` | 20867 | 106 | 213 | 0.90 |
| `json` | 8660 | 52.1 | 85.4 | 0.46 |
| `hashmap` | 716 | 124 | 1.12 | 0.97 |
| `sort` | 5.95 | 2.29 | 2.56 | 1.00 |
| `ray-tracer` | 3383 | 138 | 2.31 | 0.34 |
| **geometric mean** | 504 | 25.7 | 7.85 | 0.68 |

Two rows of the first run were costs of cig's runtime, which this set found and cig has since fixed:

- **A removal from a map.** It cost 315759 instructions from a map of 20,000 keys and 612101 from one of 40,000: every entry behind the removed one moved up. A removal now leaves a gap where the entry lay, and the keys keep the order they were put in (cig's `src/shape/table.rs`). `hashmap` was held at 20,000 keys for it and was 716 times C's instructions there; at the rule's size it is 124. What a removal costs now is in the phases' table below.
- **A slice of a text.** `s.slice(i, i + w)` read the whole text before it cut, so `k-nucleotide`, which slices once for every window, cost the square of its sequence: 154 times C's instructions on a sequence of 100,000 letters. A text now knows whether each of its characters is one byte, and `slice`, `len` and an index read their part. At the rule's size `k-nucleotide` is 13.6 times C's.

`ray-tracer` had no machine code in the first run; the `native` table says what it has now, and item 1 below why.

### Where it comes from

1. **How much of each program is machine code.** cigcompile makes machine code of two kinds: of a function's loops (a *body*, which runs on the frame the virtual machine made and leaves to the interpreter whatever it has no machine code for), and of a whole function whose every value is a number, a bool or null (an *entry*). For each program: whether the top level has a body, how many functions have one, how many functions are whole (a count followed by `whole`; a row with no such count has none), and how many bodies were made with the types the file declares.

| program | CigarScript | CigarScript, types off |
|---|---|---|
| `nbody` | the top level, 6 of 64 functions, 3 on declared types | the top level, 6 of 64 functions, 1 on declared types |
| `spectral-norm` | the top level, 5 of 63 functions, 3 on declared types | the top level, 5 of 63 functions |
| `fannkuch-redux` | 4 of 61 functions, 1 on declared types | 4 of 61 functions |
| `mandelbrot` | the top level, 3 of 60 functions | the top level, 3 of 60 functions |
| `binary-trees` | the top level, 4 of 64 functions, 1 on declared types | the top level, 4 of 64 functions |
| `fasta` | 5 of 62 functions, 2 on declared types | 5 of 62 functions |
| `k-nucleotide` | 3 of 65 functions | 3 of 65 functions |
| `reverse-complement` | 3 of 62 functions | 3 of 62 functions |
| `pidigits` | 11 of 70 functions, 7 on declared types | 11 of 72 functions, 1 on declared types |
| `regex-redux` | 7 of 68 functions, 3 on declared types | 6 of 70 functions, 1 on declared types |
| `json` | 12 of 88 functions, 5 on declared types | 12 of 93 functions, 2 on declared types |
| `hashmap` | the top level, 4 of 93 functions, 1 on declared types | the top level, 3 of 93 functions |
| `sort` | the top level, 3 of 60 functions, 1 on declared types | the top level, 3 of 60 functions, 1 on declared types |
| `ray-tracer` | 7 of 72 functions, 2 on declared types | 6 of 83 functions, 1 on declared types |
| `hello` | 3 of 60 functions | 3 of 60 functions |
| `tail` | the top level, 3 of 60 functions, 1 on declared types | the top level, 3 of 60 functions |

   Every CigarScript program's count holds functions the lowering adds, whether the program calls them or not: `hello`'s row is those alone (3 of 60 functions), and a program with that row has no machine code of its own. A program that comes out with none at all gets a row in the next table, with what cigcompile says when it is asked for some; with no such program the table has no row.

| program | what cigcompile says |
|---|---|

   What the table does not show is how much a loop with a body still leaves to the runtime. In `fannkuch-redux`, `mandelbrot` and `nbody` most of the instructions are the body's own. In `spectral-norm`, `fasta` and `pidigits` the body shares them with the runtime's functions it calls: for a built-in (`float`, once a turn of `spectral-norm`'s inner loop), to append to a list, to get at a list. And a body stops at a call it cannot write in place. cigcompile writes a small function in where it is called, and what that function calls with it (its decisions 0017 and 0018); a function that calls itself is not one of those. `regex-redux`, `json` and `binary-trees` are each built on one (`match_here`, `parse_value`, `build` and `count`), so they have bodies and still spend most of their instructions in the interpreter. A function with no loop gets a body when its straight code pays for one, and where its types are declared, its calls of small functions are written in place there too (cig-compile's decision 0022, section 4): that is what `ray-tracer`'s `hit` and `trace` are, and what the first run did not have.
2. **What the written types do.** A declared type is checked where a value nobody has proven meets it, and nowhere else (`docs/decisions/0003-checks-at-boundaries.md`), so a typed program's loops carry no checks; and what a file declares reaches the back end, which makes its machine code for the declared type behind a compare (cig-compile's decision 0022). The types-off program is not the same program less that help. Its records still declare their fields, the values put into them are no longer proven, and so each record is built by a function that checks what it is handed, where the typed program writes the record out as it is. `nbody` shows what follows from that: the bytecode of `advance` is the same with the types and without, yet the typed program's machine code reads a field itself, and the untyped one's calls the runtime for every field. The last column of the first ratio table is all of this together, for every program: under 1, the typed program does less.
3. **What a turn of a hot loop costs,** in machine instructions, found by running two sizes and subtracting (so that what a program does once drops out):

| program | turns | C | Rust | types off, budget off | types off, budget on | typed, budget off | typed, budget on |
|---|---:|---:|---:|---:|---:|---:|---:|
| `nbody` | 200000 | 54.4 | 50.3 | 9503.6 | 9504.5 | 1266.4 | 1267.3 |
| `spectral-norm` | 1200000 | 14.5 | 16.6 | 495.6 | 495.6 | 466.6 | 466.6 |
| `mandelbrot` | 2928467 | 17.9 | 17.3 | 56.4 | 56.4 | 56.4 | 56.4 |

   `budget on` is the same program with a step budget that is never reached (`--max-steps 1000000000000`), `budget off` is `--max-steps 0`; the difference of the two columns is what the limit costs a turn. cigcompile has no way to build a program with no step count in it at all, so `off` still carries whatever the count costs. The bounds checks cannot be taken out of a CigarScript program (`unchecked` is not built, and there is no switch), so their cost alone is not in this table; Rust checks every index and C checks none, and the `Rust` and `C` columns are that difference for a compiler that proves most checks away. All three loops are machine code in CigarScript. What its instructions are, beyond their number, was not read: the kit cannot print a program's machine code. otmof-ops/cig-compile#176 holds the turn; otmof-ops/cig-compile#175 holds what has no machine code.
4. **`hashmap` is the runtime's map.** The same program stopped after its inserts, after its lookups and after its removals (`probes/hashmap-phases.cigar`), in instructions an operation, at the small size and at twice it:

| side | keys | an insert | a lookup | a removal |
|---|---:|---:|---:|---:|
| CigarScript | 1000000 | 12715 | 6496 | 8544 |
| CigarScript | 2000000 | 12709 | 6364 | 8542 |
| CigarScript, types off | 1000000 | 12713 | 6663 | 9210 |
| CigarScript, types off | 2000000 | 12710 | 6635 | 8997 |

   The first run found the removal: 315759 instructions from a map of 20,000 keys and 612101 from one of 40,000. The last column is what one costs now; where a side's two rows are near each other, a removal no longer costs the size of the map. What is left is the other thing in this table, what an insert and a lookup cost at any size: a `Map<K, V>` whose keys are not text is kept in a cig map under each key's `hash()` text, by code the lowering adds (`docs/LANGUAGE.md`). otmof-ops/cigar-script#65
5. **`k-nucleotide` has no machine code of its own, and that is not what it lacks.** The program counts every window of a sequence with `seq.slice(i, i + width)` and a map from the window to its count: a method of a text and two of a map for every window, each a call of the runtime. In the first run the slice was most of its time; it reads its part now. The loop around those calls runs on the virtual machine (the `native` table). otmof-ops/cig-compile#175

## Run time, the systems languages, at the full size

Wall time, median, milliseconds. The four `native` columns are the same programs built for this machine's own instructions.

| program | C | C++ | Rust | Zig | C native | C++ native | Rust native | Zig native |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `nbody` | 152.0 | 152.7 | 135.4 | 115.3 | 151.6 | 151.8 | 144.9 | 129.1 |
| `spectral-norm` | 113.0 | 115.1 | 80.8 | 116.5 | 112.5 | 114.4 | 85.0 | 113.1 |
| `fannkuch-redux` | 1652.0 | 2167.9 | 1888.4 | 2096.7 | 1776.6 | 1969.0 | 1683.7 | 2156.1 |
| `mandelbrot` | 672.5 | 673.4 | 705.0 | 705.6 | 785.6 | 788.1 | 691.3 | 679.0 |
| `binary-trees` | 233.5 | 342.9 | 234.4 | 432.1 | 232.3 | 341.2 | 231.7 | 429.1 |
| `fasta` | 310.7 | 350.3 | 317.9 | 303.5 | 332.1 | 332.9 | 313.2 | 306.4 |
| `k-nucleotide` | 163.6 | 264.3 | 244.6 | 153.8 | 163.0 | 264.2 | 458.1 | 168.3 |
| `reverse-complement` | 71.2 | 98.4 | 86.9 | 63.5 | 71.4 | 97.9 | 85.9 | 65.6 |
| `pidigits` | 116.5 | 112.1 | 106.5 | 105.4 | 115.4 | 111.9 | 107.4 | 106.5 |
| `regex-redux` | 187.5 | 145.3 | 211.7 | 255.1 | 188.2 | 144.3 | 210.3 | 253.8 |
| `json` | 368.7 | 450.2 | 403.6 | 684.9 | 369.3 | 448.7 | 400.7 | 685.5 |
| `hashmap` | 133.2 | 285.2 | 139.2 | 97.8 | 133.6 | 280.0 | 140.5 | 97.9 |
| `sort` | 1125.9 | 596.8 | 168.1 | 426.4 | 1127.6 | 612.8 | 170.7 | 435.1 |
| `ray-tracer` | 155.6 | 156.5 | 194.8 | 201.6 | 159.3 | 159.5 | 174.3 | 226.8 |

| program | C | C++ | Rust | Zig | C native | C++ native | Rust native | Zig native |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `nbody` | 151.8–157.3 | 152.2–157.2 | 133.7–138.5 | 115.1–115.4 | 151.0–180.6 | 151.5–152.2 | 144.7–145.2 | 128.7–130.0 |
| `spectral-norm` | 112.7–116.0 | 113.7–115.7 | 80.2–82.0 | 116.3–118.4 | 112.2–115.9 | 113.6–116.0 | 84.8–85.9 | 112.9–114.8 |
| `fannkuch-redux` | 1615.9–1667.3 | 2161.6–2174.1 | 1881.2–1909.8 | 2077.1–2109.2 | 1741.4–1788.0 | 1949.6–1976.0 | 1677.4–1705.7 | 2103.8–2221.6 |
| `mandelbrot` | 672.0–675.6 | 672.1–676.4 | 703.2–727.1 | 704.1–709.3 | 784.5–787.5 | 784.7–795.2 | 689.0–707.2 | 677.7–680.9 |
| `binary-trees` | 231.5–254.3 | 336.3–353.1 | 230.3–236.1 | 430.7–441.7 | 231.3–241.8 | 334.5–363.8 | 230.3–236.7 | 428.6–430.4 |
| `fasta` | 309.2–313.3 | 349.6–351.0 | 316.6–319.6 | 301.9–315.6 | 330.0–332.9 | 331.3–334.1 | 312.6–314.4 | 305.4–309.0 |
| `k-nucleotide` | 161.8–164.5 | 261.5–265.2 | 242.8–257.1 | 151.1–155.1 | 162.2–164.7 | 262.4–283.2 | 453.9–460.9 | 167.5–170.1 |
| `reverse-complement` | 71.1–73.8 | 97.0–102.8 | 85.0–88.8 | 62.9–65.9 | 70.8–74.1 | 97.2–99.4 | 84.6–87.8 | 64.1–67.3 |
| `pidigits` | 116.0–117.3 | 111.1–112.6 | 106.1–110.7 | 105.1–105.6 | 115.2–116.6 | 111.0–113.4 | 107.0–109.9 | 106.2–107.9 |
| `regex-redux` | 186.3–192.6 | 143.7–146.3 | 211.4–212.4 | 253.3–256.4 | 183.4–189.0 | 142.0–146.9 | 209.5–212.6 | 251.9–267.0 |
| `json` | 362.6–370.4 | 443.1–454.9 | 398.6–412.5 | 681.5–689.7 | 360.4–370.8 | 445.4–454.2 | 392.4–405.4 | 683.0–694.9 |
| `hashmap` | 131.9–134.7 | 279.2–288.6 | 136.3–141.2 | 97.3–99.9 | 132.8–135.7 | 276.8–287.6 | 134.6–141.0 | 97.0–99.4 |
| `sort` | 1120.2–1135.8 | 591.2–628.8 | 166.0–169.8 | 423.7–431.0 | 1124.4–1146.2 | 610.6–615.3 | 168.2–172.1 | 433.2–437.0 |
| `ray-tracer` | 155.0–156.9 | 155.6–158.1 | 194.2–197.5 | 201.4–202.5 | 159.2–160.1 | 159.1–160.5 | 173.6–178.8 | 226.5–228.0 |

Each cell is wall time / instructions:

| program | C++ ÷ C | Rust ÷ C | Zig ÷ C | C native ÷ C | C++ native ÷ C++ | Rust native ÷ Rust | Zig native ÷ Zig |
|---|---:|---:|---:|---:|---:|---:|---:|
| `nbody` | 1.00 / 0.99 | 0.89 / 0.92 | 0.76 / 0.66 | 1.00 / 0.71 | 0.99 / 0.71 | 1.07 / 0.78 | 1.12 / 0.89 |
| `spectral-norm` | 1.02 / 1.00 | 0.71 / 1.14 | 1.03 / 1.14 | 1.00 / 0.86 | 0.99 / 0.93 | 1.05 / 0.60 | 0.97 / 0.86 |
| `fannkuch-redux` | 1.31 / 1.45 | 1.14 / 1.23 | 1.27 / 1.66 | 1.08 / 0.99 | 0.91 / 0.91 | 0.89 / 1.07 | 1.03 / 1.20 |
| `mandelbrot` | 1.00 / 1.00 | 1.05 / 0.96 | 1.05 / 0.91 | 1.17 / 0.77 | 1.17 / 0.77 | 0.98 / 0.70 | 0.96 / 0.71 |
| `binary-trees` | 1.47 / 1.29 | 1.00 / 1.02 | 1.85 / 0.82 | 0.99 / 1.00 | 0.99 / 1.00 | 0.99 / 1.00 | 0.99 / 0.96 |
| `fasta` | 1.13 / 1.93 | 1.02 / 1.62 | 0.98 / 1.15 | 1.07 / 0.97 | 0.95 / 1.00 | 0.99 / 0.98 | 1.01 / 0.95 |
| `k-nucleotide` | 1.62 / 1.44 | 1.50 / 2.50 | 0.94 / 1.07 | 1.00 / 1.00 | 1.00 / 1.00 | 1.87 / 0.96 | 1.09 / 1.17 |
| `reverse-complement` | 1.38 / 2.58 | 1.22 / 1.97 | 0.89 / 0.65 | 1.00 / 1.00 | 1.00 / 1.00 | 0.99 / 1.00 | 1.03 / 0.93 |
| `pidigits` | 0.96 / 1.02 | 0.91 / 0.78 | 0.91 / 0.78 | 0.99 / 1.00 | 1.00 / 1.00 | 1.01 / 0.97 | 1.01 / 0.89 |
| `regex-redux` | 0.77 / 0.75 | 1.13 / 1.68 | 1.36 / 1.61 | 1.00 / 1.00 | 0.99 / 1.00 | 0.99 / 1.00 | 0.99 / 0.99 |
| `json` | 1.22 / 1.02 | 1.09 / 1.02 | 1.86 / 1.03 | 1.00 / 1.00 | 1.00 / 1.00 | 0.99 / 1.00 | 1.00 / 0.98 |
| `hashmap` | 2.14 / 2.20 | 1.05 / 2.55 | 0.73 / 1.42 | 1.00 / 1.01 | 0.98 / 1.00 | 1.01 / 0.94 | 1.00 / 0.97 |
| `sort` | 0.53 / 0.32 | 0.15 / 0.40 | 0.38 / 0.60 | 1.00 / 1.00 | 1.03 / 1.00 | 1.02 / 1.00 | 1.02 / 0.95 |
| `ray-tracer` | 1.01 / 1.00 | 1.25 / 1.39 | 1.30 / 1.39 | 1.02 / 0.80 | 1.02 / 0.78 | 0.89 / 0.74 | 1.12 / 0.72 |
| **geometric mean** | 1.12 / 1.15 | 0.92 / 1.24 | 1.02 / 1.01 | 1.02 / 0.93 | 1.00 / 0.93 | 1.03 / 0.90 | 1.02 / 0.93 |

Instructions, millions:

| program | C | C++ | Rust | Zig | C native | C++ native | Rust native | Zig native |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `nbody` | 2720 | 2687 | 2515 | 1805 | 1925 | 1912 | 1955 | 1600 |
| `spectral-norm` | 2321 | 2323 | 2642 | 2642 | 2001 | 2163 | 1582 | 2283 |
| `fannkuch-redux` | 11843 | 17178 | 14590 | 19693 | 11687 | 15672 | 15680 | 23622 |
| `mandelbrot` | 8865 | 8866 | 8527 | 8026 | 6865 | 6867 | 5931 | 5673 |
| `binary-trees` | 6429 | 8276 | 6552 | 5294 | 6429 | 8276 | 6552 | 5078 |
| `fasta` | 844 | 1632 | 1365 | 967 | 822 | 1632 | 1341 | 915 |
| `k-nucleotide` | 2003 | 2875 | 4999 | 2137 | 2003 | 2875 | 4816 | 2509 |
| `reverse-complement` | 548 | 1415 | 1083 | 354 | 549 | 1416 | 1083 | 328 |
| `pidigits` | 1438 | 1469 | 1125 | 1118 | 1438 | 1469 | 1093 | 1000 |
| `regex-redux` | 2385 | 1791 | 3996 | 3830 | 2385 | 1791 | 3987 | 3810 |
| `json` | 4323 | 4400 | 4417 | 4467 | 4328 | 4403 | 4416 | 4363 |
| `hashmap` | 246 | 541 | 628 | 351 | 249 | 541 | 591 | 340 |
| `sort` | 5883 | 1862 | 2363 | 3523 | 5883 | 1860 | 2361 | 3349 |
| `ray-tracer` | 2528 | 2539 | 3517 | 3504 | 2019 | 1972 | 2619 | 2507 |

Nothing here is about CigarScript; it is the scale the set is on, and the check that the four are doing the same work. Two rows are a library's and not a language's: `sort` is `qsort`, which calls a comparison function for every pair, against three sorts that have theirs built in; `hashmap` and `k-nucleotide` are four hash tables with four hashes (Rust's default is SipHash, made to resist chosen keys; C's table is this set's own). The other differences between the four were not looked into: this page is about the fifth.

## The standard library doing the job

`json` and `regex-redux` are each written twice in CigarScript: with the program's own parser or matcher, as every other side has it, and with `json.parse` and `json.stringify`, or `text.find_all` and `text.replace`. The second is what a CigarScript programmer would write. It is **not the same algorithm** (the parser is the runtime's compiled code), so it is in no ratio above.

| program | own code, ms | library, ms | C, ms | own code, M instructions | library, M instructions | C, M instructions |
|---|---:|---:|---:|---:|---:|---:|
| `json` | 577.0 | 23.1 | 19.2 | 11537 | 263 | 221 |
| `regex-redux` | 991.0 | 5.6 | 18.9 | 25309 | 51.1 | 239 |

## Peak memory

Megabytes, median, from `wait4`. The launcher leaves 128 kB under every reading.

| program | C | C++ | Rust | Zig | CigarScript | CigarScript, types off |
|---|---:|---:|---:|---:|---:|---:|
| `nbody` | 2.0 | 3.7 | 1.9 | 0.5 | 16.4 | 16.4 |
| `spectral-norm` | 2.2 | 3.8 | 2.0 | 0.5 | 14.1 | 14.1 |
| `fannkuch-redux` | 1.6 | 3.7 | 1.9 | 0.5 | 14.0 | 14.0 |
| `mandelbrot` | 1.6 | 3.7 | 1.8 | 0.5 | 14.0 | 14.0 |
| `binary-trees` | 9.9 | 12.1 | 10.2 | 4.7 | 109.8 | 109.8 |
| `fasta` | 1.5 | 3.8 | 1.9 | 0.5 | 14.0 | 14.0 |
| `k-nucleotide` | 20.9 | 14.0 | 22.7 | 18.3 | 62.7 | 62.7 |
| `reverse-complement` | 24.0 | 11.5 | 24.7 | 23.3 | 215.3 | 215.3 |
| `pidigits` | 1.8 | 4.0 | 2.3 | 0.8 | 16.7 | 16.9 |
| `regex-redux` | 1.9 | 4.3 | 2.6 | 1.2 | 63.6 | 59.2 |
| `json` | 22.8 | 24.0 | 23.8 | 20.7 | 160.8 | 162.8 |
| `hashmap` | 76.9 | 47.1 | 55.5 | 54.0 | 330.4 | 330.4 |
| `sort` | 161.3 | 83.4 | 81.8 | 80.5 | 526.1 | 526.1 |
| `ray-tracer` | 2.0 | 3.7 | 1.9 | 0.5 | 16.4 | 16.2 |
| `hello` | 1.3 | 3.6 | 1.9 | 0.5 | 14.0 | 14.0 |

`wait4` counts every page a program has mapped, pages of its own file among them, and a CigarScript program is a file of 19 MB. What one `hello` holds as it ends, in megabytes:

| side | its own memory | pages of its file |
|---|---:|---:|
| C | 0.1 | 1.4 |
| C++ | 0.2 | 3.6 |
| Rust | 0.1 | 1.9 |
| Zig | 0.3 | 0.3 |
| CigarScript | 0.9 | 13.1 |
| CigarScript, types off | 1.0 | 13.1 |

How many pages of a file are mapped is the kernel's doing: it maps at once what lies together in its cache. The same bytes in a file that was written anew can read as half of that or twice it. Its own memory is what a program asked for.

At the full size, the four systems languages:

| program | C | C++ | Rust | Zig |
|---|---:|---:|---:|---:|
| `nbody` | 2.0 | 3.8 | 1.9 | 0.5 |
| `spectral-norm` | 2.2 | 3.8 | 2.0 | 0.5 |
| `fannkuch-redux` | 1.6 | 3.7 | 1.9 | 0.5 |
| `mandelbrot` | 1.6 | 3.7 | 1.8 | 0.5 |
| `binary-trees` | 18.3 | 20.5 | 18.7 | 8.9 |
| `fasta` | 1.5 | 3.8 | 1.9 | 0.5 |
| `k-nucleotide` | 20.9 | 14.0 | 22.7 | 18.3 |
| `reverse-complement` | 77.1 | 35.1 | 77.8 | 76.4 |
| `pidigits` | 1.8 | 4.0 | 2.3 | 0.8 |
| `regex-redux` | 7.7 | 10.4 | 8.9 | 6.8 |
| `json` | 377.7 | 386.8 | 427.5 | 391.5 |
| `hashmap` | 76.9 | 47.1 | 55.5 | 54.0 |
| `sort` | 161.3 | 83.4 | 81.8 | 80.5 |
| `ray-tracer` | 1.9 | 3.7 | 1.8 | 0.5 |

**Where CigarScript's comes from.** `hello` is the floor of every CigarScript program: 0.9 MB of the runtime's own and the rest pages of the file; the systems languages' `hello` is the floor of theirs. Above that floor: every value in a list is sixteen bytes, a whole number included (cig-compile's decision 0015); `xs.sort()` gives a second list beside the first; and a text cannot be changed in place, so the programs that build a text or turn one round (`fasta`, `reverse-complement`, `regex-redux`, `json`) hold it as a list of one-letter texts, sixteen bytes and more for each letter the others hold in one. A record is a map. otmof-ops/cig-compile#35

## Start-up

`hello`, 200 runs a side: wall time from before the fork until the child is reaped, microseconds; the instructions of one run (the launcher's taken off); and the system calls of one run.

| side | median, us | p10–p90, us | instructions, M | system calls | peak, MB | runs |
|---|---:|---:|---:|---:|---:|---:|
| C | 220 | 204–306 | 0.10 | 34 | 1.3 | 200 |
| C++ | 495 | 459–567 | 1.74 | 64 | 3.6 | 200 |
| Rust | 323 | 278–384 | 0.24 | 61 | 1.9 | 200 |
| Zig | 173 | 166–260 | 0.03 | 12 | 0.5 | 200 |
| CigarScript | 644 | 612–849 | 1.19 | 204 | 14.0 | 200 |
| CigarScript, types off | 629 | 606–727 | 1.19 | 204 | 14.0 | 200 |
| C native | 235 | 213–383 | 0.10 | 34 | 1.3 | 200 |
| C++ native | 525 | 472–623 | 1.74 | 64 | 3.6 | 200 |
| Rust native | 340 | 282–524 | 0.24 | 61 | 1.8 | 200 |
| Zig native | 169 | 166–181 | 0.01 | 12 | 0.6 | 200 |

`hello` has no machine code of its own in CigarScript. What a program with a loop does once, its start included, falls out of the loop-turn measurement above (millions of instructions; for `nbody` it also holds two sums over the bodies, for the others a little more than the start):

| program | C | Rust | CigarScript, types off | CigarScript |
|---|---:|---:|---:|---:|
| `nbody` | 0.14 | 0.24 | 2.79 | 2.21 |
| `spectral-norm` | 0.17 | 0.31 | 2.19 | 2.15 |
| `mandelbrot` | 0.10 | 0.24 | 1.47 | 1.46 |

**Where CigarScript's comes from.** A CigarScript program is cig's runtime: before the first line of the program runs, it finds the program after the runtime in its own file, checks the program's hashes (its machine code among them: a SHA-256 over all of it at every start, about three instructions a byte by cig-compile's own count, `docs/research/data/plan-costs`), verifies the bytecode it is about to run, and looks at its home; when the program ends it writes a run record. The systems languages map a file and call `main`. The system-calls column is the part of that the kernel sees. The run records also grow: each of the 200 runs adds one to the scratch home, as a person's runs do. otmof-ops/cig-compile#36

## Size

The program file after `strip`, kilobytes. A CigarScript program cannot be stripped (the program is after the runtime, and `strip` would cut it off), so its size is as built.

| program | C | C++ | Rust | Zig | CigarScript | CigarScript, types off |
|---|---:|---:|---:|---:|---:|---:|
| `nbody` | 14 | 14 | 298 | 509 | 19204 | 19200 |
| `spectral-norm` | 14 | 15 | 294 | 509 | 19111 | 19108 |
| `fannkuch-redux` | 14 | 15 | 293 | 506 | 19111 | 19104 |
| `mandelbrot` | 14 | 14 | 294 | 507 | 19090 | 19089 |
| `binary-trees` | 19 | 35 | 293 | 508 | 19091 | 19089 |
| `fasta` | 14 | 19 | 302 | 505 | 19101 | 19096 |
| `k-nucleotide` | 14 | 27 | 321 | 526 | 19080 | 19080 |
| `reverse-complement` | 14 | 15 | 303 | 510 | 19080 | 19080 |
| `pidigits` | 19 | 23 | 297 | 513 | 19137 | 19132 |
| `regex-redux` | 15 | 23 | 305 | 520 | 19107 | 19099 |
| `json` | 23 | 39 | 311 | 531 | 19238 | 19232 |
| `hashmap` | 14 | 15 | 305 | 510 | 19101 | 19097 |
| `sort` | 14 | 15 | 296 | 517 | 19083 | 19082 |
| `ray-tracer` | 19 | 19 | 297 | 509 | 19181 | 19131 |
| `hello` | 14 | 14 | 288 | 503 | 19079 | 19079 |
| `tail` | 14 | 19 | 301 | 509 | 19085 | 19084 |

What a CigarScript program adds to the runtime it is written after, kilobytes:

| program | CigarScript | CigarScript, types off |
|---|---:|---:|
| `nbody` | 195 | 191 |
| `spectral-norm` | 102 | 99 |
| `fannkuch-redux` | 102 | 95 |
| `mandelbrot` | 81 | 80 |
| `binary-trees` | 82 | 80 |
| `fasta` | 92 | 87 |
| `k-nucleotide` | 71 | 71 |
| `reverse-complement` | 71 | 70 |
| `pidigits` | 128 | 123 |
| `regex-redux` | 98 | 89 |
| `json` | 229 | 223 |
| `hashmap` | 92 | 88 |
| `sort` | 74 | 73 |
| `ray-tracer` | 172 | 122 |
| `hello` | 69 | 69 |
| `tail` | 76 | 75 |

**Where it comes from.** The runtime is 19009 kB and every program carries the whole of it, whatever it uses; the table above is all that is the program's own: its bytecode, its machine code, the functions the lowering adds, and the file as written (a program shows a run-time error's place from it, `docs/LANGUAGE.md`). C and C++ are small because their libraries are not in the file; Rust carries its standard library, Zig carries everything it uses. otmof-ops/cig-compile#36

## Build time

Wall time of the compiler for a clean build, milliseconds (the quicker of two). Zig's own runtime pieces are in its cache already (a first use of Zig pays for them once); rustc's standard library comes compiled.

| program | C | C++ | Rust | Zig | CigarScript | CigarScript, types off |
|---|---:|---:|---:|---:|---:|---:|
| `nbody` | 80.4 | 288.2 | 1431.9 | 7462.1 | 73.4 | 75.2 |
| `spectral-norm` | 74.5 | 310.2 | 1430.9 | 7419.9 | 63.0 | 64.1 |
| `fannkuch-redux` | 63.1 | 329.1 | 1431.6 | 7465.7 | 62.0 | 59.9 |
| `mandelbrot` | 53.0 | 218.9 | 1410.3 | 7357.8 | 54.0 | 64.3 |
| `binary-trees` | 113.3 | 452.5 | 1419.8 | 7375.8 | 54.2 | 53.8 |
| `fasta` | 68.0 | 330.2 | 1462.0 | 7456.5 | 63.3 | 51.6 |
| `k-nucleotide` | 88.7 | 486.8 | 1642.4 | 8064.6 | 56.4 | 49.0 |
| `reverse-complement` | 58.7 | 295.9 | 1475.1 | 7549.6 | 54.8 | 58.1 |
| `pidigits` | 128.3 | 419.6 | 1484.3 | 7608.7 | 68.6 | 69.6 |
| `regex-redux` | 99.6 | 392.6 | 1481.3 | 7644.7 | 69.9 | 63.2 |
| `json` | 180.5 | 724.7 | 1538.7 | 7750.2 | 80.1 | 82.8 |
| `hashmap` | 72.4 | 307.9 | 1534.3 | 7596.2 | 62.7 | 72.8 |
| `sort` | 50.6 | 323.6 | 1470.5 | 7755.2 | 52.5 | 54.1 |
| `ray-tracer` | 119.7 | 344.5 | 1425.6 | 7393.0 | 79.2 | 66.3 |
| `hello` | 41.1 | 210.5 | 1395.9 | 7504.2 | 47.4 | 50.1 |
| `tail` | 55.4 | 319.4 | 1475.0 | 7518.4 | 55.9 | 49.0 |
| **all sixteen** | 1347.4 | 5754.5 | 23509.6 | 120922.6 | 997.4 | 983.9 |

A clean build / a build after one line is added, for three programs:

| program | C | C++ | Rust | Zig | CigarScript | CigarScript, types off |
|---|---:|---:|---:|---:|---:|---:|
| `hello` | 41.1 / 38.5 | 210.5 / 209.7 | 1395.9 / 1397.3 | 7504.2 / 7442.5 | 47.4 / 54.0 | 50.1 / 49.6 |
| `nbody` | 80.4 / 80.8 | 288.2 / 288.6 | 1431.9 / 1470.3 | 7462.1 / 7575.5 | 73.4 / 81.1 | 75.2 / 73.4 |
| `json` | 180.5 / 184.6 | 724.7 / 726.0 | 1538.7 / 1532.6 | 7750.2 / 7882.2 | 80.1 / 158.9 | 82.8 / 87.8 |

CigarScript's build is short because cigcompile does not compile a runtime: it lowers the program, makes its machine code and appends both. The other side of that is the size table.

## The same bytes twice

Each program built twice, the two files compared.

| side | built twice | same bytes |
|---|---:|---:|
| C | 16 | 16 |
| C++ | 16 | 16 |
| Rust | 16 | 16 |
| Zig | 16 | 16 |
| CigarScript | 16 | 16 |
| CigarScript, types off | 16 | 16 |

This is one machine and one folder. "The same bytes on every machine" is a wider claim, and this run does not test it.

## SIMD

Packed arithmetic instructions in each program's own functions (`SPEC.md` B5), at the baseline and built for this machine. `wide` counts those on 256-bit registers or wider.

| program | C | C++ | Rust | Zig | C native | C++ native | Rust native | Zig native |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `nbody` | 38 | 38 | 194 | 41 | 38 | 38 | 163 (48 wide) | 39 |
| `spectral-norm` | 2 | 2 | 24 | 0 | 4 (2 wide) | 4 (2 wide) | 81 (77 wide) | 0 |
| `fannkuch-redux` | 0 | 1 | 2 | 0 | 0 | 1 (1 wide) | 5 (5 wide) | 0 |
| `mandelbrot` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `binary-trees` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `fasta` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `k-nucleotide` | 0 | 0 | 15 | 3 | 0 | 0 | 23 (12 wide) | 0 |
| `reverse-complement` | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 0 |
| `pidigits` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `regex-redux` | 16 | 0 | 0 | 0 | 8 (8 wide) | 0 | 1 | 0 |
| `json` | 0 | 0 | 0 | 0 | 0 | 0 | 3 | 1 |
| `hashmap` | 0 | 0 | 15 | 0 | 0 | 0 | 15 | 0 |
| `sort` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 81 |
| `ray-tracer` | 18 | 18 | 16 | 51 | 18 | 18 | 15 | 39 |

CigarScript is not in this table: its machine code is in the appended program, not in the file's text, so `objdump` does not see it. The back end that made every program here, cig Flint, has no vectorizer, and its instruction table has only the scalar forms (`addsd`, `mulsd`, `sqrtsd`; cig-compile's `crates/cig-codegen/src/flint/x64.rs`). That is a reading of its source, not a count; the count is owed. otmof-ops/cig-compile#177

## The tail

`tail`: equal small requests, each building a list of 32 texts, summing them, and answering with one line. The time from one answer to the next, microseconds, the first 1,000 left out. `launch` reads the answers on a second core without sleeping.

| side | requests | median, us | p99, us | p99.9, us | longest, us | answers read two at once |
|---|---:|---:|---:|---:|---:|---:|
| C | 100000 | 1.4 | 1.7 | 2.9 | 44.9 | 162 |
| C++ | 100000 | 1.1 | 1.5 | 2.2 | 19.7 | 448 |
| Rust | 100000 | 1.3 | 1.7 | 3.2 | 24.9 | 46 |
| Zig | 100000 | 2.0 | 2.2 | 3.0 | 67.2 | 156 |
| CigarScript | 100000 | 2.4 | 2.8 | 4.4 | 614.9 | 64 |
| CigarScript, types off | 100000 | 2.4 | 2.9 | 4.3 | 67.7 | 68 |

The last column says how often the reader fell behind (two answers arrived in one read, so one gap is long and the next is zero). Where it is near zero the percentiles are the programs'; where it is in the thousands they are this machine's other work as much as the programs', and only the median carries. otmof-ops/cig-compile#178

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
