<!-- SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script) -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# 0005: What goes into something typed is tested before it is there

- Status: accepted
- Date: 2026-12-30
- Issue: otmof-ops/cig-script#388; amends point 6 of [0003](0003-checks-at-boundaries.md)
- Related: [`src/typeck/mod.rs`](../../src/typeck/mod.rs) (`written_into`, `test_then_set`, `test_then_call`, `stays_a`, `said`), [`src/typeck/fixed.rs`](../../src/typeck/fixed.rs), [`tests/fixed.rs`](../../tests/fixed.rs)

## Context

Ten programs of the kind that people write every day were written in CigScript and in CigarScript: orders by customer, a table from text, the shortest way through a graph, a page from a template. Compiled, the typed ones took two to six times as long as their untyped twins, and one 1,362 times.

All ten had the same line, the one that takes the time: `times.push(time.mono_ns() - begin)`. The checker had no proof of what that built-in gives. By point 6 of 0003 one write that it can't follow keeps every check of the whole program. In the worst of them a heap is a `List<Entry>`, and each `push` and `pop` walked all of it.

Decision 0004 had left the question open: a value could be tested right where it goes in, and no such write would cost the rest of the program anything. But a program that puts a text into a `List<Int>` and never reads it as a number would stop there, where it ran on before.

### Three ways past a type

They were found by hand while this was built, and each gave a wrong value that went on as an `Int` with no error.

**`op=`.** The checker asked whether what is given is proven, and not what comes out. The same went for an item, a key and a field.

```cigar
strength medium
roll n: Int = 5
n /= 2                                # 2.5
```

**A caught error.** A typed `roll` was tested behind the write, and who catches the error reads on. A function that sets a name of the file's and a caller that catches did the same, and so did a `finally` that reads the name.

```cigar
strength medium
roll n: Int = 5
try { n = json.parse("\"text\"") } ashtray e {}
stick y: Int = n                      # "text"
```

**A type parameter divided by another.** By its type that's a `T` as well, and where `T` is an `Int` it needn't be one.

```cigar
strength medium
pull over<T: Div>(a: T, b: T) -> T { snuff a / b }
stick n: Int = over(5, 2)             # 2.5
```

## The decision

1. **A value that isn't proven is tested where it goes in, and nothing else keeps a check for it.** That's a name with a type, an item, a key, a field, and what `push`, `insert`, `set`, `extend` and `inc` put in. The error is on the line of the write and says where: ``E1210 what goes into `xs` should be Int and is Text "a"``.
2. **In front of the write, always.** So an error that somebody catches leaves what was there, whoever reads it then.
3. **By `op=` it's the result that has to be proven.** A whole number stays one by `+`, `-` and `*` with a whole number. A number stays a number with anything, or cig raises an error, but for `*`: `2 * "ab"` is a text. A text takes a text alone. What isn't proven that way is tested once it's worked out, and before it's there. Of `xs += ys` with two lists only `ys` is tested: the sum may be long, and a loop would walk it at each turn.
4. **The test is written out in place,** as `stick t = v; if not (type_of(t) == "int") { cough ... }; xs.push(t)`. What is worked out keeps cig's order: of an assignment the value first, then the list and the key; of a method the list, then what stands in front of the value. Where the write is inside an expression, a small function goes around the value.
5. **Only where somebody wrote the type.** `roll xs = [1]` is a `List<Int>` because the checker found that out. Nobody asked for one, and a program without types doesn't stop where it ran. A value that isn't proven and goes in there keeps every check, as before.
6. **More is proven, where cig fixes it.** The table has rows for the clock, for paths, for `range`, `count`, `text.find`, `text.template` and `csv.stringify`. An item of a list that is written out right there (`["a", "b"][i]`) is as proven as the list, and a copy of a proven record is one.
7. **What is proven to be a text, a number or a truth value is shown as cig shows it.** In a file with a record in it, everything that's shown went through a function that looks for one.

All of this goes for a program that keeps every check, too. There a wrong value would be found where it's read, but then the line a program stops at would depend on what the rest of it does.

## What it gives

The ten programs, compiled, typed over untyped, a pass, middle of three, one performance core:

| program | instructions, before | now | cycles, before | now |
|---|---:|---:|---:|---:|
| documents | 1.00 | 1.00 | 0.97 | 0.99 |
| errors | 6.00 | 1.03 | 5.54 | 1.05 |
| graph | 1,916 | 1.00 | 1,362 | 1.00 |
| group | 3.21 | 1.23 | 3.14 | 1.17 |
| matrix | 3.22 | 0.72 | 3.42 | 0.60 |
| sort | 1.87 | 1.00 | 1.74 | 1.01 |
| table | 1.98 | 1.02 | 1.89 | 1.03 |
| template | 1.37 | 1.00 | 1.38 | 1.01 |
| tokens | 5.40 | 0.86 | 6.68 | 0.87 |
| words | 1.11 | 1.00 | 1.12 | 1.01 |
| **all, geometric mean** | **4.53** | **0.98** | **4.39** | **0.96** |

`group` still takes 1.17 times what its untyped twin does (1.24 when it was measured again, and 1.23 in instructions both times). That's the program's own: at `strength full` a value has one owner, so it puts a copy of each of its 5,000 orders into a list where the twin puts the order itself. `documents` is the only one of the ten that still keeps every check, for a write through an `Any`. It pays nothing for them, since it works on parsed JSON and has next to nothing typed.

The twelve typed programs of Are We Fast Yet and the fourteen systems programs take what they took: 0.990 to 1.001 times the instructions each.

A push into a `List<Int>` in a loop takes 46 instructions compiled with nothing to test, 48 with the test, and 666 with a function around the value, which is made anew at each turn.

`cigar check` takes 0.995 times the instructions it took, in the mean of fifteen files (0.974 to 1.006).

## What was considered

- **To refuse `n += 1.5` when the file is checked.** Written out like that it's always wrong. But a `Float` may hold a whole number, and then `n += f` is right. So it's a question of its own.
- **To test behind the write, and in front only where somebody can still read the name.** Whoever can is a `try` at the spot, or in a caller, a `finally`, or a function that was kept. One form for all is shorter to say, and compiled it costs nothing.
- **To ask more of a list whose type nobody wrote,** and widen it to a list of `Any` when something unproven goes in. At `strength full` that would refuse programs that check today.

## How it's held

- **The audit speaks of writes too.** It keeps a test at each proven write into something typed, as one that must not fail. So it holds the new rows, the rules for `op=` and what is believed of a loop's row.
- **Random programs with slipped values** (`tests/common/slipped.rs`) have the new ways: `op=` on names, items, keys and fields; `insert`; a list in a record in a map; a name set by a function whose caller catches; values that a built-in gives.
- **A table of programs by hand** (`tests/boundaries.rs`), each with exactly what it prints: what is left after a caught error, and in which order things are worked out. Each runs in both kinds of program, one that leaves its proven checks out and one that keeps every check.
- **cig itself is asked** what each new row and each `op=` gives, some hundred times each, with every kind of value.
- **21 planted mistakes** in the checker, one at a time: the test behind the write, the wrong type in it, a built-in believed that isn't sure, the order turned round. A test sees each of them.

## What still keeps every check

- A write through an `Any`, or into a list of `Any` that somebody else may have.
- A value that no test can tell: a function, a channel, a set, or something of a type parameter.
- A value that isn't proven and goes into a list or a map whose type nobody wrote.

## What is still to come: a write through an `Any`

`person.visits = 1`, where `person` came out of a JSON document, can only make a type false of a list, a map or a record that has one and that the `Any` holds as well. A program in which nothing typed ever goes into an `Any`, and nothing comes out of one and gets a type, needs no check for such a write. Decision 0003 turned that down, since every conversion has to be found, and one that's missed is a check silently gone.

The way round is to turn the burden around: **what is typed counts as having gone into an `Any` unless the place that takes it says that it keeps the type.** Then a place that nobody thought of keeps every check, and loses none.

- **What counts** is every expression whose type a write could make false: a list or a map of anything but `Any`, a record, an enum, and a function that takes or gives one of these. The checker keeps the type of every expression already (`src/typeck/known.rs`).
- **Who vouches:** the list, map or record that something is read from, or that a method is called on, if what the method gives is typed by it; what a `for` goes through; a comparison; what is only shown; a name, a parameter, a result, a field, an item or a key whose type is the same all the way down. `xs.enumerate()`, `xs.zip(ys)`, `m.get(k, v)` and the like hand parts on as `Any`, so they vouch only where the parts are plain values.
- **What has no other name yet** goes along freely: a list or a map written out, a record just made, a list of plain values that `slice` or `copy` just gave. Only what's in it counts.
- **The other way,** out of an `Any` and into a type: every test of a list, a map or a record that is still in the text once the proven ones are out, and what is proven by its shape alone. The text can be asked, as `shapes::tests_endless` does it.
- **Two answers for each file:** does it write through an `Any`, and does something typed cross? A program keeps every check if one of its files says yes to the first and one to the second.

It's a walk of its own over the tree after the check, beside `src/typeck/alone.rs`.
