# CigarScript medium and full corpus

Written from the build contract and docs/LANGUAGE.md before the implementation
existed, and run by `tests/corpus.rs` on every `cargo test`. A failing file is a bug in
the implementation or in the corpus, and is settled against the language reference,
never by loosening the file.

## Layout

| folder | files | the test |
|---|---|---|
| `run/` | `NAME.cigar` + `NAME.out` | `cigar run` exits 0 and stdout equals `NAME.out` byte for byte |
| `check/` | `NAME.cigar` + `NAME.err` | `cigar check` fails; the first diagnostic has the code on line 1 of `.err` and a message containing line 2 |
| `runtime/` | `NAME.cigar` + `NAME.err` | `cigar check` passes; `cigar run` fails with the code on line 1 and a message containing line 2 |

Multi-file cases are a folder: `NAME/main.cigar` (the file that is run or checked)
with `NAME/main.out` or `NAME/main.err`, and its modules under `NAME/tools/`.
Modules resolve relative to the folder of `main.cigar`. A runner finds cases as
`*/*.cigar` and `*/*/main.cigar`; `tools/*.cigar` are never cases on their own.

## Rules

- Every file starts with `strength medium` or `strength full` on line 1.
- One cause per check file. A check file has exactly one thing wrong, so the first
  diagnostic is the only one expected. Each file is named by its code.
- Outputs are exact: stdout only, one trailing newline, no effects, no network.
- A `.err` is two lines: the code, then a substring of the message. Substrings are
  deliberately short (the name at fault, or the phrase the spec gives).
- Run programs use no reserved word as a variable name (`move`, `use`, `into`, `measure`...): after a `.`, as a key, or written `r#word` it is a name, and `run/reserved-words-as-names` does that.

## Where the spec left a choice

Each was chosen when the corpus was written; the implementation follows the choice,
and the language reference records it. Two were settled differently: `E1201` names
types in backticks (``expected `Int` ``), as every message names code; and a
positional enum field is shown as its value (`Shape.circle(2.0)`).

1. **Printing positional enum fields** was unspecified (`_0`), so no run file prints a
   positional variant; `enum-positional` prints only a named one. Settled: a positional
   field shows as its value.
2. **`E1215`** (assign to a `stick`): cig's own check also refuses it. Settled: the type
   checker reports `E1215`, and cig's refusal at the same place is not repeated.
3. **`E1218`** needs a typed cough; I used `cough IoError { message: "x" }` with a
   record, and in `run/typed-cough` read `err.message` off a record cough.
4. **`E1311`/`E1312`/`E1313`** message substrings (`id`, `size`, `Int`) are guesses;
   `E1313` assumes a method on an `Int` with no impl is `E1313`, not "no method".
5. **`E1401`** is built as a user `measure for List` clashing with the built-in one.
6. **`E1203`, `E1208`, `E1206`** and the other message substrings are the names
   involved; only `E1201` (`expected Int`) and `E1211` (missing variants) are from the spec.
7. **`E1211`** for an `Int` match without `_`: the substring is `_` (the catch-all
   that is needed).
8. **`E1304`, `E1212`, `E1214`** had no stated cause in the spec: no file. Settled:
   `E1304` is a name a module does not have, `E1212` a `match` that cannot be read, and
   `E1214` a field or variant named twice.
9. **`E1102`** files are extras (`foreign`, a context other than `retry`, `parallel` and `timeout`).
    `within timeout(d)` is settled in docs/LANGUAGE.md (#13): `E1404` at run time, `E1405` for no limit.
10. **A literal `Int` into a sized type** (`stick x: u8 = 200`) is assumed statically fine;
    `Int` to `u8` is range-checked at run time. `Int` into `Float` printing is avoided.
11. **`into`** on a List is tested with scalars only. Settled: `rows into seen` appends
    `rows` as one item.
12. **`within retry(n)`**: only the "succeeds on the second try" case is tested.
    Settled: `n` counts tries, so `retry(3)` runs the block at most three times.
13. **`channel<Int>()`** methods are `ch.send(x)`, `ch.receive()`, `ch.close()`
    (as written in the spec); receive-after-close is not tested.
14. **`impl ... for Int`** is used instead of `Path`/`Text` (which are assignable both
    ways and could look ambiguous); `impl` for `Move` and `Int` only.
15. **`E1210` on a record field** is not tested: the spec does not say which code
    `_cg_record` raises on a bad field. `runtime/e1210-untyped-into-list` only expects
    the code and `should be` (the descriptor text for a list is not given).
16. **`measure for Move = move_cost`** is written with a named `pull`, not a lambda.
17. **A match in the head of a block arm** (`ok => { ... }`) is used as a statement only.

## The typed corpus for the type system (#2)

The issue asks for at least 30 typed programs with their expected errors. The
three folders held 48 `check/` programs with an expected error each (one cause
each, named by their code), 48 `run/` programs and 9 `runtime/` ones before
#2; with the 12 `check/`, 12 `run/` and 1 `runtime/` cases below there are 60,
60 and 10. The ones that are the rules of `Result`, `?` and `cough` in
docs/LANGUAGE.md ("Types, values and checks"):

| file | what it holds |
|---|---|
| `check/e1219-try-outside-function` | `?` at the top of a file |
| `check/e1219-try-in-plain-function` | `?` in a `pull` whose result is not a `Result` |
| `check/e1219-try-in-pack` | `?` inside a `pack` |
| `check/e1219-try-on-int` | `?` on a value that is not a `Result` |
| `check/e1219-error-does-not-fit` | `?` whose error does not fit the function's |
| `check/e1201-ok-wrong-type` | `Ok("seven")` where `Result<Int, Text>` is declared |
| `check/e1201-err-wrong-type` | `Err(7)` where `Result<Int, Text>` is declared |
| `check/e1201-result-argument` | a `Result<Text, _>` handed to a `Result<Int, Text>` parameter |
| `check/e1201-cough-not-the-error-type` | a `cough` in a function that returns a `Result`, of a type that is not its error |
| `check/e1211-result-missing-err` | a `match` on a `Result` with no `Err` arm |
| `check/e1217-result-snuff-plain-value` | `snuff` of a plain value in a function that returns a `Result` |
| `check/e1203-result-one-argument` | `Result<Int>` |
| `runtime/e1219-not-a-result` | an untyped value reaches `?` |
| `run/result-ok-err-match` | `Ok`, `Err` and `match` |
| `run/result-question-propagates` | `?` through two calls, in an expression, inside a `try` |
| `run/result-question-chain` | `?` in a condition and as a statement; `attempt`; `Result.Ok(value: 3)`; a `match` bound to a `stick` |
| `run/result-question-is-a-return` | `?` is a return: the `ashtray` of the same function never sees it |
| `run/result-cough-becomes-err` | `cough` in a function that returns a `Result` is its `Err` |
| `run/result-cough-inside-try-stays-a-cough` | a `cough` inside a `try` of the same function is still caught by it |
| `run/result-attempt-typed-coughs` | `attempt` of a function with a `coughs` list |
| `run/result-attempt-untyped-cough` | `attempt` of a plain-text cough |
| `run/result-generic-wrap` | `Result<T, Text>` from a generic function |
| `run/result-nested-in-map` | `?` inside a `for` loop |
| `run/result-own-enum` | a file's own `enum Result` keeps its meaning |
| `run/result-bare-ok-in-own-enum` | another enum with an `Ok` variant keeps its bare pattern |

18. **`attempt(call)` of a plain-text cough** gives `Err` of cig's cough map; the
    corpus reads `e.message`, never prints the map (it carries a line number).
19. **`?` and `?.`**: `f()?.x` is safe navigation. The corpus writes `(f()?).x`.

## Bounds on type parameters (#38, constraints)

| file | what it holds |
|---|---|
| `check/e1230-bound-not-implemented` | `max<T: Ord>` given a record with no `impl Ord` |
| `check/e1230-where-clause` | the same through `where T: Show` |
| `check/e1230-second-bound` | `T: Ord + Show`, with only the `impl Ord` written |
| `check/e1230-caller-type-parameter` | an unbounded `U` passed on to a `T: Ord` |
| `check/e1313-method-not-in-bound` | a method on a `T` that its bound does not declare |
| `check/e1202-bound-not-an-interface` | a bound that names no interface |
| `run/generic-bounded` | the bound's methods on a `T`, a bounded call inside a `where` function, and dispatch by value |

## Generic implementations and default methods (#38)

| file | what it holds |
|---|---|
| `check/e1231-overlap` | `impl Show for List<Int>` and `impl<T> Show for List<T>` |
| `check/e1231-same-type-twice` | one `impl` written twice |
| `check/e1231-orphan-built-in` | a module's interface implemented for `Int` |
| `check/e1231-orphan-module-record` | a module's interface implemented for the module's record |
| `check/e1230-blanket-bound` | `impl<T: Show> Show for List<T>` on a list of a record without `Show` |
| `run/generic-impl-blanket` | a blanket `impl` for `List<Point>` and `List<List<Point>>` |
| `run/default-method` | a default method used, overridden, and called through a bounded `T` |
| `run/dispatch-by-element-type` | `List<Int>` and `List<Text>` impls picked by the elements of an `Any` |

## The standard interfaces, operators and `derive` (#38)

| file | what it holds |
|---|---|
| `run/operators-on-records` | `+`, `-x`, `==`, `!=`, `<`, `>=` and `[k]` on records; a bounded `T`; built-in operators unchanged |
| `run/standard-interfaces-built-in` | bounded functions over numbers, text and lists through the prelude's impls |
| `check/e1230-operator-without-impl` | `+` on a record with no `impl Add` |
| `check/e1230-comparison-without-ord` | `<` on a record with no `impl Ord` |
| `check/e1230-operator-on-bounded-t` | `+` on a `T` bounded only by `Show` |
| `check/e1231-standard-impl-for-built-in` | `impl Eq for Int` beside the prelude's |
| `run/derive-standard` | every standard derive on a record and an enum, field defaults, `Point.default()` |
| `run/derive-copy` | a copy record bound, passed, given `owned`, and nested, at full |
| `check/e1232-field-without-impl`, `e1232-nested-record` | a field that does not implement the derived interface |
| `check/e1232-copy-with-list-field` | `derive(Copy)` with a list field |
| `check/e1232-enum-default` | `derive(Default)` on an enum |
| `check/e1201-field-default` | a default that does not fit its field |

## Maps with keys that are not text, sets, and `derive(Json)` (#38)

| file | what it holds |
|---|---|
| `run/records-as-map-keys` | `Map<Point, Text>` and `Map<Int, Text>`: set, replace, read, remove, iterate (and change while iterating), show |
| `run/set-operations` | `Set<Int>` and `Set<Point>`: add, remove, has, items, union, intersection, difference |
| `check/e1230-map-key-without-hash` | a key type with no `Hash` |
| `check/e1230-set-element-without-eq` | an element type with `Hash` and no `Eq` |
| `check/e1201-keyed-map-written-out` | a `Map<Int, Text>` written out with entries |
| `check/e1201-map-key-type` | a key of the wrong type |
| `check/e1215-set-through-stick` | `add` on a `stick` set |
| `run/derive-json` | a round trip through `to_json` and `from_json`, defaults, `lenient`, and every refusal `from_json` gives |
| `check/e1232-json-field-without-json`, `e1232-json-set-field` | a field with no JSON form |
| `check/e1202-json-option` | `derive(Json(...))` with an option other than `lenient` |
| `check/e1201-from-json-not-text` | `from_json` given a number |

## What a module declares, in the program that uses it (#68, #69, #70)

| file | what it holds |
|---|---|
| `run/modules-bounded-finds-program-impl` | a module's bounded functions find the `impl`s the program writes: a record, an enum, a generic `impl<T: Named> Named for Box<T>`, a default method left out and one written again, a `where` clause, a value nobody typed, and the module's own `impl` for `Int` |
| `run/modules-impl-in-third-module` | the `impl` is in a third module, which calls a function and reads a `stick` of its own in it; the module's body calls the other module's bounded function before anything else; the program calls both modules' `impl`s by the method |
| `run/modules-standard-interfaces` | a module's functions bounded by `Hash`, `Eq`, `Ord` and `Show`, over the program's derives and hand-written `impl`s and over built-in types; a set in the module and one in the program |
| `check/e1230-module-bound-not-implemented` | a module's bounded function, brought in by name, given a record with no `impl` |
| `check/e1231-overlaps-module-impl` | an `impl` of the program that overlaps one the module writes for every type |
| `run/modules-record-as-field` | a module's record and enum as the type of a field, of what a variant holds, inside a list and an optional, in a generic record, by the name and as `boxes.Box<Int>`; a module's record that holds another module's record |
| `check/e1202-not-a-type-module-has-it` | a name that is no type, which a module the file does not use has |
| `check/e1303-private-record-qualified`, `e1304-module-has-no-type` | `boxes.Hidden` and `boxes.Crate` as types |
| `check/e1214-declared-in-module-too` | a record named like one a module of the program declares |
| `check/e1105-record-named-like-built-in`, `e1105-enum-named-like-built-in`, `e1105-type-parameter-named-like-built-in` | `record Set<T>`, `enum Text`, `pull first<Int>` |
| `check/e1201-two-types-one-name` | a type parameter named like a record: the message says which is which |

What a corpus case cannot hold (the lowered text, a hint, a warning that must
not be given) is in `tests/modules.rs`.
