<!-- SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script) -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# 0003: A declared type is checked at a boundary, and nowhere else

- Status: accepted
- Date: 2026-12-26
- Issue: otmof-ops/cig-compile#34 ("Declared types"), otmof-ops/cig-script#339 (step C3); rests on otmof-ops/cigar-script#22
- Taken further by [0004](0004-generic-code-is-proven-too.md): generic code, calls into another file (4), writes into a list of `Any` (6), and values that have no end (8)
- Amended by [0005](0005-what-goes-in-is-tested-in-front.md): a value that isn't proven is tested where it goes in (6)

## Context

Every typed function checked each parameter and its result on every call:
a descriptor of the type was built as a map, `_cg_fits` was called, and a
list was walked. A function written for safety ran 66 to 270 times slower
than the same function without its types, under `cigar run` and compiled.

The checks were there because the checker was not sound: a checked program
could still hand a text to an `Int` parameter. #22 closed those holes, so
the type of a value is now known by the checker, or it was checked on its
way in. That is gradual typing's own rule, and this record says how it is
held here.

## Decision

1. **Inside checked code nothing is checked. A check stands where a value
   the checker cannot prove meets a declared type.**
2. **Proven is more than the static type.** A value is proven when it comes
   from the checker's own rules over checked code: a literal, a proven name,
   arithmetic, a call of a function with a declared result, a record written
   out, a read of a proven list, map or record (cig raises an error for a
   missing key or an index past the end; it never gives `null`), and the few
   built-ins whose result cig fixes (`len`, `upper`, `contains`, ...). What
   any other built-in gives back is a type on the word of the checker's
   table; the guard that tested the word is the one being left out, so such
   a value is checked where it meets a type.
   **A name is what it is where it stands.** A function reads what the
   blocks around it hold when it is called, and one of them can bring a name
   further down than the function is written, or a `pull` can be called
   before a line above it has run. Until then the name is a built-in's, an
   outer variable's or another function's. Nothing such a name gives is
   proven; its static type stays that of the one the checker sees. A
   function is the one in the nearest block around, and two functions of one
   name keep their guards. The ownership check and the table of what each
   function writes ask the same way: by where the name stands, a variable
   before a function, and by the name alone only for what the lowering
   wrote. A built-in's name is cig's wherever no block around brings a
   function or a variable of that name. A map whose values can be functions is asked for
   its own before cig's method of that name, so what its methods give is not
   proven, and neither is a result whose type names a type parameter, nor
   what a loop reads out of a set or a keyed map, which no test at run time
   sees into.
3. **A direct call from checked code** has each argument proven, or checked
   at the call, on the caller's line. The function itself has no guards.
4. **The door.** A function reached by code that is not checked against its
   signature (named as a value, called with type parameters) is reached
   through `__cg_door_f`, which checks each parameter and calls it. The door
   is written before the function on the function's own line, so its
   `E1210` is on the line of the `pull`, where the guard's was. It exists
   only when something needs it.
5. **A plain type is tested in place.** `Int`, `Float`, `Bool`, `Text`,
   `Null` and their optionals are tested with `type_of`, with no descriptor
   and no call unless the value does not fit. A file that gives the name
   `type_of` to something of its own inside a function keeps the call, to
   a helper that stands outside every function and asks cig's. At a file's
   top level the name would be the one the helpers ask, and every check
   would say what the file makes it say: there it is refused at medium and
   full (`E1105`). Of the other built-ins the helpers call (`str`, `repr`,
   `len`, and the modules `json` and `fs`), a file's own changes what a
   message says or what `measure` gives, and no check's answer.
6. **A program that writes where the checker cannot follow keeps every
   check.** A typed list can come to hold what its type does not say by a
   write through an `Any`, or into a list or map of `Any`, that is another
   name for it. A program that does that, or uses a mild module, is lowered
   with every check where it was before this record. (There was a second way
   until 2026-12-30: a value that is not proven, put into a typed list, map
   or field. It is tested right there now, 0005.)
7. **The audit.** The lowering can also keep every check it leaves out, as a
   check that coughs `E1299 a check that was left out would have failed`.
   The tests run every program of the suites, and random well-typed
   programs, both ways: the same output, the same end, and never `E1299`.
   `E1299` is a code for the tests; no released program carries it.

8. **A check that stays looks at the whole value.** A record and an enum
   are maps with a tag, and a map with the tag and anything under it is
   not one. Where checks are left out, the check of a record tests every
   declared field against its type and refuses a missing or an extra one;
   the check of an enum tests its variant and what the variant carries;
   the arguments of a generic type are part of the descriptor
   (`Box<Int>`), and a field declared `T` is tested against them. The
   lowered text has one function for each record and enum of the program
   (`_cg_in_<Name>`), written with the program so that a module's types
   are in it, and the prelude's test by name (`_cg_named_record`) is
   turned into the whole test (`_cg_whole_record`) by the same edits that
   leave the proven checks out. A program that keeps every check keeps the
   test by name: it believes nothing a check let through. The helpers read
   a map by its keys (`for k in v`, `v[k]`): a map that holds a function
   called `has` answers `v.has(...)` itself. So that the checker's own
   belief matches the test: a `Box<Any>` does not prove a `Box<Int>`; a
   variant made with proven parts is the whole enum for any value of the
   parameters it does not use (`Ok(1)` is a `Result<Int, E>`); what a
   pattern takes out of a matched value is as proven as that value.

9. **A function that writes no result has a proven one where every way out
   gives the same thing.** Each `snuff` of the function's own body (not of a
   function written inside it) is a way out: a value proven to be a `T`, or
   a call of another such function or of itself. The function gives a `T`
   where every way out is a proven `T` or a call of a function that gives
   one; it starts from the ways out that need no call, and a function with
   none, or with two that differ by more than a null, has nothing proven.
   That is sound because a value that comes back was made by a way out that
   needed no call. A body that can fall off its end gives null there, and a
   `T` beside a null is a `T?`: for the function, and for every function
   that hands its result on, since what one takes over from another is the
   other's result as it is told (`T` is less than `T?`, and `T?` less than
   nothing proven). Whether a body can fall off its end is the question
   `E1217` asks of a written result, and it has to be answered right for
   both: an arm of a `match` whose body ends in an `if` with no `else` can,
   and so can a body that ends in a call of a function the file itself
   calls `exit`. The types that count are the ones a test can
   tell (no `Any`, no type parameter, no function). Left alone: a function
   with type parameters, a method of an `impl`, a call through a value, and
   a name that can mean something else where the call stands. What is found
   only leaves checks out: the call's type stays `Any`, so nothing is
   refused that was accepted, and no message names a type nobody wrote. A
   program that keeps every check keeps these too, and the audit keeps each
   as a check that must not fail. The file is checked once more for each
   round of findings (a function whose way out is a name that holds another
   function's result is found a round later).

## Options considered

| option | pros | cons |
|---|---|---|
| check everything at every call (before) | needs no sound checker | 66 to 270 times slower; the checker's work is done twice, at run time |
| trust the static type alone | simplest; nothing is ever checked inside | the checker's table of built-ins becomes part of the trusted base, with no test left for it |
| the door left out wherever the value's static type is a fitting function type | no extra call through a typed function value | a typed function value can still flow into an `Any` later; every such conversion would have to be guarded, and one missed is a function with no guard called with anything |
| a set of the types that are ever converted to `Any`, with each read through one checked | a program that mixes typed lists and lists of `Any` keeps most eliminations | every conversion and every form of read has to be found, or a check is silently missing; and a list that came from an `Any` is another name for it without its type ever being "converted to `Any`", so the set is not enough as stated |
| **one switch for the whole program (decision 6)** | sound without knowing which conversions happened; nothing to find | a program with `roll out = []` / `out.push(x)` beside its typed functions keeps every check |

## Measurement

Compiled by cigcompile (cig 1.26.0, x86-64, one P-core), user instructions,
`perf stat -e cpu_core/instructions/u`, 2026-12-26:

| | before | after | the same program without its types |
|---|---:|---:|---:|
| `pull fib(n: Int) -> Int`, `fib(20)` | 105,795,376 | 1,920,700 | 1,589,017 |
| 32 numbers read through `pull at(xs: List<Int>, i: Int) -> Int`, 200 times | 428,198,567 | 1,649,596 | 1,267,421 |

Without its guards `fib` compiles to native code (stage c); with them it
was a bytecode program (stage b).

Of the 88 programs of `tests/corpus/run` and `tests/corpus/runtime`, 80 are
lowered with checks left out and 8 keep every check (decision 6); 119 checks
remain in their texts, each at a boundary. The 71 programs of
`tests/corpus/run` take 15,016 steps in all where they took 17,086 (cig's
own count, found with `--max-steps`); 41 of them take fewer, none more.

`cigar check` does more work to decide this: on
`tests/corpus/run/derive-json.cigar`, the largest file of the suites, 29.39 M
user instructions where it was 28.04 M (4.8 % more).

The audit, on the same day: 208 programs of the suites, 437 checks left out
in 114 of them, none failed; 2,000 random well-typed programs, 41,676 checks left out, none
failed; three wrong eliminations planted in the checker one at a time (an
`Any` taken as proof, decision 6 ignored, no check at the call) were each
found.

Looking inside (decision 8), compiled the same way, a value sent through an
`Any` and back into its type in a loop, the test by name against the whole
test: a record of three numbers 2,342 M against 3,422 M user instructions
for 200,000 turns (1.46); an enum's variant with two numbers 4,172 M against
5,901 M (1.41); a record that holds a list of ten records 223 M against
2,138 M for 20,000 turns (9.6: the walk grows with the value, where the name
was one read). A value that stays inside checked code is never walked: a
variant made of proven parts is written out as the map its constructor
makes, since the constructor's own check of what it is handed would walk
every child of a tree at every node (the typed JSON reader of the systems
set took 128.8 M instructions with the constructor and 73.0 M without; 86.2 M
before this decision). Code without written types must not pay for the walk
either: a tree built by `pull build(depth)`, which writes no result, took
10.3 G instructions with the test by name and 53.4 G with the whole test,
each `Node { left: build(..), right: build(..) }` walking both subtrees. So
the result of such a function is found (decision 9), and the same program
takes 2.25 G, as its typed twin does.

Since 2026-12-27 the check calls its type's test by name and reads the
fields, where it built a descriptor, looked the test up by the type's name
and walked the keys. A record of three fields, compiled, costs 4,800 user
instructions a check where it was 14,300, a variant with two 3,700 where it
was 16,500, and a record that holds ten others 23,700 where it was 58,000.

## What follows

- A module is lowered before the file that uses it, and cannot know whether
  the program keeps to decision 6. So it gives two texts, one with every
  check and one with the proven checks left out; the file is lowered with
  the second, and once more with the first if the program turns out to keep
  every check. What a module exports is each function's door.
- The methods of an `impl` written for one type lose their guards as
  functions do. A call the checker resolves to one function tests the
  arguments it cannot prove where it is written, and the receiver too: the
  function has never had a guard of `self`, and takes it to be what the
  `impl` is for. A dispatcher picks an `impl` by a test as strong as that
  guard would be (the record's name, the kind, every item of a `List<Int>`)
  and calls the door, so the arguments it hands on are checked there. An
  `impl` for a sized number is picked for any whole number, so `self` is not
  proven inside it. An `impl` with type parameters keeps its guards.
- Steps are fewer: a guard was a statement, and a result was a binding, a
  guard and a `snuff`. A step budget (`--max-steps`) set against the old
  count is now generous; nothing else that a program can see has changed.
- A change to the checker that makes it accept more has to keep `trusted`
  and decision 6 true. The audit is the test that says whether it did.
