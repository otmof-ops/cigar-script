// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! What cig fixes about a built-in's result (otmof-ops/cig-script#339,
//! step C3).
//!
//! The checker's signatures of the built-ins (`stdlib.rs`) are what a call
//! is typed by. This table is narrower: the built-ins whose result cig
//! fixes whatever they are handed (they give that, or they raise), and the
//! ones that hand on what they were given. A value from one of these is
//! proven; any other built-in's result is checked where it meets a declared
//! type.
//!
//! Every row is a claim about cig, and `tests/fixed.rs` asks cig: each is
//! called a few hundred times with arguments of every kind its signature
//! takes, and what comes back is what the row says, or the call raised. A
//! built-in the test cannot call (one that reads a file, starts a process
//! or needs a burn) has no row.

use crate::types::Ty;

/// Where a built-in is found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On {
    /// `len(x)`.
    Global,
    /// `math.sqrt(x)`.
    Module(&'static str),
    /// A method of a text, a list, a map.
    Text,
    List,
    Map,
}

/// What a built-in gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gives {
    /// A whole number.
    Int,
    /// A number: a whole one or a float (what a `Float` holds).
    Number,
    Text,
    Bool,
    Null,
    /// A list of texts.
    Texts,
    /// A list of whole numbers.
    Ints,
    /// A text, or `null`.
    TextOrNull,
    /// A list of items the list it is called on holds (`slice`, `sort`,
    /// `repeat`).
    ItsItems,
    /// An item of the list it is called on, or `null` (`pop`, `first`).
    AnItemOrNull,
    /// An item of the list it is called on (`remove`).
    AnItem,
    /// One of its arguments, as it was, when each is a number (`math.abs`,
    /// `math.min`; `math.min` of one list gives an item of the list, and
    /// the row says nothing of that).
    AnArgument,
    /// A list of values the map it is called on holds.
    ItsValues,
    /// A value of the map it is called on, or `null`.
    AValueOrNull,
    /// A value of the map, or an item of the list, it is called on, or its
    /// last argument (`m.get(key, default)`).
    HeldOrDefault,
}

pub struct Row {
    pub on: On,
    pub name: &'static str,
    /// The number of arguments the row is for, where the result depends on
    /// it (`math.round(x)` is an `Int`, `math.round(x, places)` a number).
    pub args: Option<usize>,
    pub gives: Gives,
}

const fn row(on: On, name: &'static str, gives: Gives) -> Row {
    Row {
        on,
        name,
        args: None,
        gives,
    }
}

const fn with(on: On, name: &'static str, args: usize, gives: Gives) -> Row {
    Row {
        on,
        name,
        args: Some(args),
        gives,
    }
}

const MATH: On = On::Module("math");
const TEXT: On = On::Module("text");
const HASH: On = On::Module("hash");
const JSON: On = On::Module("json");
const TIME: On = On::Module("time");
const PATH: On = On::Module("path");
const CSV: On = On::Module("csv");

/// The modules that have a row.
pub const MODULES: &[&str] = &["math", "text", "hash", "json", "time", "path", "csv"];

pub const ROWS: &[Row] = &[
    row(On::Global, "len", Gives::Int),
    row(On::Global, "str", Gives::Text),
    row(On::Global, "repr", Gives::Text),
    row(On::Global, "type_of", Gives::Text),
    row(On::Global, "bool", Gives::Bool),
    row(On::Global, "int", Gives::Int),
    row(On::Global, "float", Gives::Number),
    row(On::Global, "keys", Gives::Texts),
    row(On::Global, "range", Gives::Ints),
    row(MATH, "sqrt", Gives::Number),
    row(MATH, "floor", Gives::Int),
    row(MATH, "ceil", Gives::Int),
    with(MATH, "round", 1, Gives::Int),
    with(MATH, "round", 2, Gives::Number),
    row(MATH, "abs", Gives::AnArgument),
    row(MATH, "min", Gives::AnArgument),
    row(MATH, "max", Gives::AnArgument),
    row(MATH, "pow", Gives::Number),
    row(MATH, "clamp", Gives::AnArgument),
    row(TIME, "now_ms", Gives::Int),
    row(TIME, "mono_ns", Gives::Int),
    row(TIME, "now_iso", Gives::Text),
    row(TIME, "stamp", Gives::Text),
    row(TIME, "format_ms", Gives::Text),
    row(PATH, "join", Gives::Text),
    row(PATH, "base", Gives::Text),
    row(PATH, "ext", Gives::Text),
    row(PATH, "stem", Gives::Text),
    row(PATH, "dir", Gives::Text),
    row(PATH, "normalize", Gives::Text),
    row(PATH, "with_ext", Gives::Text),
    row(PATH, "is_abs", Gives::Bool),
    row(PATH, "abs", Gives::Text),
    row(PATH, "parts", Gives::Texts),
    row(CSV, "stringify", Gives::Text),
    row(TEXT, "matches", Gives::Bool),
    row(TEXT, "find", Gives::TextOrNull),
    row(TEXT, "template", Gives::Text),
    row(TEXT, "split", Gives::Texts),
    row(TEXT, "find_all", Gives::Texts),
    row(TEXT, "replace", Gives::Text),
    row(HASH, "sha256", Gives::Text),
    row(HASH, "short", Gives::Text),
    row(JSON, "stringify", Gives::Text),
    row(On::Text, "len", Gives::Int),
    row(On::Text, "to_int", Gives::Int),
    row(On::Text, "to_float", Gives::Number),
    row(On::Text, "upper", Gives::Text),
    row(On::Text, "lower", Gives::Text),
    row(On::Text, "trim", Gives::Text),
    row(On::Text, "trim_start", Gives::Text),
    row(On::Text, "trim_end", Gives::Text),
    row(On::Text, "reverse", Gives::Text),
    row(On::Text, "split", Gives::Texts),
    row(On::Text, "lines", Gives::Texts),
    row(On::Text, "chars", Gives::Texts),
    row(On::Text, "contains", Gives::Bool),
    row(On::Text, "starts_with", Gives::Bool),
    row(On::Text, "ends_with", Gives::Bool),
    row(On::Text, "is_empty", Gives::Bool),
    row(On::Text, "replace", Gives::Text),
    row(On::Text, "find", Gives::Int),
    row(On::Text, "count", Gives::Int),
    row(On::Text, "slice", Gives::Text),
    row(On::Text, "repeat", Gives::Text),
    row(On::Text, "pad_left", Gives::Text),
    row(On::Text, "pad_right", Gives::Text),
    row(On::List, "len", Gives::Int),
    row(On::List, "index_of", Gives::Int),
    row(On::List, "count", Gives::Int),
    row(On::List, "is_empty", Gives::Bool),
    row(On::List, "contains", Gives::Bool),
    row(On::List, "any", Gives::Bool),
    row(On::List, "all", Gives::Bool),
    row(On::List, "join", Gives::Text),
    row(On::List, "each", Gives::Null),
    row(On::List, "slice", Gives::ItsItems),
    row(On::List, "reverse", Gives::ItsItems),
    row(On::List, "sort", Gives::ItsItems),
    row(On::List, "sort_by", Gives::ItsItems),
    row(On::List, "unique", Gives::ItsItems),
    row(On::List, "copy", Gives::ItsItems),
    row(On::List, "repeat", Gives::ItsItems),
    row(On::List, "filter", Gives::ItsItems),
    row(On::List, "pop", Gives::AnItemOrNull),
    row(On::List, "first", Gives::AnItemOrNull),
    row(On::List, "last", Gives::AnItemOrNull),
    row(On::List, "find", Gives::AnItemOrNull),
    row(On::List, "min", Gives::AnItemOrNull),
    row(On::List, "max", Gives::AnItemOrNull),
    row(On::List, "remove", Gives::AnItem),
    row(On::List, "sum", Gives::Number),
    row(On::Map, "len", Gives::Int),
    row(On::Map, "is_empty", Gives::Bool),
    row(On::Map, "has", Gives::Bool),
    row(On::Map, "keys", Gives::Texts),
    row(On::Map, "values", Gives::ItsValues),
    row(On::Map, "remove", Gives::AValueOrNull),
    with(On::Map, "get", 1, Gives::AValueOrNull),
    with(On::Map, "get", 2, Gives::HeldOrDefault),
    with(On::List, "get", 2, Gives::HeldOrDefault),
];

/// The row for a built-in called with `args` arguments.
pub fn find(on: On, name: &str, args: usize) -> Option<&'static Row> {
    ROWS.iter()
        .find(|r| r.on == on && r.name == name && r.args.is_none_or(|n| n == args))
}

/// The checker's own signature of a row's built-in: the types of its
/// parameters, how many at the end may be left out, and the type of each
/// further one it takes. A list's items are the type parameter `T`, a
/// map's values `V`.
pub fn params(r: &Row) -> Option<(Vec<Ty>, usize, Option<Ty>)> {
    let p = |n: &str| Ty::Param(n.to_string());
    let s = match r.on {
        On::Global => super::stdlib::function(None, r.name),
        On::Module(m) => super::stdlib::function(Some(m), r.name),
        On::Text => super::stdlib::method(&Ty::Text, r.name),
        On::List => super::stdlib::method(&Ty::List(Box::new(p("T"))), r.name),
        On::Map => super::stdlib::method(&Ty::Map(Box::new(p("V"))), r.name),
    }?;
    Some((s.params, s.optional, s.rest))
}
