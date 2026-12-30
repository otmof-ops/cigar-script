# CigarScript: the language

**Status: draft.** This is the reference the checker is built from. Mild,
medium and full are built, with the exceptions the [feature table](#the-feature-table)
marks. The design questions #1, #3, #4 and #5 are decided and written here
as final. What is still marked **provisional** follows the recommendation in
its own design question and says what changes if the decision goes another
way.

CigarScript is CigScript grown deeper, one **strength** at a time. Every
CigScript program is CigarScript at the mild strength, and the same rule
holds at every strength: nothing touches the world outside a `burn { }`.

## Files and strengths

| file | strength | what the checker accepts |
|---|---|---|
| `.cig` | always **mild** | exactly what `cig check` accepts, forever: no new errors, ever; the deeper checker's findings come as [hints](#a-cig-file-gets-hints-never-errors) |
| `.cigar` | the one it declares, **mild** when it declares none | the features of its strength and below |

- A `.cigar` file declares its strength with `strength mild`, `strength
  medium` or `strength full` as its **first statement**. Comments and
  blank lines may come before it. A declaration anywhere else, or a word
  other than the three, is `E1103`.
- **Turning up is additive.** Changing `strength mild` to `strength medium`
  never breaks a file: every word below is reserved in `.cigar` files at
  every strength, so no name a mild file uses can become a keyword when
  the strength goes up. *(Provisional.)* Turning up to `strength full`
  adds the ownership rules and nothing else: a file that gives a list, map,
  record or channel away and uses it after gets `E1501` or `E1503` there,
  as it would in Rust, and every other error stays as it was.
- **Turning down is checked.** `cigar check --strength mild` on a medium
  file lists every feature it uses above mild, each with its place.
- **A `.cig` file gets hints, never errors.** The superset is exact and it
  stays exact (#1, decided): every CigScript program is valid CigarScript,
  and a `.cig` file keeps CigScript's own acceptance forever, so no release
  of cigar gives a `.cig` file a new error. What the medium checker would
  find in it, and CigScript only hits when the line runs (or never, on a
  path that does not run), is said as a **hint**, through cig's renderer,
  on stderr:

  ```text
  hint[E1216 check]: this would be an error at strength medium: `add` takes 2 argument(s), given 1
    --> latent.cig:3:11
  ```

  `cigar check` still says `checked` and exits `0`, and `cigar run` runs the
  file exactly as `cig run` runs it: the same output and the same exit, the
  failing line failing where it always did. A hint has the code the error
  would have, so `cig explain E1216` says what it means. Under `--json`,
  `cigar check` writes each hint as a diagnostic object with that message.
  A `.cig` file CigScript itself rejects gets CigScript's error and no
  hints. To have the findings as errors, rename the file to `.cigar` and
  declare `strength medium`: that is what `.cigar` is for.
- **Strengths mix across files** in one project. A module is a file at
  medium or full (`pub` is medium's word), so a medium file can use a full
  module and a full file a medium one, each checked at its own strength. A
  **mild file may `use` a module** too (decided, #7): `use` is the one medium
  word a mild file may write, and the module is checked at its own strength,
  not the file's. A mild file may not write `pub`, `record` or any other
  medium word. At the call, the types are inferred where the checker can
  see them, and what a mild file passes in is **checked when it runs**: a
  value that does not fit a typed parameter stops the run with `E1210`,
  naming the function and the parameter (`double: n should be Int and is
  Text`).
- **The experience warning** for `full`. The first `cigar run` or
  `cigcompile build` of a `strength full` file in a project explains what
  full asks (Rust's ownership rules) and asks whether to go on. A yes is
  remembered for that project and never asked again; a no stops the run and
  is not remembered. What is remembered is in the person's state, keyed by
  the project's root (the nearest folder with `cigar.toml`, `.cig-version`
  or `.git`, else the file's folder), in `$XDG_STATE_HOME/cigar/full-warning`
  (`~/.local/state/cigar/` without it); **nothing is written in the project**.
  A run that is not interactive (no terminal to answer on) never asks: it
  goes on, says once that it did not ask, and remembers nothing, so the next
  run in a terminal asks. `strength_full_warning = off` in
  `$XDG_CONFIG_HOME/cigar/config` (`~/.config/cigar/config`) turns the
  notice off for that person everywhere. `cigar check` never asks.

## The feature table

Each feature belongs to the lowest strength where it cannot surprise
someone who doesn't know it exists (#4, decided). The checker's feature table is generated from the
table below at build time; a row added here is a row the checker knows.

`detect` is how the checker finds a use:
- `word:W` is the word `W` where its syntax begins (see [Reserved words](#reserved-words)):
  a `W` after a `.` or written as a map key is a name, never a use of the feature;
- `annotation` is a type written on `stick`, `roll`, a `pull` parameter
  (`name: T`) or a `pull`'s result (`-> T`).

`built` says whether the feature works yet: `no` means a file at the
right strength gets `E1102` (*not built yet*) instead of a result.

<!-- features:begin -->
| feature | strength | detect | issue | built |
|---|---|---|---|---|
| type annotations | medium | annotation | #8 | yes |
| typed coughs | medium | word:coughs | #8 | yes |
| records | medium | word:record | #9 | yes |
| enums | medium | word:enum | #9 | yes |
| pattern matching | medium | word:match | #9 | yes |
| modules | medium | word:use | #10 | yes |
| exports | medium | word:pub | #10 | yes |
| interfaces | medium | word:interface | #10 | yes |
| implementations | medium | word:impl | #10 | yes |
| `into` on built-in types | medium | word:into | #13 | yes |
| `measure` on built-in types | medium | word:measure | #13 | yes |
| owned values | full | word:owned | #12 | yes |
| borrows | full | word:borrow | #12 | yes |
| moves | full | word:move | #12 | yes |
| parallel loops | full | word:parallel | #12 | yes |
| channels | full | word:channel | #12 | yes |
| unchecked blocks | full | word:unchecked | #12 | no |
| context blocks | full | word:within | #13 | yes |
| calls into Rust and C (`foreign`) | full | word:foreign | #5 | no |
| new layers | full | word:layer | #13 | yes |
<!-- features:end -->

Everything CigScript has is mild: `stick`, `roll`, `pull`, `burn`,
`unburn`, `cough`, `exhale`, loops, lists, maps, the standard library,
hops, `pack` and `touches`.

Three things above are written with no reserved word of their own, and
are checked at the strength that owns them: a type that is a sized number
(`u8` to `u64`, `i8` to `i64`), `Bytes` or `Channel<T>` is `E1101` below
full wherever it is written.

## How a file is checked and run

A mild file goes to CigScript as it is. A medium or full file is
**lowered**:

1. The file's constructs are rewritten **in place** into CigScript text that
   keeps every line on the line it was written on: annotations become
   spaces, a construct is rewritten inside its own lines, and what it needs
   (record constructors, `impl` methods, the run-time checks, the modules)
   is appended after the last line. Names the lowering makes start `_cg_` or
   `__cg_`, which a `.cigar` file may not use (`E1104`).
2. The type checker reads the result, with what lowering learned about
   the file's declarations beside it, and at full the ownership checker
   does too. Every diagnostic is placed back in the file as written.
3. What the checker decided (which layer, which `impl`, which range check)
   is applied to the text.
4. CigScript's own check reads the text exactly as `cig check` would.

`cigar run` runs that text as a cig program: plans, journals, rollback and
run records are cig's, and an error names the `.cigar` file and its line.
A **run-time** error shows the line as written, with a caret under the
statement or expression. The one exception is an error inside a module's
code, which is reported past the end of the file with the lowered text.
A program `cigcompile build` made of the file shows a run-time error the
same way: every program of a medium or full file carries the file as written
and the lowering's map of it, and cig's runtime shows the place from them.
The types you write also make that program faster: the compiler takes each
as a guess of what a value is, which its machine code checks where the value
is made, so a type that does not hold at run time (a value that came through
an `Any`) costs a compare and never changes what the program does.
Every construct is defined by what it lowers to, which is what keeps the
whole language CigScript underneath.

## Errors

CigarScript's errors are cig's: the same four kinds of no, a stable code,
a kind, a span and `cig explain`. These codes are registered in cig's
error registry when CigarScript first ships, so `cig explain E1101` has a
page; until then the message carries the whole explanation.

**The gate**

| code | kind | when |
|---|---|---|
| `E1101` | check | a feature above the file's strength: names the feature, the strength that allows it, and the line to add. A medium file may write `move x` only as the argument of a full function's `owned` parameter |
| `E1102` | check | a feature the file's strength allows, which this version has not built yet: names the issue it waits on. Today: `foreign`, `unchecked`, a `within` context other than `retry`, `parallel` and `timeout`, an operator on a record inside `${...}`, and `m[k] += x` on a map with keys that are not text |
| `E1103` | check | a strength declaration that is not the first statement, or names no strength |
| `E1104` | check | a name that starts `_cg_` or `__cg_`. As kind `internal`: the file lowered to CigScript cig refuses, which is a bug in `cigar` |
| `E1105` | check | a reserved word where a name goes (`stick match = 1`), in a file whose strength reserves it; or `r#word` and `r_word` both written. The message names the word and offers `r#word`. A record, an enum or a type parameter named like a built-in type (`record Set<T>`, `enum Text`, `pull f<Int>`; all but `Result`, which a file may declare): "`Set` is a built-in type", at the name, since wherever a type is written the name is the built-in one. Also, at medium and full, `type_of` declared at a file's top level (`pull type_of(v)`, `stick type_of = ...`, a `use` that brings one in): every check of a declared type asks cig's `type_of`. Inside a function the name is free |
| `W1234` | warning | a name that shadows a keyword the file's strength does not reserve yet: "`match` will be a keyword if this file goes to medium" |
| `W1230` | warning, error at full | an `Any` nobody wrote: a parameter of a top-level `pull` with no type that the body does not settle ("`x` is `Any`: write its type"), or a `roll` with no written type that a later assignment makes `Any`. An error at full and under `--deny any` |
| `W1231` | warning | code after a `snuff`, `cough`, `break`, `continue`, or a `match` or `if` whose every branch ends: "this code can never run" |
| `W1232` | warning | a `stick` or `roll`, a parameter, or a `use` that nothing reads; a name that starts `_` is meant, and a `pub stick` or `pub roll` is what the module gives, read by the files that use it |
| `W1233` | warning | the result of a pure method (`xs.copy()`) or of a `-> T` function dropped; `_ = f()` says it is meant |

**Types, records and `match`** (medium)

| code | when |
|---|---|
| `E1201` | a value does not fit the type expected: a call's argument, an annotated `stick` or `roll`, a record or variant field, a list or map item. The span is on the value, with a note naming the signature or annotation. Two types that are written alike (a type parameter named like a record) are said by where each comes from, never as "expected `Box`, found `Box`" |
| `E1202` | a type that is not one: no record, enum or type parameter has that name; a type or a declaration written wrongly |
| `E1203` | a type given the wrong number of type arguments (`List<Int, Text>`) |
| `E1204` | a field a record does not have is read |
| `E1205` | a record literal leaves a field out. Also coughed at run time when the fields are not known until then |
| `E1206` | a record literal gives a field the record does not have. Also at run time |
| `E1207` | a variant the enum does not have |
| `E1208` | a variant given the wrong fields: too many or too few, a name it does not have, names and positions mixed, or a variant that carries fields built without them. Also at run time |
| `E1209` | `null` where the type is not optional; a `T?` used as a `T` (a method, a field, an index, arithmetic, `<`, `x += 1`, a `for` over it, an index or an end of a range) with no check for `null` that holds there |
| `E1211` | a `match` that does not cover every case: lists the missing ones |
| `E1212` | a `match` or an arm `cigar` cannot read: a pattern it does not know, an arm with no `=>`, a `match` nested as an arm's result, or a `match` that is neither a statement nor bound by `stick`, `roll`, an assignment or `snuff` |
| `E1213` | a block as the arm of a `match` used as a value |
| `E1214` | a record that names a field twice, an enum that names a variant twice, or a record, enum or interface name declared twice: in the file, in the file and a module it uses (named), or in two modules the file uses (said at the second `use`) |
| `E1215` | an assignment to a `stick`, a write through a `stick`-bound path (its field, element, or a mutating method), or an attempt to write a `ListView<T>` |
| `E1216` | a call with the wrong number of arguments |
| `E1217` | a `snuff` whose value is not the function's declared result; a `snuff` with no value, or a path that ends with none, in a function declared `-> T` |
| `E1218` | a `cough` of a record the function's `coughs` list does not hold |
| `E1219` | a `?` that cannot send its error anywhere: outside a function, inside a `pack`, in a function whose result is not a `Result`, on a value that is not a `Result`, or with an error that does not fit the function's. Also coughed at run time when an untyped value reaches `?` and is not a `Result` |
| `E1230` | a type argument doesn't implement a bound: the type a call gives a bounded type parameter has no `impl` of one of its interfaces ("`Point` doesn't implement `Ord`, which `max` needs for `T`"); the hint names the bound and the `impl` to write. Also a generic `impl` whose pattern fits a type its own bound does not hold for, and an operator on a record or a bounded `T` with no `impl` of the operator's interface ("`Vec2` doesn't implement `Add`, which `+` needs"); and a `Map<K, V>` key or `Set<T>` element type without `Hash` or `Eq` |
| `E1231` | `impl`s that break coherence: two `impl`s of one interface whose types can be the same type (named both, with the first one's line, or its module when a module the file uses wrote it), or an `impl` of a module's interface for a type this file does not declare (an orphan) |
| `E1232` | `derive(X)` on a record or enum with a field that does not implement `X` (named, with its type); `derive(Copy)` with a field that is not a copy type; `derive(Json)` with a field that has no JSON form; `derive(Default)` on an enum |
| `E1210` | **at run time**: a value entering a typed place does not fit it (`E1210 double: n should be Int and is Text "x"`, ``E1210 what goes into `xs` should be Int and is Text "a"``). For a list or map the message names the path to the first part that does not fit: `E1210 xs should be List<u8> and is List: xs[2] is 300, outside u8 (0 to 255)`, `m.users[0].age is Text "old", not u8`. The path starts at the name the value was given (`xs`, `m`, `Pixel.shades`), or at `value` for a place with no name of its own (a result, `json.parse<T>`) |

**Modules and interfaces** (medium)

| code | when |
|---|---|
| `E1301` | a module that cannot be found; a module that does not check (names its first error, at the `use` line); a `use` that names no module; a file with no folder to find modules from |
| `E1302` | modules that use each other in a cycle: names the cycle |
| `E1303` | a name a module has but does not mark `pub`: a function or value brought in with braces, or a record or enum used by name or as `plan.Name` |
| `E1304` | a name a module does not have: in the braces of a `use`, or a type written `plan.Name` |
| `E1305` | **at run time**: a method of an `impl` a module writes, called before the module has run as far as the `impl`: from a function written above the `use` and called above it, or from a statement of the module that stands above its own `impl` and hands a value to another module's function. The module's own functions are no different: `plan.f` is there once `use tools.plan` has run |
| `E1311` | an `impl` that leaves out a method its interface declares, or an `impl` written wrongly |
| `E1312` | an `impl` method whose signature is not the interface's |
| `E1313` | a method called on a type that has no `impl` giving it that method; a method a built-in type does not have (`n.len()` on an `Int`); on a bounded type parameter, a method none of its bounds declares |

**Layers** (medium and full)

| code | when |
|---|---|
| `E1401` | a layer with two meanings for one type: names both |
| `E1402` | a layer with no meaning for the type: says what to declare. Also a layer declaration written wrongly, and a run-time cough when the type was not known until then |
| `E1403` | `break` or `continue` inside `within retry` that would leave the block (the block runs inside a loop of its own) |
| `E1404` | cough, at run time: a `within timeout` block ran past its deadline |
| `E1405` | `within timeout` written without a limit |
| `E303` | `into` a path outside a `burn`: an error at the top level and a warning inside a function. It is cig's own code, the one `fs.write_text` gets. The message says which layer made it an effect and why: "`into` means *write file* here, because `"report.csv"` is a Path" |

**Full**

| code | when |
|---|---|
| `E1501` | a name used after it was given to an `owned` parameter, to `move`, to a binding or a container, or into a `move pack`: names the line it went |
| `E1502` | a `borrow` parameter returned, stored (`push`, `insert`, `set`) or given away; at medium, a non-copy name given to a full function's `owned` parameter without `move` or `.copy()`, or put in a literal given to one; at medium and full, a field or element of a held value given to `owned`, and a function with an `owned` parameter used as a function value (the value is lent, see [calls from medium into full](#stick-copy-types-and-calls-from-medium-into-full)); a part of a value, a name from outside a function, or a parameter with no mode, stored or given away |
| `E1503` | a name given away on some paths and used after they join (names the branch); a name given away while a function value that borrows it is used later; a value given away while a name for a part of it, or a function that reads it, is used later |
| `E1510` | a number outside its sized type: at check time for a number the checker can work out (written out, including inside a list or map written out, at any depth: `stick a: u8 = 300`, `stick xs: List<u8> = [1, 2, 300]`; or a `stick` of numbers through `+ - * / %`: `stick c: u8 = b + 10` with `stick b: u8 = 250`), **at run time** for one that is computed (`E1510 c is 300, outside u8 (0 to 255)`) |
| `E1520` | **at run time**: a send on a closed channel |
| `E1521` | a turn of a `parallel` loop writes a name, list, map or record declared outside the loop, directly or through a name for it made in the turn (`` `total` is written by every turn of a parallel loop ``) |
| `E1522` | a `parallel … collect` or `reduce` body whose last line is not a value, or a `reduce` operator other than `+`, `*`, `min` or `max` |

The run-time codes (`E1205`, `E1206`, `E1208`, `E1210`, `E1219`, `E1305`, `E1402`,
`E1510` and `E1520`) are coughs whose message starts with the code. `try` and `ashtray`
catch them, and the caught value has `code` and `message`.

```sh
$ printf 'strength mild\n\nrecord Move { from: Path, to: Path }\n' > moves.cigar
$ cigar check moves.cigar
Don't see any cigarettes.
error[E1101 check]: using records needs strength medium; this file is mild
  --> moves.cigar:3:1
  |
3 | record Move { from: Path, to: Path }
  | ^^^^^^
  = hint: to use it, put `strength medium` at the top of the file
  = explain: cig explain E1101
```

## Grammar

This is the grammar of what `cigar` reads. The rest of a file is CigScript,
whose grammar is `cig`'s own and is read by `cig`'s parser, never a second
one: `cigar` lowers each construct below to CigScript and hands the result to
the same parse and check `cig check` runs.

Notation is ISO 14977 EBNF: `,` follows, `|` chooses, `[ ]` is optional,
`{ }` repeats, and `(* *)` is a comment. *(Provisional: every construct below
follows its design question, and changes with it.)*

```ebnf
file            = { separator } , [ strength-decl , end ] , { item } ;

strength-decl   = "strength" , strength-word ;
strength-word   = "mild" | "medium" | "full" ;

separator       = newline | ";" ;
end             = newline | ";" | end-of-file ;

item            = [ "pub" ] , declaration | statement ;   (* statement: CigScript's *)
declaration     = pull-decl | record-decl | enum-decl | interface-decl
                | stick-decl ;
```

### Types (medium; #8)

```ebnf
type            = base | type , "?" | fn-type | named ;
base            = "Any" | "Null" | "Bool" | "Int" | "Float" | "Text" | "Path"
                | "List" , [ "<" , type , ">" ] | "ListView" , "<" , type , ">"
                | "Map"  , [ "<" , [ type , "," ] , type , ">" ]   (* a key that is not text, #38 *)
                | "Set"  , "<" , type , ">" ;                         (* #38 *)
fn-type         = "(" , [ type , { "," , type } ] , ")" , "->" , type ;
named           = [ name , "." ] , name , [ "<" , type , { "," , type } , ">" ] ;
                  (* a record, an enum or a type parameter; `plan.Move` is the
                     record `Move` of the module used as `plan` *)

(* full only *)
sized           = "u8" | "u16" | "u32" | "u64" | "i8" | "i16" | "i32" | "i64" ;
full-type       = sized | "Bytes" | "Channel" , "<" , type , ">" ;

annotated       = ( "stick" | "roll" ) , name , [ ":" , type ] , "=" , expr ;
pull-decl       = "pull" , name , [ type-params ] , "(" , [ param , { "," , param } ] , ")" ,
                  [ "->" , type ] , [ "coughs" , name , { "," , name } ] ,
                  [ where-clause ] , block ;
type-params     = "<" , type-param , { "," , type-param } , ">" ;
type-param      = name , [ ":" , bounds ] ;   (* bounds on a function's only, #38 *)
bounds          = name , { "+" , name } ;    (* each an interface *)
where-clause    = "where" , name , ":" , bounds , { "," , name , ":" , bounds } ;
param           = [ "owned" | "borrow" ] , name , [ ":" , type ] ;
```

A bare `List` or `Map` is `List<Any>` or `Map<Any>`. The type of a `pack`'s
parameters is written the same way (`pack(a: Int) => a + 1`). A name with no
annotation is `Any`, unless local inference knows better.

### Records and enums (medium; #9)

```ebnf
record-decl     = "record" , name , [ type-params ] , [ derive ] ,
                  "{" , [ field , { sep , field } ] , "}" ;
field           = name , ":" , type , [ "=" , literal ] ;   (* a default, #38 *)
derive          = "derive" , "(" , name , { "," , name } , ")" ;
record-literal  = name , "{" , [ name , ":" , expr , { sep , name , ":" , expr } ] , "}" ;

enum-decl       = "enum" , name , [ type-params ] , [ derive ] , "{" , variant , { sep , variant } , "}" ;
variant         = name , [ "(" , ( named-field | type ) , { "," , ( named-field | type ) } , ")" ] ;
named-field     = name , ":" , type ;
variant-value   = name , "." , name , [ "(" , args , ")" ] ;

sep             = "," | newline ;
```

A record literal is not allowed in the head of an `if`, `while` or `for`:
wrap it in parentheses. Positional variant fields are `_0`, `_1`. A variant
with named fields is built with its arguments in order or by name in any
order.

### `match` (medium; #9)

```ebnf
match           = "match" , expr , "{" , arm , { arm-sep , arm } , "}" ;
arm             = pattern , [ "if" , expr ] , "=>" , ( expr | statement | block ) ;
arm-sep         = "," | newline ;
pattern         = "_" | literal | name
                | [ name , "." ] , name , "(" , [ sub , { "," , sub } ] , ")"
                | name , "{" , field-pat , { "," , field-pat } , "}" ;
sub             = "_" | literal | name ;
field-pat       = name , [ ":" , ( "_" | literal | name ) ] ;
```

A `match` is a statement, or a value after `stick`, `roll`, an assignment or
`snuff`; in a value, each arm is an expression. Exhaustiveness: over an
enum, every variant, or `_` or a name; over `Bool`, `true` and `false`; over
`T?`, `null` and a name; otherwise `_` or a name. An arm with a guard does
not count as covering its pattern.

The name a pattern gives a part of the value has the part's declared type,
with the arguments of the value's own type put in: over a `Maybe<Int>` the
`v` of `Some(v)` is an `Int`, over a `Result<Int, Text>` the `v` of `Ok(v)`
is an `Int` and the `e` of `Err(e)` a `Text`. Over a value nobody typed it
is an `Any`, checked where it meets a type.

### Interfaces and implementations (medium; #10)

```ebnf
interface-decl  = [ "pub" ] , "interface" , name , "{" , { method-sig } , "}" ;
method-sig      = "pull" , name , "(" , [ "self" , { "," , param } ] , ")" , [ "->" , type ] ,
                  [ block ] ;                       (* a block is the default, #38 *)
impl-decl       = "impl" , [ type-params ] , name , "for" , type , [ where-clause ] ,
                  "{" , { pull-decl } , "}" ;
```

A call `x.m(...)` uses the `impl` the type of `x` selects **when the checker
knows the type**, and a run-time choice by the value's record or enum name
or CigScript type when `x` is `Any`. In a signature of an interface, `Self`
is the implementing type.

- **Generic implementations** (#38). `impl<T: Show> Show for List<T> { ... }`
  is a pattern: a `List<Point>` has `Show` through it when `Point` has `Show`,
  and a `List<List<Point>>` through it twice. A type the pattern fits whose
  bound does not hold is `E1230`. Inside the methods, a `T` has the methods
  of its bounds. When the type is known the call goes straight to the
  pattern's method; when it is `Any`, the run-time choice reads a list's or
  map's elements too, so `impl Show for List<Int>` and
  `impl Show for List<Text>` are told apart by what the list holds.
- **Coherence** (`E1231`). Two `impl`s of one interface whose types can be
  the same type overlap (`List<Int>` and `List<T>`, or one `impl` written
  twice), and there is no specialization: one has to go. An `impl` belongs
  in the module that declares the interface or the one that declares the
  type: implementing a module's interface (`pub interface`, brought in by
  `use`) for a built-in type or for another module's record is an orphan.
- **Default methods** (#38). A method written with a body in the interface is
  its default: an `impl` that leaves it out gets it, one that writes it
  overrides it. In the default, `self` is a `Self` bounded by the interface,
  so it calls the interface's other methods, as the implementing type has
  them.

```cigar
strength medium

interface Show {
  pull show(self) -> Text
  pull twice(self) -> Text {
    snuff self.show() + ", " + self.show()
  }
}

record Point { x: Int }

impl Show for Point {
  pull show(self) -> Text {
    snuff "p${self.x}"
  }
}

impl<T: Show> Show for List<T> {
  pull show(self) -> Text {
    roll parts: List<Text> = []
    for x in self {
      parts.push(x.show())
    }
    snuff parts.join(" ")
  }
}

stick ps: List<Point> = [Point { x: 1 }, Point { x: 2 }]
exhale ps.twice()
```

### The standard interfaces, operators and `derive` (medium; #38)

The prelude has these interfaces. A file has one when it names it (in a
bound, an `impl` or a `derive`) and does not declare an interface of that
name itself, so a file that names none lowers as it always did.

| interface | method | gives | the built-in types' `impl`s |
|---|---|---|---|
| `Eq` | `eq(self, other: Self) -> Bool` | `==`, `!=` on records and enums | `Int`, `Float`, `Bool`, `Text`, `List<T: Eq>`, `Map<V: Eq>` |
| `Ord` | `cmp(self, other: Self) -> Int` (negative, `0`, positive) | `<`, `<=`, `>`, `>=` | `Int`, `Float`, `Text`, `List<T: Ord>` (lexicographic) |
| `Hash` | `hash(self) -> Text` | a key no other value has: `Map<K, V>` keys and `Set<T>` elements | the scalars, `Text`, `List<T: Hash>` |
| `Show`, `Debug` | `show(self) -> Text`, `debug(self) -> Text` | the text of a value | the scalars, `Text`, `List<T>`, `Map<V>` |
| `Default` | `default() -> Self` | `Point.default()` | `0`, `0.0`, `false`, `""`, `[]`, `{}` |
| `Clone` | `clone(self) -> Self` | a copy | the scalars, `Text`, `List<T>`, `Map<V>` |
| `Add`, `Sub`, `Mul`, `Div`, `Rem` | `add(self, other: Self) -> Self`, ... | `+ - * / %` | `Int`, `Float`; `Add` also `Text`, `List<T>` |
| `Neg` | `neg(self) -> Self` | `-x` | `Int`, `Float` |
| `Index` | `index(self, key: Any) -> Any` | `x[k]` | `List<T>`, `Map<V>` |
| `Json` | `to_json(self) -> Text` | `x.to_json()`, and `T.from_json(text)` | only by `derive(Json)` |

A list's own methods go by these too: `xs.sort()`, `xs.min()`, `xs.max()`
and `xs.sort_by(key)` with a record or an enum as its key order by the
type's `impl Ord` where it has one, and `xs.unique()` tells two apart by
its `impl Eq`, as `<` and `==` do. The sort gives a new list and keeps the
order of items that compare equal; `min` and `max` give the first of the
least and of the most. A list of anything else is cig's to sort.

`Path` is text, and has the `Text` impls. The arithmetic interfaces take and
give `Self`, and `Index` gives `Any`, until interfaces have associated types.
An `impl` of a standard interface for a record of the file is never an orphan;
one for a built-in type overlaps the prelude's (`E1231`).

- **Operators.** On a record or an enum, `a + b` is `add(a, b)`, `-a` is
  `neg(a)`, `a < b` is `cmp(a, b) < 0`, `a == b` is `eq(a, b)` and `a[k]` is
  `index(a, k)`. A record with no `impl` is `E1230` at the operator ("`Vec2`
  doesn't implement `Add`, which `+` needs"), except `==` and `!=`, which
  compare a record with no `impl Eq` field by field, as they always have. On a
  bounded `T` the operator goes through the bound (`E1230` without it); on an
  unbounded `T` and on the built-in types it is CigScript's operator, so a
  `.cig` file means what it meant. Inside `${...}` an operator on a record is
  not lowered yet (`E1102`): work it out in a `stick` first.
- **`derive`.** `record Point derive(Eq, Ord, Hash, Show, Debug, Default, Clone) { ... }`
  (and the same on an enum) writes each `impl`, field by field in declaration
  order: `Ord` is lexicographic by field, an enum's by variant order and then
  payload; `Hash` joins each field's key with its length in front; `Show` and
  `Debug` are the text `exhale` gives; `Default` takes each field's default;
  `Clone` clones each field. A generic record's `impl` asks its type
  parameters for the interface. Every field must implement the interface, an
  optional field its inner type: `E1232` names the one that does not. An enum
  has no default variant, so `derive(Default)` on one is `E1232`.
  `derive(Copy)` makes a copy type ([below](#stick-copy-types-and-calls-from-medium-into-full)).
- **`derive(Json)`.** `x.to_json()` gives JSON text: a record is an object
  of its fields, an enum is tagged by its variant (`"dot"`,
  `{"circle": {"r": 1.5}}`), an empty optional is `null`.
  `Config.from_json(text)` gives a `Result<Config, Text>`: `Ok` of the value,
  or `Err` naming the path of the first mismatch from `value`, as a checked
  boundary does (`E1210 value.tags[0] should be Text and is Int 1`). A key
  the record does not have is refused (`E1206 value.extra: ...`) unless it
  says `derive(Json(lenient))`; a missing key takes the field's default, and
  without one is `E1205`; a variant the enum does not have is `E1207`; text
  that is not JSON gives cig's own message. Nested records and enums are read
  by their own `derive(Json)`. A field with no JSON form (a record or enum
  without `derive(Json)`, a `Set`, a map with keys that are not text, a
  function) is `E1232`.
- **Field defaults.** `retries: Int = 3`: a value written out (a number, a
  text, `true`, `false`, `null`, `[]` or `{}`). A record literal may leave the
  field out, and `Default` and `from_json` use it. A default that does not fit
  its field is `E1201`.
- **Maps with keys that are not text, and sets.** `Map<V>` and
  `Map<Text, V>` are cig's maps, with text keys, as always. `Map<K, V>` with
  any other `K`, and `Set<T>`, need their key or element type to implement
  `Hash` and `Eq` (`E1230` otherwise; `derive(Hash, Eq)` gives both). They
  are held in cig maps keyed by `hash()`, two keys with one hash told apart
  by `Eq`, and keys read back are the keys themselves, in the order they were
  first added.
  - A `Map<K, V>` starts as `{}` (one written out with entries is `E1201`):
    `m[k]` (a missing key coughs `E505`, as a cig map's does), `m[k] = v`,
    `get` (a `V?`), `has`, `set`, `remove`, `keys`, `values`, `len`, `copy`,
    `for k in m`, and `exhale m` shows `{Point { x: 1, y: 2 }: "a"}`.
    `m[k] += x` is not built yet (`E1102`): write `m[k] = m[k] + x`.
  - A `Set<T>` is `Set.new()` or `Set.of(list)`: `add`, `remove` (a `Bool`),
    `has`, `len`, `items` (a `List<T>`), `union`, `intersection`,
    `difference`, `copy`, `for x in s`, and `exhale s` shows `Set {1, 2}`.
  - A loop over either reads the keys as they are when it starts, as a loop
    over a cig map does: what the body adds is not visited, what it removes
    still is. Both are non-copy values, and a `stick` one cannot be changed
    (`E1215`).
- **Nothing generated is hidden.** `cigar explain --derive shapes.cigar:Point`
  prints the `impl`s `derive` wrote, as the CigScript they lower to.

```cigar
strength medium

record Vec2 derive(Eq, Show) { x: Int, y: Int = 0 }

impl Add for Vec2 {
  pull add(self, other: Vec2) -> Vec2 {
    snuff Vec2 { x: self.x + other.x, y: self.y + other.y }
  }
}

stick a = Vec2 { x: 1 }
exhale a + Vec2 { x: 2, y: 3 }, a == Vec2 { x: 1, y: 0 }
```

### Modules (medium; #10)

```ebnf
use-decl        = "use" , module-path , [ "." , "{" , name , { "," , name } , "}" ] ;
module-path     = name , { "." , name } ;
export          = "pub" , ( pull-decl | record-decl | enum-decl | interface-decl | stick-decl ) ;
```

`use tools.plan` reads `tools/plan.cigar` from the folder of the file being
checked or run and binds it as `plan` (its last name). `use tools.plan.{Move}`
binds the listed names. A module's body is wrapped in a function the first
time a file uses it, and a file that uses a module runs the body itself.

What a module declares, in the file that uses it:

- **Its `pub` functions and values**, as `plan.f` and, brought in with
  braces, as `f`. A function's signature holds either way: its parameters,
  its result, and for a function with type parameters the bounds it asks of
  what a call gives it (`E1230`). A `pub stick` is used by being `pub`: it is
  never "never used" (`W1232`).
- **Its `pub` records and enums are types** wherever the file writes one: a
  parameter, a result, a `stick`, a field of the file's own record, what a
  variant holds, an argument of another type (`List<Move>`), by the name
  alone and as `plan.Move`, with their arguments (`boxes.Box<Int>`). One
  that is not `pub` is `E1303`, one the module has not is `E1304`, and a
  name that is no type at all is `E1202`, whose hint names the module that
  has a `pub` type of that name when the folder holds one. The `use` may
  come after the declaration that names the type.
- **A record, enum or interface name is one thing in a program.** A value
  carries its type by the name, so a file may not declare a name that a
  module it uses declares (`pub` or not), and two modules of one file may
  not share one: `E1214`, naming the module or the two.
- **Its `pub` interfaces** are bounds and can be implemented here, for a
  type this file declares (the orphan rule, `E1231`). An interface of the
  prelude (`Eq`, `Hash`, ...) is the prelude's in every file: a module that
  names one gives it to the files that use it as they would have it anyway.
- **Its `impl`s are the whole program's** (#68), and so are this file's. A
  method is found where the type is known (`r.area()` on a module's record
  calls the module's `impl`), and a bounded function finds the `impl` of the
  value it is handed wherever that was written: a module's
  `pull total<T: Area>(xs: List<T>)` given a record of the file that uses
  it, a record of a third module, or a generic `impl<T: Area> Area for
  Box<T>` of either. A default method the `impl` left out is the
  interface's, and calls the methods the `impl` wrote. Two `impl`s that
  overlap are `E1231` whichever files they are in, said in the file that
  can see both. Where a call gives a bounded type parameter a type with no
  `impl` anywhere in the program, it is `E1230` at the call.

```cigar tools/named.cigar
strength medium

pub interface Named {
  pull id(self) -> Int
  pull label(self) -> Text {
    snuff "#" + str(self.id())
  }
}

pub record Box<T> { item: T }

pub pull id_twice<T: Named>(x: T) -> Int {
  snuff x.id() * 2
}
```

```cigar
strength medium

use tools.named
use tools.named.{Named, Box, id_twice}

record N { n: Int }

impl Named for N {
  pull id(self) -> Int {
    snuff self.n
  }
}

record Holder { b: Box<N>, spare: named.Box<Int>? }

stick h = Holder { b: Box { item: N { n: 21 } }, spare: null }
exhale id_twice(h.b.item)
exhale h.b.item.label()
```

```sh
$ cigar run main.cigar
42
#21
```

How it runs: the functions that pick an `impl` by the value
(`_cg_dispatch_Named_id`) are written once, with the program, over the
`impl`s of every file. A file that is the whole program picks beside the
statement, among its own, as it always did; a module does the same among the
`impl`s it knows and goes on to the program's for the rest. A module's own
`impl` functions are inside the module's function, so the module puts them
in a table (`_cg_impls`) where each `impl` stands, and another file's call
goes through the table: an `impl` a module writes is there once the `use` of
the module has run, as the module's functions are, and a call before that is
`E1305`.

### `into`, `measure` and layers (medium, full; #13)

```ebnf
measure-expr    = "measure" , expr ;
into-stmt       = expr , "into" , expr ;
layer-meaning   = ( "measure" | "into" | layer-name ) , "for" , type , "=" , expr ;
layer-decl      = "layer" , name ;            (* full *)
```

`measure x` and `a into b` (and `name x` for a declared layer) are resolved
**by type at check time**, never at run time, and lowered to the function
chosen. A meaning for `measure` and a layer is called `f(value)`; for
`into` it is called `f(target, value)`. Built in: `measure` for `List`,
`Map` (length), `Text` (characters) and `Path` (`fs.size`); `into` for `List`
(append), `Channel` (`send`) and `Path` (`fs.write_text` of the value: text
as is, anything else as JSON). Two meanings is `E1401`, none is `E1402`, and an effectful one
(`into` a path) needs a burn.

**`cigar explain --layers file:line:col`** peels the `into`, `measure` or
`within` at a place (a place as an error shows it: line and column from 1,
columns in characters) back to the core, one level per line: `full` as
written, `medium` the chosen meaning as a call, `mild` the CigScript it
becomes, `core` the operation the burn rule watches. It reads what the
checker chose when it checked the file, so it never disagrees with a run. It
names the layer, the type it was chosen by and where the meaning came from
(built in, declared, or chosen at run time), and for a place inside `within`
blocks it lists them, outermost first. `--json` prints one object. A file
that does not check gets its errors instead; a `.cig` file or a mild file has
no layers, and a place with none is a usage error (`E800`) that lists where
the file's layers are.

### Ownership, concurrency and `within` (full; #12, #13)

```ebnf
move-expr       = "move" , name
                | "move" , lambda ;
parallel-for    = "parallel" , "(" , "threads" , ":" , expr , ")" , "for" , name , "in" , expr , block ;
parallel-value  = ( "stick" | "roll" ) , name , [ ":" , type ] , "=" ,
                  "parallel" , "(" , "threads" , ":" , expr , ")" , "for" , name , "in" , expr ,
                  ( "collect" | "reduce" , "(" , ( "+" | "*" | "min" | "max" ) , ")" ) , block ;
channel-expr    = "channel" , "<" , type , ">" , "(" , ")" ;
within-stmt     = "within" , context , block ;
context         = "retry" , "(" , expr , [ "," , "backoff" , ":" , expr ] , ")"
                | "parallel" , "(" , "threads" , ":" , expr , ")"
                | "timeout" , "(" , ( duration | expr ) , ")" ;
```

**`within timeout(d)`** (#13; the design document names it and does not say
what it means, so this is the rule). `d` is a duration literal (`500ms`, `2s`,
`1m`) or an `Int` expression of milliseconds. The deadline is `d` after the
block starts. It is checked at the top of every `for` and `while` pass
written in the block (at any depth, not inside a function the block calls),
and once more when the block ends. Past it the block coughs `E1404`
(`within timeout(2s) ran out of time`): the burns in the block roll back with
the run, or a `within retry` around it tries again. The check is cooperative: one
call that never returns (a `net` call, a long `fs` walk) is not interrupted,
and the cough comes when control gets back to the block. It reads the clock
(`time.now_ms`) and writes nothing, so it has no effect on the world.
Nesting order is significant: `retry` around `timeout` gives every try its own
deadline, `timeout` around `retry` gives all the tries one. A context with no
limit, `within timeout() { ... }`, is `E1405`.

**Moves** (#22 S5 to S7; the same rules as Rust's, in a smaller model). A
*non-copy* value is a list, a map, a record or a channel; ints, floats, bools,
text and `null` are copies (the list, and what a medium file's call into a
full function does, are under
[calls from medium into full](#stick-copy-types-and-calls-from-medium-into-full)). The check knows a name holds one from a literal,
a call whose result is declared as one, an annotation, an `owned` parameter,
`.copy()` of one, or another such name; a name it cannot tell is treated as a
copy, so it never reports a use that is fine.

- **A binding moves (S5).** `stick alias = data` (or `alias = data`, or
  putting `data` in a list or map literal, in a field or element assignment,
  or giving it to `push`, `insert`, `set` or `send`) gives `data` away, so
  using `data` afterwards is `E1501`. `data.copy()` copies it instead.
- **A function value borrows or moves (S6).** A `pack` that only reads a
  non-copy name borrows it. Giving the name away while the function is used
  later is `E1503` (`` `data` is borrowed by the function on line 4, which is
  still used on line 6 ``); giving it away after the function's last use is
  fine. `move pack(...) => ...` owns what it reads, as does a `pack` that is
  stored (`push`, `insert`, `set`, a field or element) or sent, or whose body
  gives a name away: using that name afterwards is `E1501`.
- **Possibly moved is moved (S7).** A name given away on some path is gone
  where the paths join: after an `if` without an `else`, after one arm of an
  `if` or a `match`, and after a loop that gives it away before a `break`.
  Using it is `E1503`, and the message names the branch (`` `data` may have
  been given away on line 4 (inside this `if`) ``). A path that ends in
  `snuff` or `cough` does not join. A name given away on every path is `E1501`.
  This is `full` only: medium's hints still never report a use that might be
  fine.

`borrow` as an expression (`stick alias = borrow data`) is not built; copy
with `.copy()`.

A channel has the methods `send(x)`, `receive()` (a `T?`: `null` when empty)
and `close()`.

### What the checker finds first

CigScript's parser does not know the words of medium and full, so the checker
scans the tokens of a `.cigar` file for them before anything else, and reports
each use at its place:

```ebnf
word-use        = reserved-word ;      (* the word, anywhere in the file *)
annotation      = ( "stick" | "roll" ) , identifier , ":" , type
                | "pull" , identifier , "(" , { param } , ")"
                  [ "->" , type ] ;
```

An annotation is found where it is written: the `:` after the name of a
`stick` or a `roll`, a `:` after a parameter name at the top level of a
`pull`'s parameter list, and the `->` that follows the closing `)`
directly. A `:` inside a map or list a default value writes is not an
annotation.

For each use the checker looks the feature up in the
[feature table](#the-feature-table): above the file's strength it is
`E1101`; at or below it, and not built, it is `E1102`; at or below it and
built, nothing. If any use is found, the checker reports those and stops
there: it does not lower or type-check a file that failed this one.

### Strictness: what is said before a program runs

The standard is Rust's: a mistake that can be found before the program runs
is found before it runs. Four of the findings are warnings, because the
program is not wrong, and they are on at medium and full only. A `.cig` file
never gets one (the superset rule), and a mild file is not read for them.

- **`W1230`, an `Any` nobody wrote.** A `roll` with no written type that
  starts as one type and is later given an unrelated one is `Any` (or a
  `List<Any>`) from its declaration; the checker says so where it is
  declared, with both types to write. At full it is an error. The same for
  a parameter with no type: at medium, a parameter of a
  top-level `pull` is typed by what the body does with it when that says one
  type: it is handed to a parameter that has a type, given back where the
  function's result type is written, or added to text. Otherwise it is `Any`
  and the checker says so. At full it is an error. A lambda inside a function
  keeps its inference. `x: Any` says it is meant, and so does a name that
  starts `_`.
- **`W1231`, code that cannot run.** The first statement written after one
  that always ends the path: `snuff`, `cough`, `break`, `continue`, an `if`
  with every branch ending, a `match` with every arm ending, a loop that never
  ends.
- **`W1232`, a name nothing reads.** A `stick` or `roll`, a parameter of a
  `pull` and a `use`. Setting a `roll` is not reading it. A name that starts
  `_` is silent. Loop variables, lambda parameters, names a `match` arm binds
  and the parameters of an `impl` method are not judged.
- **`W1233`, a result dropped.** A statement that is only a call of a method
  that changes nothing (`len`, `copy`, `keys`, `map`, `filter`, `trim` and the
  like) or of a `pull` declared `-> T`. `_ = f()` drops it on purpose: the
  value goes to a name nothing can read.

`cigar check --deny any` makes `W1230` an error at medium, and `--deny
warnings` makes every warning an error, at any strength; the finding keeps its
code, and its hint says it is an error because of the flag.

Two findings are errors, because the program would stop at that line when it
ran. The checker folds whole numbers through `stick`, `+`, `-`, `*`, a `/`
whose quotient is whole and `%`, and what it can see is refused before the
run: a sized number out of its range is `E1510`, and a divisor that is `0`
(or `0.0`, or a `stick` of `0`) is `E502`. What it cannot see, a `roll`, a
parameter, a value read at run time, is checked when the program runs, as
before.

### The declaration

- **Where a declaration may appear.** Only as the first statement of the
  file. Comments and blank lines may come before it (a comment is not a
  statement, and a leading `;` opens none). `strength` and its word must be
  on the same line.
- **A declaration anywhere else** (after any statement) is `E1103`:
  "`strength` declarations must be the first statement of the file".
- **A word that is not one of the three** after `strength`, or none on the
  same line, is `E1103`.
- **`strength` as a name** anywhere in a `.cigar` file is `E1103`: it is
  reserved.
- **No declaration** means mild.
- **A `.cig` file takes no declaration.** Its text is CigScript's, so
  `strength medium` there is `cig check`'s own `E203`, as it always was.
- **The declaration is read, then set aside.** The checker replaces it with
  spaces before CigScript sees the file, so every line and column in an
  error is where you wrote it.

## Types, values and checks

This section is final (#2). It is the one place the rules of the medium
type system are written; each rule has programs in `tests/corpus` and
`tests/strict`, listed in `tests/corpus/README.md`.

- **Assignability.** `Any` fits and is fitted by every type. `Null` fits `T?`,
  and `T` fits `T?`. `Int` fits `Float`. `Path` and `Text` fit each other.
  Records and enums fit by name and type arguments. A type parameter fits
  only itself and `Any`.
- **Mutable containers are invariant.** A `List<A>` fits only a `List<B>` of
  the same element type, and a `Map<A>` only a `Map<B>` (so does a
  `Channel<A>`): `List<Int>` is not a `List<Any>`, because a write through the
  `List<Any>` could put a text in the `List<Int>`. That is `E1201`, with a
  note that says so. The way through is `a.copy()` (a new list may be any
  wider type), a list written out where it is wanted, or a **`ListView<T>`**:
  a list that can be read and never written, covariant, so a `List<Int>` fits
  a `ListView<Any>`. `push`, `pop`, `insert`, `remove` and `v[i] = x` on a
  `ListView` are `E1215`, and a `ListView` does not fit a `List`. A value of
  type `List<Any>` still fits a `List<Int>` place; it is checked there when
  the program runs.
  - **What goes in is what it holds.** `xs.push(v)`, `xs.insert(i, v)`,
    `m.set(k, v)`, `xs[i] = v`, `m[k] = v` and `m.k = v` take a value of the
    container's own element type: a text into a `List<Int>` is `E1201`, and
    so is a `List<Int>` into a `List<List<Any>>`. The type the receiver fixed
    is not widened by an argument.
  - **A new value is wider one layer at a time.** A list written out is new,
    and each list written out inside it is new, so `[[1], [2]]` is a
    `List<List<Any>>`. A name inside it is not: `[a]` holds the old `a`, and is
    a `List<List<Any>>` only when `a` is a `List<Any>`. `copy` makes the outer
    list new and shares what it holds, so it widens one layer.
  - **A `roll` with no written type** that is first a `[1]` and is then given
    a text is a `List<Any>` from its declaration (as an `Int` later set to a
    text is `Any`), at every strength: write `roll xs: List<Int> = [1]` to
    have it held.
- **`stick` is deeply immutable (#22, D2).** A `stick` binding does not
  change, and neither does anything reached through its name: no field write
  (`p.x = 2`), no element write (`xs[0] = 1`), and no mutating method
  (`.push`, `.pop`, `.insert`, `.remove`, `.set`, `.delete`, `.clear`) on a
  list or map reached from a `stick` root. All of those are `E1215`, with a
  hint to declare it `roll`, or to `.copy()` it into a fresh `roll`. The rule
  applies at medium and full; a mild `.cigar` file keeps CigScript's own
  acceptance, where a `stick` is a non-reassigning binding only. A `.cig`
  file is never held to this rule: reading it as medium turns the find
  into a hint, as the superset rule requires.
  - **Through another name.** A `roll` bound to a part of a `stick`
    (`roll row = g[0]`), and the name of a `for` over one, may read it; a
    write through it is `E1215`, naming both. Giving the `roll` a value of
    its own (`row = []`, `g[0].copy()`) ends that.
  - **Through a call.** A function that writes through a parameter
    (`xs.push(1)`, `p.x = 2`, or handing it on to one that does)
    writes through the argument, so `add(a)` with a `stick` `a` is `E1215`;
    so is a method of an `impl` that writes through `self`, and a write to a
    part a function gives back (`first(g).push(2)`). `1 into xs` on a `stick`
    list is `E1215` too.
  - **Not followed:** a function value handed in as an argument
    (`apply(f, a)`), a function of another module, and `x into y` inside a
    function that is called (by `y`'s type it adds to a list, sends on a
    channel or writes a file). What they write is not known at the call.
- **Functions are contravariant in their parameters.** `(A) -> R` fits
  `(B) -> S` when `B` fits `A` and `R` fits `S`. `(Int) -> Int` is not a
  `(Any) -> Int` (it would be handed a text), and `Any` is not a stand-in
  for a type in a parameter; `(Any) -> Int` fits `(Int) -> Int`.
  A `pack` written where a function type is wanted takes the types of the
  parameters it leaves untyped from there (`apply(pack(n) => n - 1)` reads
  `n` as the `Text` that `apply` will hand it), and a generic function named
  as a value is the function for the types wanted (`id` as an
  `(Int) -> Int`).
- **An operator takes what cig's takes.** `+` adds two numbers or joins two
  texts or two lists; `-`, `/` and `%` take two numbers; `*` multiplies two
  numbers or repeats a text an `Int` of times; `<`, `<=`, `>` and `>=` order
  two numbers or two texts; `-x` negates a number. Any other pair of built-in
  types is `E1201` (it would stop the program with cig's `E403`): a text and
  a number go together as `"total: ${n}"`. A record's operator is its `impl`.
- **A `T?` is not a `T`.** A method call, field, index or arithmetic on a
  `T?` is `E1209` unless the checker has narrowed it on that path:
  `if x != null { ... }`, `if x == null { snuff ... }` and the rest of the
  block, `x != null and ...`, `while x != null`, the code after a
  `while x == null` with no `break`, a `match` arm after `null =>`, `x ?? d`,
  `x?.f`, or an assignment of a value that is not null. The same goes for
  `<`, `<=`, `>` and `>=`, for `x += 1`, for a `for` over it, and for an index
  or an end of a range. `x?.f` is itself a `T?`: cig's `?.` gives `null` and
  goes on, so each step after it needs its own (`r?.name?.len()`).
  - **Narrowing follows the paths.** Where paths meet (after an `if`, a
    `match`, a loop, a `try`) a name keeps what was found only when every
    path that gets there found the same: `if c { x = "a" }` leaves `x` a
    `Text?`, and `if x == null { x = "d" }` leaves it a `Text`. A loop's turn
    starts after any earlier turn, and an `ashtray` wherever its `try`
    stopped, so what the loop or the `try` may assign is not known there.
  - **Narrowing ends** at an assignment that may be null and at any call that
    could run a function assigning the name, in a function or function value
    written at any depth.
  - **A function runs later.** The body of a `pull` or a `pack` does not take
    a check from where it is written on a name that is assigned anywhere it
    could be by then: bind the checked value to a `stick` and read that. A
    `stick` and a parameter nothing assigns keep theirs.
  - **A name a `match` arm binds** (`v => ...`) has the type of the value
    matched, without the `null` when an arm `null =>` with no guard is above.
- **A built-in type has the methods cig gives it.** A method an `Int`, a
  `Float`, a `Bool`, a `Text`, a `List` or a `Map` does not have, and no
  `impl` gives it, is `E1313`: it would stop the program at that call. A list
  is indexed by an `Int`, and a range runs between two (`E1201` otherwise).
- **A declared type is checked, when the program runs, where a value the
  checker cannot prove meets it, and nowhere else** (otmof-ops/cig-compile#34).
  Inside checked code nothing is checked: the type of a value is known by the
  checker, or it was checked on its way in.
  - **A check stands** where an `Any` is bound to a typed name
    (`stick n: Int = parsed.count`), handed to a typed parameter (at the
    call, on the caller's line), given back by a function with a declared
    result, or assigned to a typed `roll`; and where a value is only a type
    on a built-in's word (`s.to_int()`), or a `List<Any>` where a
    `List<Int>` is wanted. A number, a text, a truth value, `null` and their
    optionals are tested in place (`type_of(n) == "int"`); a list or a map
    that comes from an `Any` is walked, and that is what the boundary costs.
  - **No check stands** on a parameter of a function called by its name from
    checked code, on a result or a binding whose value the checker proved,
    or on an empty list or map written out.
  - **What arithmetic gives** is proven as cig gives it: two `Int`s make an
    `Int` under `+`, `-`, `*` and `%`; under `/` they make a number, an
    `Int` where it divides exactly and a float where it does not, which no
    type says and which is all a `Float` asks; a `Float` with any number is
    a `Float`. So `snuff (x + y) / 2` in a function declared `-> Float` has
    no check, and in one declared `-> Int` it keeps its check.
  - **What a built-in gives** is proven where cig fixes it. Some give one
    type whatever they are handed, or raise: `math.sqrt` a number,
    `math.floor` an `Int`, `math.round(x)` an `Int` and `math.round(x, 2)` a
    number, `s.len()` an `Int`, `s.split(",")` a list of texts. Some hand on
    what they were given: `slice`, `reverse`, `sort`, `unique`, `copy` and
    `filter` give a list of the list's own items, `pop`, `first`, `last`,
    `min` and `max` one of them or `null`, a map's `values` its values, and
    `math.abs`, `math.min` and `math.max` of numbers one of the numbers;
    `map` gives a list of what its function is proven to give. The
    table is `src/typeck/fixed.rs`, and a test asks cig about every row. Any
    other built-in's result (`json.parse`, `fs.read_text`) is checked where
    it meets a declared type. `m.get(k, d)` gives a value of the map or `d`.
  - **A division that is exact** gives an `Int`: `(v - v % base) / base`,
    with the remainder written there or taken into a `stick` while `v` and
    `base` held what they hold at the division.
  - **A record written out is a map written out.** `P { x: a, y: b }` with
    every field, in the record's order, is the map the constructor would
    make (`{__record: "P", x: a, y: b}`), so a record has one shape wherever
    it is made, with type parameters or without. A field that is not proven
    is checked where it is given, by the constructor's own words (`P.x should
    be Float`). With a field left to its default, or in another order, the
    record is put in order and no field is checked again. A record made from
    data nobody checked goes through the constructor. What prints, compares,
    derives and errors is the same.
  - **What generic code does with proven values is proven** (otmof-ops/cig-script#388).
    A value typed `T` is a `T` inside the function, and each call says what
    the `T` is, by the arguments it can prove. So `put(b, 1)` into a
    `Bag<Int>` checks nothing, and neither does what comes out of it. A
    function that is handed over is held to its signature from both sides:
    what it is called with is proven if all that is done with it is to call
    it with proven values, and what it gives is proven if every function
    handed over is proven to give that. Then a `pack` has no check on its
    parameters, and a named function goes without its door. `xs.map(f)`,
    `filter`, `each`, `any`, `all`, `find`, `sort_by` and `reduce` call `f`
    with the items of `xs`, which are proven if `xs` is.
  - **A function that writes no result** is not checked where what it gives
    meets a type, when every way out of it gives the same thing:
    `pull build(depth) { ... snuff Node { ... } }` with a `Node` at each
    `snuff` (or a call of itself, or of another such function) gives a
    `Node`, and `Node { left: build(d), right: build(d) }` checks neither
    field. A body that can fall off its end gives that or `null`. The call's
    type is still `Any`: the checker refuses nothing more for it, and writing
    the result (`-> Node`) is what makes a wrong use an error before the
    program runs.
  - **A check that stays looks at the whole value.** What passes a check
    is believed from there on, so the check of a record tests more than its
    name: every field the record declares is there, each of its type, and
    nothing else is. An enum's value names a variant the enum has and
    carries what that variant carries, and a `Box<Int>` holds an `Int`.
    Lists, maps and records inside are looked into the same way, and the
    error names the path to the part that does not fit: `E1210 p should be
    P and is P: p.xs[2].a is Text "t", not Int`. What a `match` takes out of
    a value nobody typed is believed only once it meets a type. A type that
    can hold another of its own kind may have values with no end (a tree
    whose nodes name their parent) and is never walked: a program that would
    have to check one keeps every check, and tests it by its name. The
    walk is paid where a value comes out of an `Any` into a type, once, and
    grows with the value. A variant made of proven parts is the map its
    constructor makes, written out, as a record is. A program that keeps
    every check tests a record by its name, as before: there each use is
    checked again.
  - **The door.** A function is also reached by code that is not checked
    against its signature: as a value (`stick f: Any = inc`, `[inc]`), or by
    a call with something in it that is not proven where a type parameter
    or another file is between. Such a use names the function's door,
    `__cg_door_inc`, written on the function's own line, which checks each
    parameter and calls it. A function nothing reaches that way has none.
  - **A method of an `impl`** written for one type is a function like any
    other. `p.scaled(2.0)` with `p` a `Pt` calls the `impl`'s function by its
    name, the function has no guards, and what it gives back is proven for
    whatever takes it next (`p.scaled(2.0).dot(p)`). An argument that is not
    proven is checked where the call is written, in the method's own words
    (`scaled: k should be Float`), and so is a receiver the checker has only
    on a built-in's word. The same holds for an operator a record gives
    (`a + b` through `impl Add`). A method picked by the value when the
    program runs (`s.scaled(k)` with `s` an `Any`, a bounded `T`) goes
    through the function's door. An `impl` with type parameters keeps its
    guards.
  - **What goes in is tested before it is there.** A value that is not
    proven and goes into something with a written type is tested in front of
    the write: into a name (`n = v`), an item, a key, a field, or by `push`,
    `insert`, `set`, `extend` and `inc`. By `op=` it is the result that counts:
    `n /= 2` leaves an `Int` in an `Int` only where it divides exactly (of
    `xs += ys` with two lists, `ys` is what goes in). The
    error is on the line of the write and names the place (`E1210 what goes
    into `xs` should be Int and is Text "a"`), and one that is caught leaves
    what was there. What goes into a list whose type nobody wrote
    (`roll xs = [1]`) is not tested.
  - **When every check stays.** A typed list can come to hold what its type
    does not say in a way the checker cannot follow: by a write through an
    `Any` or into a list or map of `Any` (`a.push("x")` where `a` is the
    typed list seen as an `Any`). The same goes for what no test can tell (a
    function, a set), for `x into xs`, and for a value that is not proven and
    goes into a list whose type nobody wrote. A list or a
    map that the code has just made and given to nobody yet is written into
    freely (`roll out = []`, then `out.push(x)` in a loop, then `snuff out`):
    no other name says what it holds. A write
    the lowering makes itself (in a derived `impl`, in what holds a
    `Map<K, V>`) is into what its helper keeps, and does not count. A program
    that does either anywhere, in the file or in a module it uses, or that
    is mild or uses a mild module, keeps every check where it was before,
    each a little cheaper.
  - **A module** is lowered as a file is. Its functions call one another
    with no guards, and what it hands to the file that uses it
    (`plan.double`) is each function's door. A call whose arguments are all
    proven goes past the door to the function itself.
  - **What does not change:** what a program prints, its errors and their
    codes. An `E1210` for a parameter names it as before (`inc: n should be
    Int`), at the call that handed the value over.
  - **Steps.** A guard was a statement, and a result was a binding, a guard
    and a `snuff`: a typed program now takes fewer steps, which shows in a
    step budget (`cigar run --max-steps`) and in nothing else.
  The reasons, what was weighed and the measurements are in
  [ADR 0003](decisions/0003-checks-at-boundaries.md) and, for generic code,
  other files and lists nobody typed, in
  [ADR 0004](decisions/0004-generic-code-is-proven-too.md), for what is
  written into something typed in [ADR 0005](decisions/0005-what-goes-in-is-tested-in-front.md).
- **Every path returns.** A function whose result is not `T?`, `Null` or `Any`
  must `snuff` (or `cough`, or end in a loop that never ends) on every path.
  A path that falls off the end is `E1217` at the closing `}`, with a note on
  the branch that lacks one, and so is a `snuff` with nothing after it.
  An arm of a `match` gives a result when its body does on every path: an
  arm whose body ends in an `if` with no `else` does not, and an arm with a
  guard counts only together with the arm after it that takes the value
  where the guard does not hold. A call of `exit` ends a path where `exit`
  is cig's; a function the file itself calls `exit` comes back.
- **Errors are `cough`, or values.** A function says what it may cough in
  its signature (`coughs ParseError`, E1218), and a function can instead
  return a **`Result<T, E>`**, which holds either `Ok(value)` or
  `Err(error)`. The two are one failure seen two ways, and CigarScript
  moves between them at fixed places, written under *`Result` and `?`*
  below. `cough` stays the everyday form; the `Result` is what code at full
  strength handles as a value.
- **Inference.** `stick x = e` takes `e`'s type, and so does `roll x = e` (a
  `roll` first set to `null` is `Any`). A `roll` with no written type that is
  later assigned another type is the wider type from the line that declares
  it, since a function or a loop's next turn may read it after the
  assignment: an `Int` later set to `null` is an `Int?`, checked as one, and
  an `Int` later set to a text is `Any`, checked when the program runs
  (turning the strength up never makes it an error: a written type is what
  is held to). An unannotated parameter is `Any`,
  and an unannotated result is `Any` to callers: **signatures are the
  boundary.**
- **`Result` and `?`.** `Result<T, E>` is built in: an enum with the
  variants `Ok(value: T)` and `Err(error: E)`, written bare (`Ok(7)`,
  `Err("no")`) or as `Result.Ok(7)`, and taken apart with `match`, which
  must cover both (`E1211`). It is invariant like any generic type, and an
  `Ok(7)` whose `E` is not yet known is a `Result<Int, Any>`, which fits
  any `Result<Int, E>`. A file that declares an enum of its own named
  `Result` keeps it, and the built-in is not there for that file; when
  another enum of the file has a variant named `Ok` or `Err`, a bare
  pattern means that enum's, and `Result.Ok(x)` the built-in's.

  - **`e?`** is for an `e` that is a `Result<T, E>`, written in a `pull`
    declared `-> Result<U, F>` where `E` fits `F`. If `e` is `Ok(v)` the
    value of `e?` is `v`. If it is `Err(x)` the function stops there and
    its result is that `Err(x)`: `?` is a return, not a cough, so a `try`
    in the same function never sees it, and a `finally` still runs. `?`
    goes after any operand and binds tighter than an operator
    (`a()? + b()?`); `f()?.x` is `f()` with `?.`, so write `(f()?).x`.
  - **`E1219`** is every other `?`: at the top of a file, inside a `pack`,
    in a `pull` whose result is not a `Result`, on a value that is not a
    `Result` (`Int`, `T?`), or on a `Result` whose error does not fit the
    function's. An `Any` value is checked when the program runs, and
    coughs `E1219` there if it is not a `Result`.
  - **`cough` in a function that returns a `Result`** is its `Err`: `cough
    e` there means `snuff Err(e)`, and `e` must fit `E` (`E1201`, saying
    so). A `cough` inside a `try` of the same function stays a cough for
    that `try` to catch. Coughs from other functions pass through as
    coughs, as ever; `?` is how an `Err` goes up, `cough` is how a failure
    starts.
  - **`attempt(call)`** is the other way: it runs `call` and gives
    `Ok(what it returned)`, or `Err(what it coughed)`. Its type is
    `Result<T, E>` with `T` the call's, and `E` the one type in the callee's
    `coughs` list, or `Any` when it lists none or several (a cough of plain
    text arrives as cig's cough, with `message` and `value`). `attempt` is
    how a typed `coughs` signature becomes a value: `stick r: Result<Int,
    ParseError> = attempt(parse(t))`. A function of your own named
    `attempt` is yours.

  ```cigar
  strength medium

  record ParseError { message: Text }

  pull parse(t: Text) -> Int coughs ParseError {
    if t == "" {
      cough ParseError { message: "empty" }
    }
    snuff t.to_int()
  }

  pull checked(t: Text) -> Result<Int, ParseError> {
    snuff attempt(parse(t))
  }

  pull doubled(t: Text) -> Result<Int, ParseError> {
    stick n = checked(t)?
    snuff Ok(n * 2)
  }

  match doubled("21") {
    Ok(v) => exhale "ok", v
    Err(e) => exhale "error", e.message
  }
  ```

  At run time a `Result` is an enum value (`Result.Ok(value: 42)`), and
  `?` is lowered to a call that throws the `Err` in a marker that the
  function around it catches and returns, written into the function where
  it stands, so no line moves. A cough that passes through such a function
  is reported at its closing `}`.
- **Checked boundaries.** A value entering a typed place (an annotated
  `stick`, a typed parameter, a typed result at each `snuff`) is checked when
  the program runs, and a value that does not fit coughs `E1210`. The
  checker elides none of them yet; what it can prove wrong it reports first.
- **Generics** are checked, then erased: at run time a type parameter is
  `Any`.
- **Bounds** (#38). A function's type parameter may name the interfaces it
  needs: `pull max<T: Ord>(xs: List<T>) -> T?`, or the same after the result,
  `pull top<T>(xs: List<T>) -> Text where T: Ord + Show`. Each bound names an
  interface (`E1202` otherwise). Inside the function a `T` has the methods
  of its bounds, checked with their signatures, and a method none of them
  declares is `E1313`; a `T` with no bound is as before, any interface's
  method picked by the value when it runs. At each call, the type the call
  gives `T` must have an `impl` of every bound: `E1230` ("`Point` doesn't
  implement `Ord`, which `max` needs for `T`"), with a hint naming the bound
  and the `impl` to write. A type parameter of the calling function has the
  bounds it declares, and a value the checker cannot see (`Any`) is not
  judged. Bounds are erased, like every type: a method on a `T` dispatches
  by the value. A bound on a record's or enum's type parameter is `E1202`
  (bounds go on functions), and operators on a bounded `T` wait on the
  standard interfaces.
- **Standard library.** Every function and method of CigScript's standard
  library has a signature the checker knows, including whether it is an
  effect. Anything it does not know is `Any`, never a guess that rejects a
  valid program.
- **Records and enums are cig maps.** A record is a map tagged with its
  name and its fields in declaration order; an enum value is a map with its
  enum, its variant and its fields. Equality and hashing are a map's, and
  they go into the journal as such.
- **Display.** `exhale`, `str` and `${...}` show a record as
  `Move { from: "a", to: "b" }` and an enum as `Status.ok` or
  `Status.failed(reason: "x")`, at any depth. Positional fields show as
  values: `Shape.circle(2.0)`.
- **JSON.** `json.stringify` writes a record as a plain object, with no tag,
  and an enum as `"ok"` or `{"failed": {"reason": "x"}}`.
- **Sized numbers** are range-checked where a value enters a sized place and
  in the result of arithmetic between sized values: outside the range is
  `E1510`. A number written out that a sized type cannot hold is `E1510` at
  check time wherever it sits: a `stick`, an argument, a `snuff`, a record
  field, or an element of a list or map written out (`[1, 2, 300]` into
  `List<u8>`), pointing at the number. A list or map that only gets its
  numbers at run time fails as `E1210` naming the path to the first one out of
  range (`xs[2] is 300, outside u8 (0 to 255)`); the path is only worked out
  once the value is known not to fit, so a value that fits costs nothing more.
  `Bytes` is checked as `Any` until cig has a bytes value.
- **Ownership** is static and erased at run time (`move x` is `x`). A name
  given away on any path is moved after the paths join (`E1503`); a name whose
  type the check cannot tell is treated as a copy.
  - **A part is not a second owner.** A name bound to a part of a value
    (`roll row = grid[0]`, `stick items = r.items`, the name of a `for` over
    it, what a function gives back of its argument) reads and writes the
    part. It cannot be stored or given away (`E1502`: store `row.copy()`),
    and the value it is a part of cannot be given away while the part is used
    later (`E1503`, naming both). A part of a copy type is a copy.
  - **A function borrows what it reads from outside.** It cannot give such a
    name away (`E1502`: take it as an `owned` parameter), and giving the name
    away while the function is called later is `E1503`, as for a function
    value. A parameter with no mode is lent: the function may read it, write
    it and hand it on, and cannot give it away (`E1502`: write `owned`).
  - **A function value that gives away what it captured runs once.** Calling
    it again is `E1501`, and so is handing it to a method that runs it for
    every item (`map`, `each`, `filter`, ...).
  - **`try`.** What the body gives away may be gone in its `ashtray` and
    after the two (`E1503`), and is gone in `finally` when the body gave it
    away. A loop's condition runs every turn, so giving away in it is `E1501`.
  - **Not followed:** a function value handed to a function that calls it
    more than once, a `move pack` called twice, and `x into xs`: one value
    goes into several sinks (a list, a channel, a path), so `into` does not
    give `x` away, and a list it went into holds the same value.
- **Concurrency.** A `parallel` loop and `within parallel` run **in loop
  order, on one thread, today**, so the journal is the sequential run's by
  construction, which the design requires of the parallel version too.
  Because the turns will run side by side, a turn writes only what it
  declares itself (#22 S8): writing a name, list, map or record from outside
  the loop is `E1521`, through the name or through one the turn made for it
  (a `for` over it included), with `x into shared` for a list, or in a function, a
  method or a function value the turn calls: what a function writes that is
  not its own, and what it writes through a parameter, the turn writes.
  Reading is fine. A turn's value comes back with `parallel … collect`
  (in loop order) or `parallel … reduce(+)` (`+`, `*`, `min` or `max`, whose
  order does not change the result: an empty loop reduces to `null`), or
  goes through a channel.
  `within retry(n)` runs its block up to `n` tries in all.

## `stick`, copy types and calls from medium into full

*(Decided: #22, D2 and D3. This is the rule the checker holds, written down
before more code depends on it.)*

**What `stick` means at each strength.**

| strength | `stick x = e` |
|---|---|
| mild | CigScript's rule: `x` is never assigned again (`x = 2` is cig's own error). What `x` holds may still be changed through it (`x.push(3)`, `x.k = 2`) |
| medium | deeply immutable through the name: no assignment, no field or element write, no mutating method (`.push`, `.set`, ...) on anything reached from `x`. Each is `E1215`. `roll` is the name that changes; `x.copy()` into a `roll` is the way to a changed copy |
| full | as medium, and binding is a move: `stick y = x` gives a non-copy `x` away (`E1501` on a later use) |

A `.cig` file is never held to the medium rule: read as medium, the find is a
hint.

**Copy types.** A copy type is copied where a non-copy value would move:
binding it, storing it, or giving it to an `owned` parameter leaves the
original usable.

- Copy types: every scalar (`Bool`, `Int`, `Float`, the sized integers), `Text`,
  `Path` and `null`. Text is immutable, so a copy is never seen to differ.
- A record or an enum that carries `derive(Copy)` is a copy type. It may only
  when every field is a copy type; a field that is not is `E1232`, named. Its
  value is copied for real wherever a name, a field or an element holding it
  is bound, assigned, passed, put in a list, map or record, or returned, so a
  write through one copy is never seen through another, at medium and at full.
  At full it never moves; an `owned` parameter of a copy type takes a copy,
  with no `move` at medium.
- Not copy types: `List<T>`, `ListView<T>`, `Map<V>`, `Map<K, V>`, `Set<T>`, `Channel<T>`, and every
  record and enum without `derive(Copy)`.

**A medium file calling a full function.** Strength belongs to a file, so a
call crosses strengths where a medium file calls a function of a full module
it `use`s (`plan.take(xs)`, or `take(xs)` after `use tools.plan.{take}`).

- The value is **lent**, as `borrow`: the medium caller keeps it after the
  call. This is so for a full parameter written `borrow` and for one written
  with no mode.
- A parameter the full function takes **`owned`** takes the value only when
  the call says so: `move xs` gives it away, and `xs` is gone after the call
  (a later use is `E1501`, a use after a branch that moved it `E1503`, as at
  full); `xs.copy()` gives a copy and keeps `xs`. A bare name of a non-copy
  value there is `E1502`, with a hint naming both. A value made at the call
  (a literal, another call's result) and a copy type need neither.
- **Only what the caller can give.** A part of a value the caller holds, a
  field or an element at any depth (`plan.take(r.items)`, `plan.take(xs[0])`),
  given to an `owned` parameter is `E1502` at medium and at full: the caller
  still reaches it through `r` or `xs`, and a part cannot be moved out of what
  holds it, so the way is `.copy()`. A non-copy name put inside a list, map
  or record written at the call (`plan.nest([xs])`) is `E1502` at medium (put
  a copy in it); at full, putting a name in a literal is already a move.
- **Called by name only.** A function type carries no parameter modes, so a
  function with an `owned` parameter cannot be a function value: binding it
  (`stick f = plan.take`), passing it (`apply(plan.take, xs)`) or writing it
  anywhere but as the callee of a call is `E1502`, at medium and at full. A
  function value that calls it by name says what it gives:
  `pack(v) => plan.take(v.copy())`. A function whose parameters are `borrow`
  or plain is a value like any other.
- `move` is a full word: in a medium file it is written only as the argument
  of an `owned` parameter. Anywhere else it is `E1101`.
- **Not covered, and why.** A mild file that `use`s a full module is not
  checked at the call: mild is CigScript, and the value is shared. A field or
  element written *inside* a literal given to `owned` (`plan.nest([r.items])`)
  is not judged at medium, because the ownership check does not see element
  types and would otherwise refuse copy-type fields too. Going the other way,
  a value crossing from full into medium is copied or wrapped by the run time
  ([Memory](#memory)).

```cigar tools/plan.cigar
strength full
pub pull take(owned xs: List<Int>) -> Int {
  snuff xs.len()
}
pub pull look(borrow xs: List<Int>) -> Int {
  snuff xs.len()
}
```

```cigar
strength medium
use tools.plan

stick xs: List<Int> = [1, 2]
exhale plan.look(xs)
exhale plan.take(xs.copy())
exhale plan.take(move xs)
```

```cigar tools/plan.cigar
strength full
pub pull take(owned xs: List<Int>) -> Int {
  snuff xs.len()
}
```

```cigar
# expect: E1502
strength medium
use tools.plan

stick xs: List<Int> = [1, 2]
exhale plan.take(xs)
```

## Memory

*(Decided: #3. The reasons and the measurements are in
[ADR 0002](decisions/0002-memory.md).)*

- **Automatic by default.** At mild and medium nothing is freed by hand:
  values are reference counted, and a value is released the moment its last
  holder lets go, so a resource closes in a known order, which the journal
  relies on. There are no collector pauses.
- **Reuse.** A list, map or record held by one holder and replaced by an
  updated copy is updated in place: the functional form costs no more than
  the mutating one. The count says when that is safe.
- **Cycles.** A cycle through a mutable container is found and released by a
  cycle collector that runs when the count traffic says garbage may exist;
  immutable data cannot form a cycle.
- **Ownership at full.** `owned`, `borrow` and `move` are checked statically
  and erased at run time. The model is deliberately smaller than Rust's: a
  **borrow is scoped to a block** and checked locally, with no lifetime
  parameters.
- **The boundary rule.** A value crossing from full to medium is **copied or
  wrapped in a counted handle**, which the compiler decides and `cig
  explain --layers` shows. Nothing a medium file holds ever points into
  storage a full file owns.

## Calling Rust and C

*(Decided: #5. The rules are final; the syntax below is what the first
implementation builds, and `foreign` is still `E1102` until it lands.)*

A foreign function is code CigarScript did not write and cannot watch, so
the rules start from that. `foreign` is a full-strength feature.

**C.** A `foreign "c"` block declares signatures; nothing else about the
library is guessed.

<!-- expect: E1102 -->
```cigar
strength full

foreign "c" {
  pure pull strlen(s: Text) -> Int
  pull remove(path: Path) -> Int
    journal with snapshot(path) undo restore(path)
}

burn {
  exhale strlen("cigar")
}
```

- **Linking is named in `cigar.toml`**, never in the source: a system
  library by name, any other by path and the SHA-256 it must have (the file
  is checked when the program is built and again when it is loaded).

  ```toml
  [foreign.c.libc]
  system = "c"

  [foreign.c.sha]
  path   = "native/libsha.so"
  sha256 = "9f2b..."
  ```

  A block names its library with `foreign "c" from "sha" { ... }`; with no
  `from` it is the system libraries listed. `cigar.toml` is the same file
  carton packages use (#15).
- **Signatures are types, and only types that cross.** `Int`, `Float`,
  `Bool`, `Text`, `Path`, the sized numbers, and `Bytes` with its length. A
  `Text` is passed as a NUL-terminated UTF-8 string that lives for the call;
  a `Text` result is copied, and a library that allocated it says how to
  release it (`free(name)`). Any other type in a signature is an error where
  it is written. A value coming back is checked at the boundary like any
  value entering a typed place (`E1210`).

**Rust.** A crate opts in, function by function, with an attribute from the
`cigar-export` crate:

```rust
#[cigar::export]
pub fn sha256_hex(data: &str) -> String { /* ... */ }

#[cigar::export(pure)]
pub fn double(n: i64) -> i64 { n * 2 }
```

The attribute generates the C-ABI shim and the CigarScript declaration file
(`<crate>.foreign.cigar`) from the Rust signature, which can only use the
types above. A panic is caught at the shim and arrives as a `cough`, never
as an unwind through the runtime. Nothing is exported that does not carry
the attribute, and an export is effectful unless it says `pure`.

**The burn rule.**

1. **Effectful unless declared `pure`.** A foreign function with no `pure` is
   assumed to touch the world.
2. **Burn-only.** An effectful foreign function is called only inside a
   `burn { }`, the same rule as every other effect; outside one it is the
   same burn error. A `pure` function may be called anywhere.
3. **Irreversible unless journaled.** Inside a burn an effectful call is
   journaled as an **irreversible** op, as a process the kernel cannot watch
   is today. The plan (`--dry-run`) lists it as irreversible and does not
   call it; rollback names it as not undone; a trial never repeats it.
4. **An adapter makes it reversible.** `journal with snapshot(args) undo
   restore(args)` names a before-state capture and its compensation, both
   CigarScript functions in the program. The call lowers to a `burn (s) {
   ... } unburn { ... }`: the snapshot runs first and its result is the
   state the compensation gets back, so the op is **compensated**, not
   irreversible. Both halves are required: one without the other is an error
   where it is written.
5. **`pure` is a promise the doctor tests.** A `pure` declaration that has
   effects is the author's bug, and the doctor catches the common ones: it
   dry-runs the program with the ghost's write check on, and a `pure` foreign
   call that writes a file, opens a socket or starts a process is reported
   with its declaration. It finds mistakes; it does not prove purity, and a
   `pure` function it cannot catch is still the author's.
6. **The guard still watches.** Foreign code runs in the program's process
   with the program's privileges. The guard (otmof-ops/cig-orchestrator#55
   and #57) watches that process as it watches any other: a declaration
   lowers no guard level, and `pure` exempts nothing from it.

## Reserved words

The words below are **contextual keywords** (#22 D1): a word is a keyword only
where its feature's syntax begins, and a name everywhere else. That is what
makes turning the strength up additive, and what lets a file read a field
the data already has (`r.match` from parsed JSON, the `.layer` of a box).

| word | belongs to | strength | it is the keyword when |
|---|---|---|---|
| `strength` | the declaration | all | first statement of the file (`E1103` anywhere else as a name) |
| `coughs` | typed coughs | medium | a type name follows |
| `record`, `enum`, `interface`, `impl` | records, enums, interfaces, implementations | medium | a name follows (`record Rule {`) |
| `match` | pattern matching | medium | an expression follows (`match x {`) |
| `use`, `pub` | modules, exports | medium | a name (`use tools`) or a declaration (`pub pull`) follows |
| `into`, `measure` | `into` and `measure` on built-in types | medium | `a into b`, `measure x`, or `for` follows (`into for T = ...`) |
| `owned`, `borrow`, `move` | ownership | full | a name follows (`owned x`, `move x`) |
| `parallel`, `channel` | concurrency | full | `parallel(...) for`, `within parallel(n) {`, `channel<T>(` (`pull parallel(x) {` declares a function of that name) |
| `within`, `layer` | context blocks, new layers | full | a name follows (`within retry(3) {`, `layer audit {`) |
| `foreign`, `unchecked` | calls into Rust and C, unchecked blocks | full (not built) | a signature, or `{`, follows |

Three places are never keywords:

- **after `.` or `?.`**: `r.match`, `box.layer`, `x.use(1)`, and `m.into` in
  any statement (`exhale m.into, n`; `m.into into seen` appends the field);
- **as a key** of a map, a record literal or a record's fields: `{layer: 1}`,
  `Rule { match: "go" }`;
- **`owned` or `borrow` with no name after it** in a parameter list:
  `pull f(borrow)` has a parameter named `borrow` (`E1105` at full, where the
  word is reserved, and `W1234` below);
- **inside a string or a comment**, as everywhere.

A word that is neither a keyword by its shape nor in those places is a name,
and what that costs depends on the file's strength:

- at a strength that reserves the word it is `E1105`: "`match` is a reserved
  word in `.cigar` files; rename it, or write `r#match`";
- below it, it is allowed with the warning `W1234`: "`match` will be a keyword
  if this file goes to medium". A mild file can keep `stick match = 1`, and
  turning the strength up tells it where to rename before it breaks.

A shape that reads both ways (`measure(x)`: the keyword and an operand in
parentheses, or a call of a name) is the keyword at a strength that reserves
the word and a name below it.

**Raw identifiers.** `r#word` is the name `word` even when `word` is reserved:
`stick r#match = 1`, `r#match + 1`. It is for medium and full (a mild file
reads `#` as a comment, as CigScript does, so `r#match` at mild is `E1101`).
After a `.` or as a key it is the field or key `word` itself (`x.r#use` is
`x.use`; `{r#layer: 1}` has the key `layer`). As a variable it is the name
`r_word` underneath, which shows in messages that quote the variable, and
`r#word` with `r_word` in one file is `E1105`.

The table and the feature table agree: a word is reserved because a row
in the feature table detects it. A `.cig` file reserves none of them: a
reserved word as a name in a `.cig` file is, at most, the hint that file
gets for medium.

## The design questions

| question | answer | status | where |
|---|---|---|---|
| #1 how far the superset goes | `.cig` files never get new errors, only hints; `.cigar` files at medium and above get them as errors | decided | [Files and strengths](#files-and-strengths); `tests/superset.rs` |
| #2 the type system at medium | local inference inside functions, types written at module boundaries; `T?` with `?.` and `??`; `cough` stays, typed in signatures (`coughs`), and `Result<T, E>` with `?` carries the same failures as values, `cough` becoming `Err` in a function that returns one | decided | [Types, values and checks](#types-values-and-checks) |
| #3 memory | reference counting with reuse, a cycle collector for mutable containers, ownership at full, borrows scoped to a block, copy or wrap at the boundary | decided | [Memory](#memory); [ADR 0002](decisions/0002-memory.md) |
| #4 which feature at which strength | the feature table above | decided | [The feature table](#the-feature-table) |
| #5 calling Rust and C | `foreign` blocks and `#[cigar::export]`, effectful unless declared `pure`, burn-only, irreversible unless journaled with a snapshot and an undo | decided (rules; not yet built) | [Calling Rust and C](#calling-rust-and-c) |

The medium and full constructs also follow #9 (records, enums and `match`),
#10 (modules, generics and interfaces) and #13 (layers) as their issues
state; their syntax is provisional with them. A decided question stays
decided: a change is a new ADR that supersedes the old one.

## Not built yet

- `foreign` and `#[cigar::export]` (#5: the rules are decided, the
  implementation is not built), `unchecked` blocks (#12), and user-declared
  `within` contexts (#13): each is `E1102`.
- Custom journaling adapters for a `burn` (#12) and scripts reading each
  other's results by context (#14): no syntax yet.
- `cig explain --layers` forwarding to `cigar explain --layers` (cig-script's
  side of #13), the experience warning (#12, #13), carton (#15) and the
  language server (#16).
- The semantics of each construct by reduction to CigScript's core are
  written here as each construct is built; the lowering is the working
  definition until they are.
- The memory model's implementation (#3): reuse and the cycle collector are
  the runtime's to build; today's runtime reference counts without reuse
  (ADR 0002 has the numbers).
