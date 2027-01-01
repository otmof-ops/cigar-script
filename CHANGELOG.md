<!-- SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script) -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Changelog

All notable changes to CigarScript. The format follows Keep a Changelog; the
project follows semantic versioning.

## Unreleased

- **`t.slice(i, null)` is no error any more.** In cig `null` is a slice's end, as if nothing
  stood there, for a text and for a list. CigarScript's checker wanted an `Int` and said
  `E1209`. An `Int?` goes there now.
- **A map of unlike values next to one of texts is no map of texts.** In
  `[{a: "x", b: [1]}, {a: "y"}]` the second map's type stood for both, so `m.b.sum()` was
  "`Text` has no method `sum`" (`E1313`). Where two types fit each other, each item has what
  both say now, and `Any` where one of them does.
- **`xs.zip(ys)` takes any list for `ys`.** It only reads that one, and wanted a `List<Any>`.
- **What goes into something typed is tested right there, and nothing else keeps a
  check for it** (otmof-ops/cig-script#388, decision record 0005). One value that
  the checker couldn't prove, put into a typed list, map or field, kept every check
  of the whole program: `times.push(time.mono_ns() - begin)` was enough. Ten
  programs of the everyday kind, compiled, took 4.39 times what their
  untyped twins in CigScript do, and one of them 1,362 times. They take 0.96
  times that now.
  **This is a new error for a program whose typed list held a wrong value.**
  `xs.push(v)` with a text in `v` and an `xs: List<Int>` stops at that line with
  ``E1210 what goes into `xs` should be Int and is Text "a"``. Before, it stopped
  where the value was read as an `Int`, or not at all. A list whose type nobody
  wrote (`roll xs = [1]`) takes anything, as before.
- **Three ways past a type are closed** (decision record 0005). Each gave a wrong
  value that went on as an `Int` with no error.
  - `n += 1.5` and `n /= 2` left a float in a name, an item, a key or a field that is
    an `Int`. What comes out is tested now.
  - A typed name was tested behind the write, so an error that somebody caught left
    the wrong value in it (`try { n = v } ashtray e {}`). The name keeps what it had.
  - One value of a type parameter divided by another was believed to be one as well.
    `pull over<T: Div>(a: T, b: T) -> T { snuff a / b }` gives 2.5 for `over(5, 2)`,
    and `stick n: Int = over(5, 2)` stops there now.
- **More of what cig's built-ins give is proven:** `time.mono_ns`, `time.now_ms` and
  the other clocks, the functions of `path`, `range`, `count`, `text.find`,
  `text.template` and `csv.stringify`; an item of a list written out right there, and
  the copy of a record. In a file with a record in it, a text or a number is shown
  without asking whether it is one.
- **A list of lists is sorted by its items.** The pin moves to a cig that puts lists
  and maps in order item by item, as `<` on two lists does here. Before, they went by
  the way they print, so `[[10], [9]].sort()` left 10 in front of 9, and a key of two
  parts (`xs.sort_by(pack(p: Person) => [p.city, -p.age])`) gave a wrong order. A NaN goes
  behind every other number now. A list with NaNs in it could crash cig. The same cig
  makes a list or a map in one block of memory, writes what a program says in blocks
  where it says a lot, and loses no time on a `try` in which nothing is raised. It finds
  a pattern in a fiftieth of the time and a word in a large map in two thirds, takes the
  first item off a list without moving the others, and gives the right value where a
  `finally` drops a `snuff` of its own.
- **The pin moves to the cig whose native code may read a list, a map and a
  count where it lies, and calls by itself** (cig-script's decision records 0028
  to 0031). What the two repositories of the compiler are built with has to be
  one cig, and the next CigCompile makes use of it. For a script it means that a
  function in a map (`o.f(x)`) is called like any other, that a map read with
  `json.parse` or `csv.read` is a record like one the script writes, and that
  `math.clamp` with a bound that isn't a number is an error.
- **What generic code does with proven values is proven** (otmof-ops/cig-script#388,
  decision record 0004). One write the checker couldn't follow kept every
  check of the whole program, and a generic container made one at each write.
  Now each call says what a type parameter is, by the arguments it can prove,
  and what follows from that is proven. The same goes for:
  - a function that is handed over: what it is called with, and what it gives,
    by a function of the file or by cig's `map`, `filter`, `each`, `any`,
    `all`, `find`, `sort_by` and `reduce`;
  - a call into another file, which goes past the function's door;
  - a record with type parameters, or with its fields in another order;
  - a list or a map nobody typed (`roll out = []`), as long as the code that
    made it is all that has it.

  Of the twelve public programs of Are We Fast Yet, eight kept every check.
  None does now. Compiled, the twelve execute 0.29 of the instructions they did, and
  0.92 of what their untyped twins in CigScript do (it was 3.2 times those).
- **The check of a record or an enum takes a third of what it did.** Where the
  proven checks are left out, one that stays looks at every part. It built a
  description of the type, looked for the type's test by its name, and walked
  the value's keys. It calls the test and reads the fields by their names now:
  4,800 instructions where it was 14,300 for a record of three fields, 3,700
  for 16,500 for a variant with two. CD of Are We Fast Yet, whose tree calls a
  comparison function through its door, went from 1.75 to 1.07 times the
  instructions of its CigScript twin.
- **A correct program no longer stops with `E506` at a check** of a value that
  leads back to itself (a tree whose nodes name their parent) or goes deeper
  than calls do (a line of 5,000 records). Such a value is tested by its
  name. The same held at the door of a module's function, in an `impl`, and in
  the constructor of a record.
- **Three ways for a wrong value past a type are closed.** `xs.extend(ys)` and
  `m.inc(key)` write into the list or the map they are called on, which the
  checker didn't know, so a text could get into a `List<Int>` with no check to
  find it. A check of a function type (`stick f: (Int) -> Int = value`), and
  the door of a function that takes one, tested nothing where checks are left
  out: what came of it was `E404 cannot call string`, and is `E1210` now. As
  writes, `extend` and `inc` are refused through a `stick` (`E1215`), as `push`
  is. The checker now knows every method cig 1.26 has (`count`, `counts` and
  `repeat` are new to it), and a test asks cig.
- In an editor, the type of a name is found again in a file whose text the
  checker has changed ahead of it.
- **`time.mono_ns()`** (otmof-ops/cig-script#409): nanoseconds, an `Int`, on a
  clock that only goes forward, for how long something takes.
- **cig at the commit where a function kept by itself goes with its call**
  (otmof-ops/cig-script#413). A `pull` declared inside another function no
  longer keeps what it can see until the run ends.
- **What a module declares is usable in the program that uses it (#68, #69,
  #70).**
  - **An `impl` is the whole program's (#68).** A bounded function in a
    module finds the `impl` the program writes for its own record: it checked
    clean before and stopped at run time with `E404 map has no method`. The
    same holds for a generic `impl`, an `impl` in a third module, a default
    method, and a value nobody typed. The other way too: a program calls the
    methods of an `impl` a module wrote (`E1313` and `E1230` before, with a
    hint to write an `impl` that would have been an orphan), and a module
    that writes an `impl` of its own interface can be used at all (`E1104`
    before). Overlapping `impl`s in two files are `E1231`, naming the module.
  - A module's function with type parameters brought in by name (`use
    lib.{id_twice}`) is checked against its signature, as `lib.id_twice(x)`
    was: its arguments, its result and its bounds (`E1230` where a type has
    no `impl`). It was a plain variable, and nothing about a call was checked.
  - A module that names an interface of the prelude (it uses a `Set`, it
    derives `Eq`) no longer takes it away from the program: `roll s:
    Set<Int>` and `derive(Eq)` in a program that uses such a module were
    `E1230` and `E1232`.
  - **A module's record or enum is the type of a field (#69)**, of a variant
    and of anything else a file declares, by its name and as `lib.Box<Int>`.
    A name that is no type is `E1202` as before, and the hint names the
    module that has it.
  - A record, enum or interface name that a file and a module it uses both
    declare is `E1214`, naming the module (it was `E1104`, a bug report).
  - **A record, an enum or a type parameter named like a built-in type is
    refused where it is written (#70)**: `E1105`, "`Set` is a built-in type".
    Two types that are written alike are told apart in `E1201` and `E1217`
    by where each comes from, never as "expected `Set<T>`, found `Set<T>`".
  - `W1232` ("never used") is no longer given for a `pub stick` or `pub
    roll`: the files that use the module read it.
  - What a file is lowered to: the functions that pick an `impl` by the
    value, the built-in types' impls and the helpers of `derive`, sets and
    keyed maps are written once with the program, after every file. A
    one-file program's dispatcher beside a statement is the text it was.
  - A module's own `impl` functions are inside the module's function: the
    module puts them in the program's table where each `impl` stands, and
    another file's call goes through it. A call before the module has run
    that far is `E1305` at run time, in the module's name.
  - The random programs (`tests/common/well_typed.rs`) also come in three
    files: one seed in six is run as a module with an interface and
    bounded functions, a second module with an `impl` for its own record,
    and a program that writes more `impl`s and calls the functions with all
    of them, and has to print what the same text prints in one file.
  - They run on cig's VM now, as `cigar run` does, one text in eight on the
    tree-walker, and a hundred share a process: what cig keeps of a program
    that has run (otmof-ops/cig-script#408) goes with it.
- **`cigar run` runs on cig's VM.** The program it builds carries the script's
  bytecode beside the text, as `cigcompile build --stage b` makes one, and no
  longer the text alone, which cig ran on its tree-walker. In instructions, one
  kind of build, the program without its check: `Queens` of Are We Fast Yet
  takes a quarter, `NBody` a third, `Json` half. A script cig's lowering does not
  take runs from its text as before. `docs/roadmap.md` has what comes next: a
  run's own machine code.
- **An expression inside `${...}` is an expression like any other (#38).** cig
  counted its place from its own start, so what the checker found there landed
  nowhere in the file, and much was left out for it. With a cig that gives the
  place in the file (otmof-ops/cig-script#407):
  - a method of an interface called there (`"${v.id()}"`) checked clean and
    stopped the program with E404. It is called;
  - an operator a record gives (`"${a + b}"`) was refused with E1102. It works;
  - a run-time error there is shown where it was written. A list read past its
    end inside a text on line 13 was shown on line 1;
  - a function called there with a value the checker cannot prove kept all its
    checks, and a method on such a value there made the whole program keep every
    check. The value is checked where it is given, as outside.
- **Parentheses around an expression the types rewrite are only parentheses.**
  `(v[1]).x` through `impl Index`, `(m[p])` of a `Map<K, V>`, `(P { x: 1 })`,
  `(S.dot)` and `(-p).x` through `impl Neg` were refused as "a bug in cigar" or
  with a syntax error in text nobody wrote.
- **The random programs put any expression in parentheses, and any in a text,**
  which is how both would have been found.
- **The systems set (#49, R0).** `bench/systems/` holds the same sixteen programs
  in CigarScript (at `strength full`, every type written), Rust, C, C++ and Zig,
  one algorithm each, and a kit that builds every side, checks every output
  against what the C and the Rust program agree on, and measures run time,
  instructions, peak memory, start-up, size, build time, whether two builds are
  the same bytes, SIMD and the tail (`run.py`, by named parts; `SPEC.md` says what
  is compared and how each number is made). `report.py` renders the paper from the
  rows and `check.py` computes all of it again. Nothing in `cigar` changes.
  - The set's first run found two costs in cig's runtime, a removal from a map
    and a slice of a text, and cig has fixed both. `hashmap` and `k-nucleotide`
    now run at the size the rule gives them (`SPEC.md` A4), `binary-trees` one
    step deeper, and the paper says what the first run measured beside what a
    run measures now. `inputs` no longer takes a FASTA file that no program
    wrote for an input.
  - [Systems speed](docs/systems-speed.md) is the page of its first published
    run, 2026-12-26, with cig Flint making the machine code: 25.7
    times C's instructions in the geometric mean, where the set's very first
    run had 504, and 0.68 of the instructions of the same programs without
    their types, where it had 7.85. Each metric that is lost names its issue.
  - The kit records the machine's power profile with every round and every
    build, makes every program once before it makes any again, so that a busy
    disk can't slow both builds of one, and says what `hello` holds of its own
    apart from pages of its file (`held`): 0.9 MB of 14.0.

- **The random programs make more, and a second kind says what must be
  refused (#22).** `tests/common/well_typed.rs` now also makes enums and
  `match`, interfaces with `impl`s, functions inside functions, generic
  functions, records and enums, sets, maps with keys that are numbers,
  pipes, built-ins called by their names, functions that write no result
  (some that may give nothing, handed on through two and three functions),
  and gives a function's own names the names of built-ins and of the
  file's other functions, so that names hide each other. A second
  generator (`well_typed::body`) writes one function with a declared
  result whose body is a nest of ways to end, right or with one path that
  gives nothing: the right ones have to check and the others to be refused
  with `E1217` (`a_body_that_can_fall_off_its_end_is_refused`, 2,000 with
  the suite, `CIGAR_BODIES_COUNT` for more). Five faults planted one at a
  time in the checker were each found within 10,000 of them. They found a
  keyed assignment with a checked part that was refused, and an arm that
  ends in a `match` (both below).

- **A body that can fall off its end is found where it was missed (#22).**
  Three ways a null got past a declared type, each closed:
  - an arm of a `match` whose body ends in an `if` with no `else`
    (`B(n) => { if n > 1 { snuff n } }`) passed for an arm that always
    gives a result, because an arm with a guard lowers to the same shape. A
    function declared `-> Int` with such an arm was accepted and gave null;
    it is `E1217` now. An arm with a guard is still covered by the arm
    after it;
  - an arm whose last statement is a `match` passed when that `match`'s last
    arm gave a result, whatever its other arms did;
  - a call of `exit` ended a body whatever `exit` was. A file's own
    `pull exit(n: Int)` comes back: a body that ends in it is `E1217`, and a
    value tested for null in front of it is not taken to be there after.
  Also: `m[f(v)] = x` on a `Map<K, V>`, where a part of the statement is
  checked where it is given, was refused with `E200` (the check was written
  inside the call the assignment becomes). Tests:
  `a_body_ends_only_where_every_path_does` (`tests/strict/e6-*`,
  `ok-e6-*`), `tests/corpus/runtime/stops-a-result-handed-on-*`,
  `stops-an-arm-that-ends-in-an-if`, `stops-a-files-own-exit`,
  `tests/corpus/run/result-handed-on-that-may-be-nothing.cigar`,
  `tests/corpus/run/keyed-assignment-with-a-checked-part.cigar`.

- **A list's `sort`, `min`, `max`, `sort_by` and `unique` go by a record's
  own `impl Ord` and `impl Eq` (#59).** `xs[1] < xs[0]` went by `cmp` and
  `xs.sort()` sorted the records as the maps they are, so the two could
  disagree. Where the items (or the key `sort_by` is given) are a record or
  an enum with an `impl Ord`, the list is ordered by it, and `unique` tells
  two apart by `impl Eq`. Test:
  `tests/corpus/run/sort-by-the-records-own-order.cigar`.
- **A typed declaration whose value goes on after an operator at a line's
  end parses (#59).** `stick a: Text = "x" +` with `"y"` on the next line was
  `E201 expected an expression`: the check the lowering writes after the
  declaration went in at the end of the first line. Test:
  `tests/corpus/run/typed-value-after-an-operator-at-a-lines-end.cigar`.

- **A function is the one where its name stands, for ownership and for
  what a function writes too (#22).** The ownership check and the table of
  what each function writes knew a function by its name for the whole file.
  With two functions of one name (one inside another), or a variable named
  as a function, they asked the wrong one. Accepted before and refused now,
  at full: `eat(bag)` then `bag` used, where the `eat` called is one inside
  with an `owned` parameter and a borrowing one of that name is further
  down (`E1501`); the same for a result that moves, for the inner one named
  as a value (`E1502`) and in a loop; and a function written inside another
  that reads a local which is then given away and is called after it
  (`E1503`, as a function value bound to a name already was). Refused
  before and accepted now: the mirror cases, a parameter or a loop variable
  that holds a function and has an `owned` or a writing function's name,
  and an inner function that only reads where one of its name writes
  (`E1215`). Also from names: a built-in called where a function of its
  name is written inside another function was typed as that function, so
  `stick n: Text = int("5")` passed with an `Int` in it (`E1201` now, and
  `stick t: Bool = bool(1)` is no longer refused); a function with a
  parameter of its own name failed when reached as a value ("cannot call
  int"); a function inside another with the name of a built-in the
  lowering's helpers call (`repr`, `len`) made the file fail with `E1104`;
  and a file's own `str` (a function inside another, a variable that holds
  one) was replaced by the lowering's `_cg_show` wherever the file shows a
  record. Tests: `a_function_is_the_one_where_its_name_stands`
  (`tests/strict/n4-*`, `ok-n4-*`),
  `tests/corpus/run/names-of-built-ins-inside-functions.cigar`.

- **A function that writes no result has a proven one where every way out
  gives the same thing.** A record made from what an untyped function gives is
  checked where it is made, and that check looks at the whole value now: a
  tree built by `pull build(depth)` would be walked at every node. The checker
  now finds what such a function gives: a `T` where every `snuff` of its own
  body is a proven `T` or a call of a function that gives one (itself
  included), `T?` where one of them can fall off its end. The program takes
  2.25 G instructions where it took 10.3 G, as many as its typed
  twin does. What is found only leaves checks out: the call's type stays
  `Any`, nothing is refused that was accepted, and a program that keeps
  every check keeps these. Tests:
  `a_function_that_writes_no_result_has_a_proven_one`,
  `tests/corpus/run/result-of-a-function-that-writes-none.cigar`, eleven
  programs `tests/corpus/runtime/stops-a-result-*` and
  `stops-two-functions-that-give-different-things`.

- **A `match` on a generic enum types its arms' names.** `stick m:
  Maybe<Int> = Maybe.Some(1)` / `match m { Some(v) => { stick k: Int = v }
  ... }` was refused ("expected `Int`, found `T`"), and so were `Ok(v)` of a
  `Result<Int, Text>` and of `attempt(f(1))`: the name had the field's type
  as declared, parameter and all. It now has it with the arguments of the
  matched value's type put in; over a value nobody typed it is an `Any`.
  Tests: `tests/corpus/run/match-generic-enum.cigar`,
  `tests/corpus/runtime/stops-a-generic-enum-*.cigar`.

- **A file's own `type_of` at its top level is refused at medium and full
  (`E1105`, #22).** Every check of a declared type asks cig's `type_of`
  from helpers that stand outside every function, so with `pull type_of(v)
  { snuff "int" }` at the top level a text passed for an `Int`. Inside a
  function the name stays free, and the checks there ask the helpers. A mild
  file keeps the name. Tests:
  `a_file_that_names_something_type_of_keeps_the_call`,
  `tests/corpus/check/e1105-own-type-of*.cigar`.

- **A check that stays looks at the whole value (#22).** A record and an
  enum were tested by their tag alone, so a map with the tag passed for
  one: `stick p: P = json.parse("{\"__record\": \"P\", \"a\": \"t\"}")`
  ran on, and `p.a`, declared `Int`, was a text. Where a program leaves its
  proven checks out, the check of a record now tests every declared field
  against its type and refuses a missing or an extra one, the check of an
  enum tests its variant and what it carries, and a `Box<Int>` has to hold
  an `Int`; the error names the path (`E1210 p should be P and is P: p.a is
  Text "t", not Int`). Also closed: a map that holds a function called
  `has` answered the helpers' `v.has(...)` itself; what a `match` took out
  of a value nobody typed was believed (`match v { P { a } => ... }` with
  `v` an `Any`); a `Box<Any>` passed for a `Box<Int>` and an `Ok` of an
  `Any` for a `Result<Int, Text>`. A record whose fields are called `has`
  or `set` and hold functions is made like any other: its constructor
  asked the map of the fields with those methods. A variant made with proven parts
  is the whole enum, so a function that gives one back has no check of it,
  and it is written out as the map its constructor makes
  (`{__enum: "Json", __variant: "Number", _0: n}`).
  An error for a generic type says its arguments (`should be Box<Int>`).
  A program that keeps every check tests a record by its name, as before.
  The cost, measured: decision record 0003. Tests:
  `a_check_that_stays_looks_inside_a_record`, `a_variant_made_is_the_enum`,
  15 new programs `tests/corpus/runtime/stops-*`, and four there that now
  stop where the value meets its type.

- **A name means what it means where it stands (#22).** The checker looked
  functions and built-ins up by name for the whole file, so a declared type
  could be believed that did not hold. All of these ran to their end with a
  wrong value, and stop at a boundary now (`E1210`):
  - `pull g() -> Text { snuff str(1) }` with a `stick str = ...` further
    down: a function reads what the blocks around it hold when it is called.
    The same for a module's name, for a function's name inside a block, for
    a variable that hides another, and for a `pull` called before the line
    above it has run;
  - two functions of one name in different functions;
  - `{len: pack() => "x"}.len()`: cig calls a map's own function of a
    method's name before the method;
  - `v >> f(1)`: what a pipe hands over reached `f` with no check;
  - `pull pick<T>(x: T) -> T` whose body gives something else: nothing in a
    function can test a `T`, so its caller does;
  - what a loop reads out of a `Set<T>` or a `Map<K, V>`.
  86 programs in `tests/corpus/runtime/stops-*`, each a way to slip a wrong
  value past a type.
- **A `?` in a function whose last `snuff` touches the closing brace**
  (`snuff Ok(v)}`) was `E301 unknown name __cg_v2`, and `{snuff Ok(f()?)}`
  did not lower either. Corpus: `question-mark-beside-a-brace`.
- **A name a `match` arm gives a part of a borrowed value is not a store
  (#22, S5).** `match node.left { null => ..., left => count(left) }` in a
  function that takes `node` as `borrow` was refused with `E1502`
  (`__cg_m3` is borrowed, so it cannot be stored): the rule that a part is
  not a second owner took the arm's name for a binding of its own. The name
  is the value matched, and what that is a part of, the name is too: it can
  be read and lent, and still not stored or given away. Test:
  `binding_moves_at_full`.
- **Typed as fast as untyped: what arithmetic gives
  (otmof-ops/cig-script#339, step C3).** The checker proves the types cig's
  arithmetic fixes: a `Float` with any number is a `Float`, also where the
  number is what `/` gave two `Int`s. `snuff 1.0 / ((i + j) * (i + j + 1) /
  2 + i + 1)` in a function declared `-> Float` kept a check on every call,
  and has none now. Test: `arithmetic_gives_what_cig_gives`.
- **Typed as fast as untyped: what a built-in gives.** A table of the
  built-ins whose result cig fixes, and of the ones that hand on what they
  were given (`src/typeck/fixed.rs`, 76 rows): a value from one is proven,
  so `perm.slice(0)` of a proven `List<Int>` and `math.sqrt(d)` are no
  longer checked, and a `math.sqrt` put into a field no longer makes a
  program keep every check. Each row is a claim about cig, and
  `tests/fixed.rs` asks cig: 300 calls a row with arguments of every kind
  the row's signature takes, and what comes back is what the row says, or
  the call raised. Its first run refuted one row (`math.min` of one list
  gives an item of the list), which now says less.
- **Typed as fast as untyped: a record written out is a map written out.**
  `P { x: a, y: b }` with every field in the record's order lowers to
  `{__record: "P", x: a, y: b}`, the map `_cg_record` made key by key, so a
  record has one shape wherever it is made; a field that is not proven is
  checked where it is given. A list of 1,000 records read 2,000 times took
  2.97 times the instructions of the same program with plain maps, and
  takes 1.00 now. Also proven: a division that is exact
  (`(v - v % base) / base` is an `Int`), and `m.get(k, d)` (a value of the
  map or `d`). A program with a `Map<K, V>` or a derived `impl` no longer
  keeps every check because of what the lowering's own helpers write.
  Tests: `a_record_written_out_is_a_map_written_out`,
  `a_division_that_is_exact_gives_an_int`.

- **Typed as fast as untyped: the methods of an `impl`.** A method of an
  `impl` written for one type has no guards: `p.scaled(2.0)` on a `Pt` is a
  call of the `impl`'s function by its name, what it gives back is proven
  for the next call, and an argument or a receiver the checker cannot prove
  is checked where the call is written, with the words the guard had
  (`scaled: k should be Float`). An operator a record gives (`a + b`
  through `impl Add`) is the same call. A method picked by the value when
  the program runs goes through the function's door. An `impl` with type
  parameters keeps its guards. Tests:
  `a_method_on_a_proven_receiver_is_one_call_with_no_guards`,
  `what_is_not_proven_is_tested_where_a_method_is_called`,
  `an_operator_a_record_gives_is_one_call_with_no_guards`.

- **A declared type is checked where a value the checker cannot prove meets
  it, and nowhere else (otmof-ops/cig-compile#34, "Declared types";
  otmof-ops/cig-script#339, step C3).** Every typed function used to check
  each parameter and its result on every call. Now:
  - a result and a typed binding whose value the checker proved have no
    check, and `snuff e` is `snuff e` again;
  - a function called by its name from checked code has no guards. A
    function used as a value, or with type parameters, is reached through
    its door (`__cg_door_f`), which keeps them;
  - the check of a number, a text, a truth value, `null` or an optional of
    one is written out (`type_of(n) == "int"`), with no descriptor built and
    no call unless it fails;
  - a call checks an argument that is an `Any`, as before, and now also one
    that is a `List<Any>` for a `List<Int>` or a built-in's result, since the
    function no longer does.
  A program that writes through an `Any`, puts a value the checker cannot
  prove into a typed list, map or field, or uses a mild module keeps every
  check. A module's functions lose
  their guards as a file's do, and the file that uses the module reaches
  them through their doors. What a
  program prints and the errors it gives are the same. Two faults found on
  the way: a check written for an argument inside an interpolated string
  landed on line 1 of the file, and `W1232` counted a guard's reading of a
  parameter as a use. Compiled, `fib(20)` with `Int` in and out went from
  105.8 M user instructions to 1.9 M (1.6 M without its types), and 6,400
  reads through `at(xs: List<Int>, i: Int)` from 428.2 M to 1.6 M. Decision
  record: `docs/decisions/0003-checks-at-boundaries.md`. Tests:
  `tests/boundaries.rs`, whose audit runs every program of the suites with
  each left-out check kept as one that coughs `E1299` (a code for the tests
  only).
- **Well-typed programs don't go wrong, as a test (#22, order step 7).**
  `tests/common/well_typed.rs` makes random medium programs with no type
  error in them: records, typed functions that call one another, lists,
  optionals, values that pass through an `Any`, functions as values. Each
  has to check, run to its end, and print the same with every check kept.
  They run in the test's own process, some 300 a second, and one in a
  hundred by `cigar run` as well. 300 run with the suite, 10,000 on every
  pull request (`CIGAR_WELL_TYPED_COUNT` and `CIGAR_WELL_TYPED_SEED` choose
  another run), and `well-typed-nightly.yml` runs a million new ones a night.
- **The tests run on an optimized cig.** A test build left cig, a dependency
  here, unoptimized, and the suite runs hundreds of programs through it. With
  the dependencies optimized, their assertions still on, the suite takes two
  minutes where it took forty.

- **A value has one owner at full, through parts, functions and `try`
  (#22, S5 to S7).** Accepted before, refused now:
  - a part kept under another name: `roll part = r.items` / `eat(r)` /
    `part.push(2)` is `E1503`, and storing or giving away a part
    (`keep.push(row)` in a `for` over `grid`) is `E1502`. The type checker
    tells the ownership check which bindings hold a part of a type that moves;
  - a function and what is outside it: giving away a name declared outside
    the function is `E1502`, and giving a name away while a function that
    reads it is called later is `E1503`; a parameter with no mode is lent and
    cannot be given away (`E1502`);
  - a function value that gives away what it captured and is called twice,
    or handed to `map` or `each`, is `E1501`;
  - a name given away in a `try` is `E1503` in its `ashtray` and after it,
    and `E1501` in `finally`; a `while` condition that gives away is `E1501`.
  Tests: `binding_moves_at_full`, `closure_capture_borrows_or_moves`,
  `possibly_moved_is_moved`.

- **A `stick` is not changed through another name or a call, and a
  `parallel` turn writes nothing shared through one (#22, D2 and S8).** The
  checker now reads what every function writes (`src/effects.rs`): the
  parameters it writes through, the names from outside it writes, and the
  parameters it gives a part of back. Accepted before, refused now:
  - `E1215`: `roll b = a` / `b.push(2)` with a `stick` `a`; `for row in g
    { row.push(2) }`; `add(a)` where `add` pushes to its parameter, directly
    or through another function; `c.bump()` where the `impl` writes `self`;
    `first(g).push(2)`; `1 into xs`;
  - `E1521`, in a `parallel` turn: a call of a function, a method or a
    function value that writes a name from outside or the argument it is
    handed; `n into shared`; `for row in grid { row.push(n) }`.
  A function value handed in as an argument, and a function of another
  module, are not followed. Tests: `stick_is_deeply_immutable`,
  `parallel_body_cannot_write_shared`.
- **`W1230` for a `roll` nobody typed that becomes `Any` (#22, L1).**
  `roll x = 1` / `x = "a"`, and `roll xs = [1]` / `xs.push("a")`: a warning
  at medium, where the program still runs, and an error at full and under
  `--deny any`, with both types to write in the message. A `.cig` file is
  never held to it. Test: `any_parameters_warn_and_full_refuses_them`.

- **Three words were keywords where their syntax does not begin (#22, D1).**
  Every reserved word was tried in every place a name can stand, at each
  strength (595 programs); three places read a name as the keyword:
  `m.into` in a statement with more after it (`exhale m.into, n` was `E200`
  at medium and full), a parameter named `owned` or `borrow` at medium
  (`pull f(borrow)` was `E301`), and a function named `parallel` at mild and
  medium (`pull parallel(x) {` was `E1101`, read as `within parallel`). Each
  is the name now; `a into b`, `owned x` and `within parallel(n) {` are
  unchanged. Test: `reserved_words_are_names_after_dot_and_as_keys`.

- **A container holds what its type says, and an operator takes what cig's
  takes (#22, S1 and S2).** Found beside the two holes the issue names, each
  a program that checked and then stopped with `E1210` or `E403`:
  - `xs.push("x")`, `xs.insert(0, "x")` and `m.set("k", "x")` on a
    `List<Int>` or a `Map<Int>`, and `xs[0] = "x"`, `m["k"] = "x"`,
    `m.k = "x"`, are `E1201`: an argument no longer widens the type the
    receiver fixed, and an element or key write is checked;
  - a new value is wider one layer at a time: `[a]` and `a.copy()` no longer
    make a `List<List<Any>>` of a `List<List<Int>>`;
  - `"a" - 1`, `true * 2`, `n < "a"`, `-"a"` and `"a" + 1` are `E1201`;
  - a `pack` handed where `(Text) -> Int` is wanted has a `Text` parameter
    where it had an `Any`, and a generic function named as a value
    (`stick f: (Int) -> Text = id`) is checked.
  A `roll` with no written type that is given another element type is the
  wider list from its declaration, at every strength. Tests:
  `mutable_containers_are_invariant`, `function_parameters_are_contravariant`,
  with 26 refused and 9 accepted programs added to `tests/strict`.
- **What the checker knows, for a compiler** (otmof-ops/cig-script#339, step
  C3). `prepare::Prepared::types` holds a row for each expression and each
  declared name (a parameter, a `stick`, a `roll`, a loop's variable) whose
  type a value's tag says: Int (the sized ones too), Float, Bool, Text, List
  and Map (a record is one), with its place in the lowered text. A `T?`, an
  `Any` and a type parameter have no row, and neither has text a later rewrite
  changed: a row is never guessed at. A mild file gets what the checker infers
  of it at medium, where that check has no error. CigCompile compiles each row
  as a guess that its machine code checks, so a row that does not hold at run
  time costs speed and never an answer. Nothing a check says changed: the
  types are recorded where `infer` returns them (`typeck::known`). Tests, in
  `src/typeck/known.rs`: every row of `tests/corpus/run` and
  `tests/corpus/runtime` (89 files, 5,253 rows) is in bounds and is the text
  of its expression or the name declared where it says, and by-hand files for
  each kind of row.

- **Null checks follow every path, and a function gives what it declares
  (#22, S3 and S4).** Found beside the two holes the issue names, each a
  program that checked and then stopped with a null or a type error:
  - what an assignment or a check found about a `T?` is now joined where
    paths meet (`if c { x = "a" }` leaves `x` a `Text?`), at a loop's next
    turn and its end, and in an `ashtray`; the body of a `pull` or a `pack`
    no longer takes a check from where it is written on a name that is
    assigned elsewhere;
  - `<`, `<=`, `>`, `>=`, `x += 1`, a `for` over it, a list index and an end
    of a range need a value that is not null (`E1209`), and `x?.f.g` needs
    `x?.f?.g`, because cig's `?.` gives `null` and goes on;
  - a name a `match` arm binds (`v => ...`) has the type of the value matched
    where it was `Any`, without the `null` after a `null =>` arm;
  - a `snuff` with no value in a function declared `-> T` is `E1217`;
  - a method a built-in type does not have (`n.len()` on an `Int`) is
    `E1313`, and a text as a list index is `E1201`;
  - a `roll` with no written type that a later assignment widens has the
    wider type from its declaration.
  A program that passed and now does not is one of these; each message says
  the fix. `E1209` reads as a sentence again (``but `.len` is called on it``).
  Tests: `optional_must_be_narrowed`, `every_path_returns`, with 34 refused
  and 29 accepted programs added to `tests/strict`.

- **Compiling (otmof-ops/cig-script#339, step C1).** `cigcompile build
  x.cigar` compiles what `cigar run` runs. The file is checked here and
  lowered to CigScript, and that text goes on as a `.cig` script does, to
  bytecode and to machine code: there is one way into the compiler, not a
  second. CigCompile's suite (`tests/cigar_corpus.rs` there) runs every
  program of `tests/corpus/run`, `tests/corpus/runtime`, `tests/fixtures` and
  `bench/fixtures` under `cigar run` and compiled, at the strength it
  declares and a mild one also at medium and full, with each of the
  compiler's back ends, and holds the two to the same output, errors, exit
  code and files, and for a burn the same journal and the same files after
  `cig unburn`. One thing `cigar` says that a compiled program does not is
  written down in [the roadmap](docs/roadmap.md#compiling): the hints for a
  `.cig` file.
- **A program shows a run-time error where the file was written, by itself**
  (otmof-ops/cig-script#339, step C1; cig's decision 0021). The program of a
  medium or full file carries the file as written and the lowering's map, in
  its section `written`, and its runtime, which is cig's, shows the place
  from them. `cigar run` stood between its program and the terminal and
  rewrote each place in the program's error output; it no longer reads that
  output, and passes it on as it is.
  - `cigar run` builds a format 2 program where it built format 1, which has
    no sections. Its cache names a program by the script and the file as
    written together, so two files that lower to the same script are two
    programs.
  - `cigar run --json` now gives a run-time error's `line` and `col` as
    written too. It gave the lowered column before, because the reader of
    error output was not used under `--json`.
  - For a compiler: `prepare::Prepared::places` is the section's body, to be
    put into the program it builds. `Prepared::as_written` and
    `run::AsWritten` are gone. `check::SourceMap::rows` gives the map as
    rows, and `check::Checked::places` the body.
  - Test: `a_program_shows_its_errors_as_written_by_itself`, over every
    runtime case: what `cigar run` says ends with what its program says
    alone, and that is what the old reader of error output
    (`tests/common/as_written.rs`, kept as the reference) makes of the same
    program built without the section.
- **cig at the commit cig-compile pins.** The `cigscript` dependency moved
  from tag `v1.25.0` past `v1.26.0` to the commit of cig's main that
  cig-compile builds on, named by `rev` as it is there, so that a build of
  cig-compile with `cigarscript` in it holds one cig. The two pins move
  together, and a release of cig makes both a tag again. Nothing in
  CigarScript's output changed. Four loops over a function's parameters read
  them through `.iter()`: cig's main shares the list (`Rc<[String]>`). The CI
  checkout is that commit; the nightly benchmark measures with cig 1.26.0,
  the release before it.
- **cig 1.25.0.** The `cigscript` dependency moved from tag `v1.21.0` to
  `v1.24.0`, and from there to `v1.25.0`. Nothing in CigarScript's source
  or output changed; the CI checkout and the nightly benchmark use the same
  cig. `cigar run` still runs a script on its own built-in runtime, on the
  tree-walker: cig 1.25.0's `cig run --engine vm` is not reached from here.
- **Maps with keys that are not text, and sets (#38).** `Map<K, V>` with a
  key that is not text, and `Set<T>`, for any `Hash + Eq` type (`E1230`
  otherwise), held in cig maps keyed by `hash()`, with the keys read back as
  themselves. `Map<V>` and `Map<Text, V>` are cig's maps as before. Tests:
  `records_as_map_keys`, `sets_hold_each_value_once`.
- **`derive(Json)` (#38).** `to_json`, and `Type.from_json(text)` giving a
  `Result` whose `Err` names the path of the first mismatch; unknown keys are
  refused unless `derive(Json(lenient))`, field defaults fill missing keys,
  and nested records, lists, maps, optionals and enums round-trip. A field
  with no JSON form is `E1232`. Test: `derive_json_round_trips`.
- **The standard interfaces and operators (#38, section 2).** `Eq`, `Ord`,
  `Hash`, `Show`, `Debug`, `Default`, `Clone`, `Add`, `Sub`, `Mul`, `Div`,
  `Rem`, `Neg` and `Index` are in the prelude, with the built-in types' impls
  as ordinary impls, for any file that names them. On a record or an enum an
  operator is its interface's method (`a + b` is `add`, `a < b` is `cmp`),
  through the bound on a bounded `T`; a record with no `impl` is `E1230` at
  the operator. The built-in types' operators are unchanged. Test:
  `operators_on_records`.
- **`derive` and field defaults (#38).** `derive(Eq, Ord, Hash, Show, Debug,
  Default, Clone)` on a record or an enum writes the impls field by field; a
  field that does not implement the interface is the new `E1232`.
  `retries: Int = 3` declares a default a record literal may leave out.
  `cigar explain --derive file:Type` prints what was written. Tests: `derive_writes_the_standard_impls`,
  `explain_derive_prints_the_impls`.
- **`derive(Copy)` (#22, D3).** A record or enum that carries it, with every
  field a copy type, is a copy type: binding, passing, storing and returning
  it copy it, it never moves at full, and an `owned` parameter takes a copy
  with no `move` at medium. Test: `derive_copy_makes_a_copy_type`.
- **Generic implementations and default methods (#38, sections 1.2 and
  1.3).** `impl<T: Show> Show for List<T>` (with a `where` clause if wanted)
  gives every list of a `Show` type the interface, statically and, for an
  `Any`, by the list's elements at run time. Two `impl`s that can cover one
  type, and an `impl` of a module's interface for a type the file does not
  declare, are the new `E1231`. A generic `impl` whose bound does not hold is
  `E1230`. A method written with a body in an interface is a default an
  `impl` may override; `Self` names the implementing type in an interface's
  signatures. `pub interface` is exported by a module. Tests:
  `blanket_impl_selects`, `orphan_and_overlap_refused`,
  `default_method_overridable` (`tests/strict.rs`), `tests/corpus/check/e1231-*`,
  `e1230-blanket-bound`, `tests/corpus/run/generic-impl-blanket`,
  `default-method`, `dispatch-by-element-type`.
- **An `owned` parameter takes only what can be given (#22, D3).** A field or
  an element of a value the caller holds (`plan.take(r.items)`,
  `plan.take(xs[0])`) given to an `owned` parameter is `E1502`, at medium and
  at full (full accepted it before, and the caller kept reaching what the
  callee now owned); the hint names `.copy()`. At medium, a non-copy name put
  in a list, map or record written at the call is `E1502` too. Test:
  `an_owned_parameter_takes_only_what_can_be_given`.
- **A function with an `owned` parameter is called by name only (#22, D3).**
  Function types carry no parameter modes, so a call through a function value
  neither moved at full nor was checked at medium. Writing such a function as
  a value (`stick f = plan.take`, `apply(take, xs)`) is now `E1502`, with a
  hint to wrap it: `pack(v) => take(v.copy())`. Test:
  `an_owned_function_is_not_a_function_value`.
- **Bounds on type parameters (#38, constraints).** `pull max<T: Ord>(...)`
  and `where T: Ord + Show` after the result. Inside the function a `T` has
  its bounds' methods, checked with their signatures (`E1313` for one they
  do not declare); at each call the type given to `T` must have an `impl` of
  every bound, or it is the new `E1230` ("`Point` doesn't implement `Ord`,
  which `max` needs for `T`"). A bound that names no interface is `E1202`,
  and so is a bound on a record's or enum's type parameter (bounds go on
  functions). The bounds are erased. Tests: `bounded_generic_uses_the_bound`
  (`tests/strict.rs`), `tests/corpus/check/e1230-*`,
  `e1313-method-not-in-bound`, `e1202-bound-not-an-interface`,
  `tests/corpus/run/generic-bounded`.
- **A medium file calling a full function (#22, D3).** A medium caller's
  value is lent to the full function, so the caller keeps it after the call.
  A parameter the full function takes `owned` needs `move x` (then `x` is
  gone: `E1501`, or `E1503` after a branch) or `x.copy()` at the call; a bare
  non-copy name there is `E1502`, with a hint naming both. `move` is written
  in a medium file only there; anywhere else it is `E1101`. Tests:
  `a_medium_caller_lends_to_a_full_function`,
  `an_owned_parameter_from_medium_needs_move_or_copy` (`tests/strict.rs`).
- **`stick`, copy types and the boundary, written down (#22, D2 and D3).**
  `docs/LANGUAGE.md` has one section that says what `stick` means at each
  strength, which types are copy types (scalars, `Text`; records only once
  `derive(Copy)` exists, #38), and the rule for calls from medium into full.
- **cig 1.21.0.** The `cigscript` dependency moved from tag `v1.20.0` to
  `v1.21.0` (cig-installer carton 0.2.0, row 11). The pin carries CigScript's
  faster tree-walker (#146), whose AST now records where the checker last
  found each name and where a map key was last found, so every pattern on
  `AssignTarget::Var`, `AssignTarget::Member` and `ExprKind::Member` gained
  a field. Thirteen pattern sites in `src/own.rs`, `src/typeck/mod.rs` and
  `src/typeck/lint.rs` were adjusted; no construction sites changed, because
  the lowering writes cig source and cig's own parser builds the AST.
- **`stick` is deeply immutable (#22, D2, rule (a)).** At
  strength medium and above, writing through a `stick`-bound path is
  `E1215`: a field write (`p.x = 2`), an element write (`xs[0] = 1`), and
  any in-place method (`.push`, `.pop`, `.insert`, `.remove`, `.set`,
  `.delete`, `.clear`) on a list or map reached from a `stick` root. The
  method list matches cig's own `own.rs::MUTATORS` and the entries in
  CigScript's `stdlib/methods.rs` that call `borrow_mut`. Mild is
  CigScript's as-is rule and keeps the acceptance it had; a `.cig` file
  never gets a new error, and the find comes back as a hint when the file
  is read as medium. New tests:
  `stick_is_deeply_immutable`, `a_mild_file_may_mutate_through_a_stick`,
  `a_cig_file_with_a_stick_mutation_is_not_refused` (`tests/strict.rs`),
  `tests/strict/d2-*.cigar` + `ok-d2-*.cigar`. The superset test
  (`tests/superset.rs::turning_up_is_additive`) now carries `E1215` as a
  new error category medium and full add, the same way it already carried
  ownership errors and `W1230` for full.

## 0.1.0 — 2026-11-12

The first release: three strengths of CigarScript (mild, medium and
most of full), the checker and runner, the formatter, the language
server, the editor packages, the benchmark suite, releases that ship
`cigar` and `cigar-lsp` together, and the licensing move to
FSL-1.1-ALv2.

- **Releases ship `cigar-lsp` beside `cigar`, in one archive per machine
  (#16).** The `release.yml` workflow runs on a tag `vX.Y.Z` and builds
  `cigar` and `cigar-lsp` for Linux x86_64 and aarch64 (musl, static),
  macOS x86_64 and aarch64, and Windows x86_64 (MSVC). Each build is one
  archive, `cigar-vX.Y.Z-<os>-<arch>.tar.gz`, holding `bin/cigar` and
  `bin/cigar-lsp` (`.exe` on Windows), with a `.sha256` beside it; the
  draft release also carries `SHA256SUMS`, build attestations
  (`actions/attest-build-provenance@v2`), `LICENSE`, `NOTICE` and
  `THIRD-PARTY-NOTICES.md`. A tag is the only trigger; the workflow checks
  that the tag matches `Cargo.toml` before it builds, and leaves the release
  as a DRAFT for a human to read, run the licence gate on, and publish. The
  installer's manifest reads each archive with a shim for both programs, so
  an editor that starts `cigar-lsp` from `PATH` gets the server of the cigar
  the project resolves to (cig-installer#1).
- **The benchmark suite on `cig bench` (#17).** `bench/bench.toml` measures `cigar
  check` at mild, medium and full on generated programs of 100, 1,000, 10,000 and
  100,000 lines, generics-heavy code and exhaustive `match`, and runs cig's shared
  compute set (21 programs) as `cig run` and as mild `cigar run`, each held to cig's
  expected output (`bench/fixtures/same.sh`). The programs come from
  `bench/fixtures/generate.py`, which is reproducible: `bench/fixtures/SHA256SUMS`
  holds every file's sha256. `cigar` writes its phases (`lex`, `gate`, `lower`,
  `typeck`, `own`, `cig`, `run`) as v1 timing lines to the descriptor
  `CIG_TIMINGS_FD` names, and to nothing when it is unset (`src/phases.rs`; the
  variable is not passed on to the program `cigar run` starts). Timings are reported,
  never gated. `.github/workflows/bench-nightly.yml` runs the suite every night on
  cig-script's reusable workflow and keeps the history on `bench-history`. The
  README's "Measuring CigarScript" lists what waits on other issues. `tests/bench.rs`
  has `superset_programs_same_output`, `generated_fixtures_are_reproducible` and
  `strength_phases_reported`. `bench/fixtures/make-big.sh` is replaced by the generator.

- **`cigar fmt`, the tree-sitter grammar and the VS Code extension (#16, part 2).**
  `cigar fmt <path>...` rewrites `.cigar` and `.cig` files in one style with no
  options (two-space indent, spacing and blank lines normalized, every comment
  kept); `--check` changes nothing, names what would change and exits `2`, for
  CI. It reads files with the lexer `cigar check` uses (no second parser), is
  idempotent, and refuses a file whose tokens would change: a formatted file
  has the same diagnostics and the same lowered program. `cigar-lsp` formats
  the document too (`textDocument/formatting`, the same formatter).
  `editors/tree-sitter-cigarscript/` is a grammar with highlight queries and a
  test corpus; `editors/vscode/` is an extension (a TextMate grammar and a
  client that starts `cigar-lsp` from `PATH` or a setting; no telemetry, no
  network; `vscode-languageclient` is its one dependency, built with `npm ci`
  from a committed lockfile). `.github/workflows/editors.yml` builds both and
  runs `cigar fmt --check` on the repository's own files. Style rules:
  [commands](docs/commands.md#cigar-fmt); setup: [editors](docs/editors.md).
  Tests: `tests/fmt.rs` (idempotent over the corpus and CigScript's files,
  comments kept, the same check results, `--check` exits non-zero) and
  a formatting test in `tests/lsp.rs`.

- **A crash in cigar joins the family's one queue (cig-installer#10).** A panic is written
  into cig's ashtray as a report from `cigar-script`, handed over the way `cigo` does it (`cig
  crash submit --origin cigar-script --repo otmof-ops/cigar-script`), or, with no `cig` on the
  machine, written in the same schema (built with cig's own crash code, so the redaction is cig's:
  every path a shape, the command line only the words cigar knows). `ciginstaller crash list`
  shows it and `ciginstaller crash send` files it here. Nothing is sent by the crash itself, and
  `reports = never` (the installer's setting, `CIG_REPORTS`, `CIGI_REPORTS`, cig's own config, or a
  machine lock the installer reports) saves nothing. `src/crash.rs` has the tests: a deliberate
  panic in a child of the test binary leaves one report with `origin` `cigar-script`, and every way
  of saying `never` leaves none.

- **`cigar-lsp`, the language server (#16, part 1).** A second program, built
  from the same crates as the checker (no second parser): the Language Server
  Protocol over stdio. Diagnostics on every change with their codes and
  severities (errors, `W12xx` warnings, a `.cig` file's hints); hover with a
  name's type, an error code's kind of no, and the layers of an `into`,
  `measure` or `within` (the same reading as `cigar explain --layers`);
  go to definition and find references for functions, `stick`/`roll` names,
  parameters, records, enums, fields and the functions of `use`d modules;
  completion of the keywords a strength allows, names in scope, record fields
  after `.` and a module's `pub` names. Framed JSON-RPC is hand-written on
  `serde_json`, so there is no new dependency. Not in this part: `cigar fmt`,
  the VS Code extension and the tree-sitter grammar. Tests: `tests/lsp.rs`
  drives the binary over stdio under a hard timeout.
- **A number out of range inside a list or map is found when the file is
  checked, and a boundary failure names where (#22 L7 and L8).**
  `stick xs: List<u8> = [1, 2, 300]` is `E1510` at the `300` at check time,
  at any depth and in an argument, a `snuff` or a record field, and a
  number the checker can fold (`[b + 10]`) counts. When the values only
  arrive at run time, `E1210` for a list or map now says which one:
  `E1210 xs should be List<u8> and is List: xs[2] is 300, outside u8 (0 to 255)`,
  `value.users[0].age is Text "old", not u8` for `json.parse<T>`. The path is
  worked out only after the value is known not to fit, so the happy path is
  unchanged. Tests: `literals_out_of_range_in_containers_are_found_at_check_time`
  and the `e1210-*-path` cases in `tests/corpus/runtime`.
- **The strictness gaps are found when the file is checked (#22 L1 to L6).**
  At medium and full, `cigar check` now warns of a parameter of a top-level
  `pull` that has no type the body settles (`W1230`, an error at full and
  under `--deny any`), code that cannot run after `snuff`, `cough`, `break`,
  `continue` or a `match` whose arms all end (`W1231`), a `stick`, `roll`,
  parameter or `use` nothing reads (`W1232`, `_` silences it) and a dropped
  result of a pure method or a `-> T` function (`W1233`). `_ = f()` drops a
  result on purpose. `--deny warnings` makes every warning an error. The
  checker also folds whole numbers through `stick`: a sized number out of
  range is `E1510` and a divisor that is `0` is `E502`, both before the
  program runs; what it cannot see is still checked when it runs. A `.cig`
  file is never held to any of it. Tests: `any_parameters_warn_and_full_refuses_them`,
  `unreachable_code_warns`, `unused_names_warn`, `dropped_results_warn`,
  `constant_overflow_is_found_at_check_time`,
  `constant_division_by_zero_is_found_at_check_time`,
  `deny_makes_warnings_errors`, `a_cig_file_is_never_held_to_a_warning`.
- **Shared writes in a parallel loop are refused, and the turns' values come
  back safely (#22 S8).** The turns of a `parallel(threads: N) for` loop will
  run side by side, so a turn writes only what it declares itself: a `roll`
  reassignment, `push`, `pop`, `insert`, `remove`, `set` or a field or index
  write to a name, list, map or record from outside the loop is `E1521`
  (`` `total` is written by every turn of a parallel loop: use a channel, or
  `parallel … reduce` ``), and so is a write through a name the turn made for
  one (`` `grid` (as `row`) ``). Reading is fine, and a channel takes a send
  from any turn. Two forms give the values back:
  `stick squares = parallel(threads: 4) for n in xs collect { n * n }` keeps
  every turn's last line in loop order, and `reduce(+)` (also `*`, `min` and
  `max`, whose order does not change the result) combines them; an empty loop
  reduces to `null`. A body whose last line is a statement, or another
  operator, is `E1522`. Test: `parallel_body_cannot_write_shared`; the corpus
  case that pushed from every turn now collects.
- **The note for a run that cannot ask about `strength full` is said once per
  project**, not on every run, so a CI job at full is not told each time.
- **CigScript 1.20.0** is the version checked against (was 1.18.0): passes
  (`pass.memo`) and the rest of 1.19 and 1.20 check as they run.

- **Mixing and the experience warning (#7).** A mild file may `use` a
  medium or full module (`use` is the one medium word a mild file may write;
  `pub`, `record` and the rest are still `E1101`). The module is checked at
  its own strength, and what the mild file passes is checked when it runs:
  a wrong-typed value stops the run with `E1210`, naming the parameter.
  `strength full` now asks once per project, on `cigar run`, whether the
  person has worked with an ownership checker before; the answer is
  remembered in the person's state folder keyed by the project's root,
  never in the project. A run with no terminal never asks and says so once;
  `strength_full_warning = off` in the person's config turns it off. New
  `cigarscript::experience` is what cig-compile calls for the same notice
  on `cigcompile build`. `docs/LANGUAGE.md` has both.
- **Contextual keywords and raw identifiers (#22 D1 and L9).** The words
  CigarScript adds are keywords only where their syntax begins (`match x {`,
  `record Name`, `use path`, `layer name`, `move x`, `parallel(...) for`...).
  After a `.` and as a map or record key they are names, so a `.cigar` file
  can read `r.match` from parsed JSON or the `.layer` of a box: cig-orchestrator's
  `orchestrate.cig`, read as `.cigar`, no longer gets 63 refusals (45 `layer`, 18
  `use`). As a variable name, a reserved word is `E1105`, "`match` is a reserved
  word in `.cigar` files; rename it, or write `r#match`", and `r#match` works at
  medium and full. Below the strength that reserves it, a name that shadows a
  keyword is allowed with the new warning `W1234`. `E1101` now fires on the
  syntax (`match x {`), not on a variable called `match`. `strength` after a
  `.` or as a key is a name too. `docs/LANGUAGE.md`'s "Reserved words" has the
  rules; `tests/strict/` and `tests/corpus` have the cases.
- **Held to Rust's standard, moves (#22 S5, S6, S7).** At `full`, binding a
  list, map, record or channel moves it (`stick alias = data`, storing it in a
  container, sending it): using the old name is `E1501`; `.copy()` copies. A
  `pack` that only reads a name borrows it, and giving the name away while the
  function is used later is the new `E1503`; `move pack(...) => ...`, a stored
  or sent function, or one that gives a name away owns what it captures. A
  name given away on some paths is moved after they join, also `E1503`, naming
  the branch; paths that end in `snuff` or `cough` do not join, and a `break`
  joins after the loop. A name the check cannot type is treated as a copy.
  `tests/strict/` has each program with its code (`binding_moves_at_full`,
  `closure_capture_borrows_or_moves`, `possibly_moved_is_moved`);
  `docs/LANGUAGE.md` has the three rules.
- **`Result<T, E>` and `?` (#2).** `Result` is built in, with the variants
  `Ok(value)` and `Err(error)` written bare, `match`ed exhaustively and
  checked like any generic enum. `e?` on a `Result` in a `pull` that returns a
  `Result` with a fitting error gives the `Ok` value or returns the `Err`; any
  other `?` is the new `E1219`. A `cough` in a function that returns a
  `Result` is its `Err` (`E1201` when it is not the error type), and
  `attempt(call)` turns what a call coughs into an `Err`. A file's own enum
  named `Result` keeps its meaning. `docs/LANGUAGE.md`'s "Types, values and
  checks" is final, with the rules written, and `tests/corpus` has the
  `Result`, `?` and `cough` cases (listed in its README) with their expected
  errors.
- **Held to Rust's standard, first four (#22 S1-S4).** `tests/strict/` has each
  program from the issue with its error, run by `tests/strict.rs`.
  A `T?` used as a `T` (method, field, index, arithmetic) is `E1209` until it
  is narrowed; a function with a result type must `snuff` on every path
  (`E1217` at the closing `}`); `List`, `Map` and `Channel` are invariant, with
  a read-only covariant `ListView<T>` for the case that needs it (`E1201` says
  why and points at `.copy()`; writing through a view is `E1215`); function
  parameters are contravariant, and `Any` no longer stands in for a type in a
  parameter. `docs/LANGUAGE.md` stops documenting covariance.
- **A latent error in a `.cig` file is a hint (#1).** `cigar check` and `cigar run`
  check a `.cig` file again as medium and say each error that finds, which
  CigScript only hits when the line runs, as `hint[E1216 check]: this would be
  an error at strength medium: ...` on stderr. The file is accepted as `cig`
  accepts it and runs as `cig run` runs it, with the same output and exit; no
  `.cig` file gets a new error. `Checked` carries them as `hints`. Written
  into `docs/LANGUAGE.md` as final, with the leftover wording for #1 and #4
  gone from it.
- **The rules for calling Rust and C (#5).** `docs/LANGUAGE.md` has them:
  `foreign "c"` signatures with linking in `cigar.toml`, `#[cigar::export]`, a
  foreign function effectful unless `pure`, called only inside a burn,
  journaled as irreversible unless it comes with a snapshot and an undo, the
  doctor's check of `pure`, and the guard still watching. The implementation
  is not built; `foreign` is still `E1102`.
- **The memory decision (#3).** `docs/decisions/0002-memory.md`, accepted:
  automatic by default, reference counting with reuse, a cycle collector,
  ownership at full with borrows scoped to a block, and copy or wrap at the
  full-to-medium boundary. It carries a measurement of plain ownership,
  reference counting and a tracing collector on three programs
  (`bench/memory-options`), beside today's runtime (the `memory` groups of
  `bench/bench.toml`).
- **`cigar explain --layers file:line:col` (#13).** It peels the `into`,
  `measure` or `within` at a place back to CigScript's core: which layer was
  chosen, for which type, where the meaning came from, the enclosing `within`
  blocks outermost first, and one line per level (full, medium, mild, core).
  `--json` prints one object. It reads the choices the checker made, so it
  cannot disagree with a run.
- **`into` a channel** sends the value (`rows into workers`), checked against
  the channel's element type like `into` a list.
- **`within timeout(d)` (#13).** The design named it and did not say what it
  means; the rule is written in the language reference first: a deadline taken
  when the block starts, checked at the top of every `for` and `while` pass
  in the block and once at its end, and past it a cough, `E1404`, so the
  burns roll back or a `within retry` around it tries again. No limit is
  `E1405`. A context that is not built is still `E1102`.
- **The hidden-effect note.** `rows into "report.csv"` outside a `burn` now
  says why: "`into` means *write file* here, because `"report.csv"` is a Path".
- Tests for the design document's examples 1, 2 and 4 (compile, run, and the
  `--layers` reduction checked); example 3 waits on #14.
- **License: FSL-1.1-ALv2 from the next release.** The code moves from Apache-2.0 to
  the Functional Source License 1.1 with an Apache-2.0 future license: free to
  use, study, change and share, not to sell or to offer in a competing
  product or service, and each version becomes Apache-2.0 two years after it
  is made available. Every commit before this change stays Apache-2.0 (there has been no release) and can't be taken back; the last Apache-2.0
  commit is the tag `apache-2.0-last`, and [LICENSING.md](LICENSING.md) holds
  the table. `LICENSE` is the publisher's text, `LICENSES/FSL-1.1-ALv2.txt`
  carries it beside the others, and `NOTICE`, `REUSE.toml`, the Cargo
  `license` fields, every SPDX header, the README and the trademark policy
  say the same. Documentation stays CC BY 4.0. Contributions now come in
  under the contributor agreement (`.github/CLA`, signed by a comment and
  recorded by the `cla` workflow) instead of the DCO. Decision record:
  `docs/decisions/0001-licence.md` (cig-installer#27).
