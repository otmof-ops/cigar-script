<!-- SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script) -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# 0004: What generic code does with proven values is proven

- Status: accepted
- Date: 2026-12-27
- Issue: otmof-ops/cig-script#388; rests on [0003](0003-checks-at-boundaries.md)
- Related: [`src/typeck/mod.rs`](../../src/typeck/mod.rs) (`told`, `Doubt`, `module_call`), [`src/typeck/alone.rs`](../../src/typeck/alone.rs), [`src/lower/shapes.rs`](../../src/lower/shapes.rs) (`endless`)

## Context

Decision 0003 leaves out every check that is proven, on one condition: nowhere in the whole program is something written that the checker can't follow (its point 6). One such write, and every check stays.

Twelve programs of Are We Fast Yet were written in CigScript and in CigarScript for otmof-ops/cig-script#388. Compiled, the typed one executed 2.6 to 12.7 times the instructions of its untyped twin in eight of the twelve. The eight had 24 writes between them that the checker couldn't follow, and all 24 were ordinary:

- a value of a type parameter put into a list of it (`pull append<T>(v: Vector<T>, x: T) { v.items.push(x) }`), since nothing about a `T` was proven;
- what a function gives that was handed over (`out.push(f(x))`), and what such a function is called with;
- a write into a list nobody typed (`roll out = []`, `out.push(x)`).

So a program with one generic container was checked everywhere, in every loop. This record says how each of these is followed.

## The decision

### 1. A call says what a type parameter is, if its arguments prove it

Inside a generic function a `T` is a type like any other: a value typed `T` is proven to be one, and may go wherever a `T` is wanted. The function knows nothing else of it, so it can do nothing wrong with it.

What a `T` is, each call says. The checker takes it from the arguments whose type names it, if each of them is proven (`told`). Then the call is sound: the function writes only `Int`s into the caller's `List<Int>`, and what it gives back is of the type its signature says with the `Int` put in. A call that isn't sound, of a function that may write into something of the caller's, keeps every check.

A type parameter nobody told is of no type at all if no value of it can come from anywhere (an empty list's). It is of any type if a function that was handed over may give one.

### 2. What is handed over is held to its signature from both sides

A parameter that is itself a function, `f: (T) -> U`, is a contract with two ends, and each end can be broken by somebody else:

- **What it is called with.** The function it was handed to has it in its hands. If all that does is call it with values proven to be of the types it takes, or hand it on to another function that keeps to the same, then a `pack` written there has proven parameters, and a named function goes itself, and not its door. As soon as it does anything else with it (puts it in a field, gives it back), nothing of that is believed. cig's own `map`, `filter`, `each`, `any`, `all`, `find`, `sort_by` and `reduce` do no more than that either: they call what they are handed with the items of the list.
- **What it gives.** Whoever hands it over knows that. The function that calls it takes `f(x)` for a proven `U` only if every call in the file hands over a function that is proven to give one: a `pack` whose every way out is proven, a function with a written result (which tests its own), a parameter that is held to the same. One call that can't promise it, a use of the function as a value, an assignment to `f`, or a `pub` in front of the function, and `f(x)` is tested where it is used, as before.

Where the result is only a type parameter (`U`, `U?`), the function that calls `f` never looks at what comes back, so nothing has to be promised. What isn't proven then is what the outer call gives, in the one place where it does: `stick n: List<Int> = mapped(xs, pack(x) => parsed(x))` keeps the check on `n`, and the rest of the program none.

### 3. A doubt is found once and believed by everybody

These rules lean on each other: a function is honest about its parameter only if the function it hands it to is. The checker begins by believing all of it and looks for what speaks against it. Each doubt is written down (`Doubt`), and the file is gone through again without that belief, until a pass finds nothing new. There are only so many doubts and none is taken back, so that ends. A doubt nobody leaned on costs no pass.

### 4. A proven call goes past the door, into another file too

A call with every argument proven goes to the function itself. That held inside a file, for functions without type parameters. Now it holds for those with them, and for the functions of another file. For each function it exports a file says which parameters it only calls, and whether its result is proven. Where checks are left out, a module gives its functions twice: behind their doors, which is what `plan` is to the program that uses it, and themselves, which only a proven call reaches.

### 5. A record is put together without a test

A record written out with every field proven, or checked where it is given, has nothing left to test. In the record's own order it is written as the map it is, with type parameters too. In another order, or with a field left to its default, `_cg_put_Name` puts it in order. The constructor, which tests every field, stays for what a program makes from data nobody checked.

### 6. A value that may have no end is never walked

Where checks are left out, a check that stays looks at the whole value (0003, point 8). A tree whose nodes know their parent has no last part, and a line of 5,000 records is deeper than calls go. Both ended in `E506: call depth exceeded`, a correct program stopped by a check it had passed.

A type that can hold another of its own kind, by any way, is *endless* (`shapes::endless`). A program in which a check of such a type would stay keeps every check, where a record is tested by its name. With the rules above that is rare: it takes a tree that comes out of an `Any`. The door of an exported function counts only for a program that goes through it.

### 7. What nobody else has may be written into

A write into a list of `Any` makes nothing false of that list. It is refused because the same list can have another name that says `List<Int>`. A list the code itself has just made, and has given to nobody yet, has no other name (`src/typeck/alone.rs`):

```
roll out = []
for line in lines { out.push(line.trim()) }
snuff out
```

Until the write, `out` may be read, written into and given back at the end. Handing it over, putting it anywhere, or naming it in a function that can run at any time gives it away. The order of the text is the order things happen in, but for a loop, where the end of one turn comes before the next, and a `finally`, which comes after the `snuff`. A `pack` may write into it where it is handed to a function that only calls it (point 2).

## What was wrong, and is mended with this

- `xs.extend(ys)` and `m.inc(key)` write into the list or the map they are called on, and the checker didn't know them: a text could get into a `List<Int>` that way, and no check found it. A test now asks cig for every method it has.
- A check of a function type (`stick f: (Int) -> Int = value`), and the door of a function that takes one, tested nothing where checks are left out.
- Rings, long lines and trees at a check, as said under 6.

## How it is held

- **Random programs in which some values are not what their type says** (`tests/common/slipped.rs`): a text comes in through an `Any` and goes on by every way named here, in one file and with half of the program in another. Each is run with its proven checks left out, and once more with every one of them kept as a check that must not fail. Both have to print the same and end the same.
- **Programs written by hand,** one for each way around a type, and one for each rule that lets a check go.
- **Mistakes planted in the checker,** one at a time, each found by one of these.

## Measurement

The twelve public programs of Are We Fast Yet (otmof-ops/cig-script, `bench/field/programs/awfy`), user instructions, median of three, x86-64, one performance core, 2026-12-27. The first two columns hold the compiled program against its CigScript twin, built by the same cigcompile: 1.00 is what the untyped program takes.

| program | compiled, before | after | after / before | `cigar run`, after / before |
|---|---:|---:|---:|---:|
| Sieve | 10.61 | 0.96 | 0.09 | 0.31 |
| Queens | 8.91 | 1.00 | 0.11 | 0.38 |
| Towers | 10.54 | 0.93 | 0.09 | 0.13 |
| Bounce | 2.59 | 0.94 | 0.36 | 0.46 |
| List | 1.02 | 1.02 | 1.00 | 1.00 |
| Storage | 5.53 | 1.05 | 0.19 | 0.25 |
| Permute | 1.00 | 0.99 | 1.00 | 1.01 |
| Json | 2.81 | 1.01 | 0.36 | 0.43 |
| Havlak | 9.61 | 1.01 | 0.11 | 0.10 |
| CD | 12.71 | 1.76 | 0.14 | 0.17 |
| NBody | 0.85 | 0.81 | 0.95 | 1.01 |
| Mandelbrot | 0.29 | 0.29 | 1.00 | 1.03 |
| **all, geometric mean** | **3.21** | **0.92** | **0.29** | **0.39** |

CD keeps 1.76 for one reason: its tree holds a comparison function in a field, so that function goes by its door, and the door tests a whole record at each comparison. Called without it the program takes 0.87. With the test that reads the fields (0003) it takes 1.07.

`cigar check` does more work on a small file (5 % more for `derive-json.cigar`) and less on one that kept every check before, which was lowered twice (CD 0.71, Havlak 0.76, Json 0.73).

## What else there was

- **A copy of a generic function for each type it is called with.** It proves the same things and makes more text, more to check and more to compile. A back end that wants one can make it.
- **A check at the write instead of every check kept.** `xs.push(parsed.n)` into a `List<Int>` could be tested right there, and no such write would cost the rest of the program anything. But a program that writes a text there and never reads it as a number runs today, and would stop. That changes what the language does, so it is a question of its own.
- **To follow a list of `Any` through the whole program,** and to keep the checks only of the types it meets. Every conversion has to be found for that, and one that is missed is a check silently gone. Point 7 asks less and is told by the text of one function.

## What stays

- A program keeps every check when a value nobody has proven is written into something typed, or something typed is written into through an `Any`.
- A module's functions are reached through a table, which costs a look into a map at each call.
