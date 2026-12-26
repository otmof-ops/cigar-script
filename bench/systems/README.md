# The systems set

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

The same sixteen programs in CigarScript, Rust, C, C++ and Zig, one algorithm each, with a kit that builds every side, checks every output and measures every metric otmof-ops/cigar-script#49 names. `SPEC.md` says what is compared, why it is fair, and how every number is made. The last run's paper is [Systems speed](../../docs/systems-speed.md).

| file | what it is |
|---|---|
| `programs/NAME.{c,cpp,rs,zig,cigar}` | the programs; `json-lib.cigar` and `regex-redux-lib.cigar` do two of the jobs with CigarScript's standard library |
| `run.py` | builds, checks, measures; writes `rows.jsonl`, one JSON object a measurement. Parts are asked for by name |
| `launch.c`, `floor.c` | what starts every measured program, and the program that measures the launcher itself |
| `limited.sh` | the memory and time limit every program under test runs under, by `systemd-run` |
| `probes/hashmap-phases.cigar` | `hashmap.cigar` stopped after each of its three phases, for the `phases` part |
| `untype.py` | makes the `cig-untyped` side: a `.cigar` program with its written types taken off |
| `make-json.py` | makes the input of `json`, the same bytes on every machine |
| `report.py` | every number from the rows (`numbers.json`), and the paper from its template |
| `check.py` | computes every number again, without `report.py`'s code, and holds the paper to them |
| `systems-speed.template.md` | the paper's words, with `{{table:NAME}}` and `{{key}}` where numbers go |
| `run-and-render.sh` | all of the above in one command |
| `results/NAME/` | a run's `rows.jsonl` and `numbers.json` |

## A run

It needs systemd, `gcc`, `g++`, `strip`, `objdump`, `strace`, `perf` with `sudo -n`, the pinned `rustc`, a Zig release, and `cig`, `cigar` and `cigcompile` in one folder. The run goes in a folder outside the home, so no row carries a home path.

```sh
bench/systems/run-and-render.sh first /var/tmp/systems-run /path/to/bin /path/to/zig \
    ~/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin/rustc
```

That is `run.py ... all`, the rows copied to `results/first/`, `report.py` (the numbers, and `docs/systems-speed.md` from the template) and `check.py` (all of it again); it ends 0 only when `check.py` finds no difference. The three by hand:

```sh
R=/var/tmp/systems-run
python3 bench/systems/run.py --out $R --cig-bin /path/to/bin --zig /path/to/zig --rustc /path/to/rustc all
python3 bench/systems/report.py --rows $R/rows.jsonl --numbers $R/numbers.json \
    --render bench/systems/systems-speed.template.md docs/systems-speed.md
python3 bench/systems/check.py --rows $R/rows.jsonl --numbers $R/numbers.json \
    --render bench/systems/systems-speed.template.md docs/systems-speed.md
```

A `cigcompile` built from a commit pins a cig that may not be released: name that cig with `--runtime /path/to/cig`, or its programs run on the last release and get no native code.

`all` is `tools build inputs expect check floor time count startup calls held tail simd costs phases`, and any of them can be asked for alone (`run.py --out $R time --only nbody,json --rounds 3`): rows are appended, and `SPEC.md` B1 says which row of a key counts. `--rustc` is the real compiler, not rustup's proxy: the proxy picks its toolchain from the working directory.

The machine has to be quiet for the times to mean anything; the instruction counts do not mind. `run.py` writes the load average into every round's rows, and the paper prints the lowest and the highest. Every round and every build records the machine's power profile too: a laptop in `power-saver` runs all of this and says nothing.

## Which number comes from which part

| the paper's table | part of `run.py` |
|---|---|
| times, spreads, memory | `time`; `held` (what `hello` holds as it ends, its own memory apart from its file) |
| instructions, and every ratio by instructions | `count` (and `floor`) |
| start-up | `startup`, `calls` (the system calls of one `hello`), `costs` (what a program with a loop does once) |
| size, what a program adds to the runtime, build time, same bytes, how much became native code and why none did | `build` |
| SIMD | `simd` |
| the tail | `tail` |
| a loop turn, the step budget | `costs` |
| `hashmap` phase by phase | `phases` |
| conditions | every part writes them |

## Adding a program

Write it in all five languages with one algorithm, give it a row in `run.py`'s `SIZES` and in `SPEC.md` A1 and B2, and in `report.py`'s and `check.py`'s lists. Its expected output is whatever its C and Rust versions agree on; nothing is stored.

## A dry run

`run.py --sizes FILE` takes its sizes from a JSON file (`{"nbody": {"small": 2000, "full": 20000}, ...}`; a program the file does not name keeps its own), and `--only` and `--sides` cut the set down. A program that reads a FASTA file needs `fasta` named beside it in `--only`: `inputs` ends with an error when the program that writes the file is not built or writes nothing. With `--rounds 2 --runs 20` the whole chain, the page included, is a few minutes plus the compilers' time. Its numbers mean nothing; it shows that every part still runs and that `check.py` still agrees.

## The issues' numbers

The template names the issue that holds each loss as `{{issue:NAME}}`. `report.py` and `check.py` fill those from `--issues FILE`, a JSON object (`{"start-up": "otmof-ops/cig-compile#36", ...}`); `run-and-render.sh` passes `bench/systems/issues.json` when it is there. Without a file the places stay as they are written, braces and all, so a page made before its issues exist cannot be taken for a finished one. The names: `native-whole`, `native-loops`, `map-keys`, `peak-memory`, `start-up`, `size`, `tail`, `simd`.

## A run beside an earlier one

`report.py` and `check.py` take `--earlier NAME NUMBERS.json`, and the template may then quote that run as `{{earlier:NAME:KEY}}`. `run-and-render.sh` passes `results/before/numbers.json` when it is there, and the template's table `changed` needs it: `results/before/` is the set's first run (2026-12-26).
