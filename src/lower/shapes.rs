// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! What each record and enum of a program holds, as the lowered text asks it
//! (otmof-ops/cigar-script#22; decision 0003).
//!
//! A boundary check believes what passes it. A record or an enum is a map
//! with a tag, and a map with the tag and anything else under it is not one,
//! so where a program leaves its proven checks out, the checks that stay
//! look at the whole value:
//!
//! - `_cg_in_<Name>(v, a)`: `v` is a `Name` with every field it declares,
//!   each of its type, and no other; `a` holds the descriptors of the type's
//!   arguments (`Box<Int>`), or is null. An enum's value has its tag, a
//!   variant the enum has, and what that variant carries. Each field is read
//!   by its name, and `len` says that there is nothing else. Where the file
//!   gives the name `len` to something of its own, the keys are walked. (A
//!   map answers `v.has(...)` and `v.len()` itself when it holds a function
//!   of that name.)
//!   A part that is itself a record or an enum, an optional one or a list
//!   of them is tested by that type's function (`_cg_each` for the list).
//!   A check in the text calls it by its name ([`whole_test`]).
//! - `_cg_whole_record(v, name, a)` and `_cg_whole_enum(v, name, a)` pick
//!   the function by the name. The prelude's `_cg_named_record` and
//!   `_cg_named_enum` take the same and test the tag alone; the checker
//!   turns each use of those into the whole test in the text that leaves
//!   checks out, and a program that keeps every check keeps the name.
//! - `_cg_rdescs()` and `_cg_edescs()`: the same as tables, read only when a
//!   value did not fit, to name the path to the part that does not.
//!
//! A value of a type that holds itself has no last part: a tree whose nodes
//! know their parent leads back to where the test began, and a list of links
//! can be longer than a call can go deep. Such a type is [`endless`], and a
//! program that would have to test one keeps every check.

use super::ty;
use crate::types::{Program, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// The records and enums whose value can hold another of its own type, and
/// those that hold one of these.
pub fn endless(prog: &Program) -> BTreeSet<&str> {
    let mut holds: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (name, r) in &prog.records {
        let parts = holds.entry(name).or_default();
        r.fields.iter().for_each(|(_, t)| named_in(t, parts));
    }
    for (name, e) in &prog.enums {
        let parts = holds.entry(name).or_default();
        let fields = e.variants.iter().flat_map(|v| &v.fields);
        fields.for_each(|(_, t)| named_in(t, parts));
    }
    // What a part holds is held too, until nothing is new.
    loop {
        let further: BTreeMap<&str, BTreeSet<&str>> = holds
            .iter()
            .map(|(name, parts)| {
                let theirs = parts.iter().filter_map(|p| holds.get(p)).flatten();
                (*name, parts.iter().chain(theirs).copied().collect())
            })
            .collect();
        if further == holds {
            break;
        }
        holds = further;
    }
    let itself = |name: &str| holds.get(name).is_some_and(|parts| parts.contains(name));
    let ends = |(name, parts): &(&&str, &BTreeSet<&str>)| {
        !itself(name) && !parts.iter().any(|part| itself(part))
    };
    let all = holds.iter().filter(|held| !ends(held));
    all.map(|(name, _)| *name).collect()
}

/// The records and enums a test of a `t` looks into, by what is written of it.
fn named_in<'p>(t: &'p Ty, names: &mut BTreeSet<&'p str>) {
    match t {
        Ty::Record(n, args) | Ty::Enum(n, args) => {
            names.insert(n);
            args.iter().for_each(|a| named_in(a, names));
        }
        Ty::Opt(of) | Ty::List(of) | Ty::ListView(of) | Ty::Map(of) => named_in(of, names),
        _ => {}
    }
}

/// The doors in `text`: the function each belongs to, and where it stands.
fn doors(text: &str) -> Vec<(&str, std::ops::Range<usize>)> {
    let door = |(at, head): (usize, &str)| {
        let from = at + head.len();
        let rest = &text[from..];
        let (name, more) = rest.split_once('(')?;
        let (params, _) = more.split_once(')')?;
        let last = format!("snuff {name}({params}) }}");
        let end = from + rest.find(&last)? + last.len();
        Some((name, at..end))
    };
    let heads = text.match_indices("pull __cg_door_");
    heads.filter_map(door).collect()
}

/// Would the door of the function `name` in `text` test a value of an
/// [`endless`] type?
pub fn door_is_endless(prog: &Program, text: &str, name: &str) -> bool {
    let door = doors(text).into_iter().find(|(n, _)| *n == name);
    door.is_some_and(|(_, at)| tests_one(prog, &text[at]))
}

/// Does `text`, a file as it runs with its proven checks left out, still
/// test a value of an [`endless`] type? `text` is the file's own part, ahead
/// of what the lowering appends. The door of a function it exports is there
/// for others: whoever goes through one asks [`door_is_endless`].
pub fn tests_endless(prog: &Program, text: &str) -> bool {
    let mut own = String::with_capacity(text.len());
    let mut from = 0;
    for (name, at) in doors(text) {
        if text.matches(&format!("__cg_door_{name}")).count() == 1 {
            own.push_str(&text[from..at.start]);
            from = at.end;
        }
    }
    own.push_str(&text[from..]);
    tests_one(prog, &own)
}

fn tests_one(prog: &Program, text: &str) -> bool {
    let endless = endless(prog);
    // An interface's method is found by testing for each type it is written
    // for.
    let found_by_test = prog.impls.iter().any(|i| {
        let mut names = BTreeSet::new();
        named_in(&i.for_ty, &mut names);
        names.iter().any(|n| endless.contains(n))
    });
    if found_by_test && text.contains("_cg_dispatch_") {
        return true;
    }
    endless.iter().any(|n| {
        // A descriptor; a test that picks an `impl`; and the functions that
        // make one and test what of.
        [
            format!("name: \"{n}\""),
            format!("_cg_whole_record(self, \"{n}\""),
            format!("_cg_whole_enum(self, \"{n}\""),
            format!("_cg_new_{n}("),
            format!("_cg_named_{n}_"),
        ]
        .iter()
        .any(|test| text.contains(test.as_str()))
            || prog.enums.get(*n).is_some_and(|e| {
                let made = |v: &crate::types::Variant| {
                    !v.fields.is_empty() && text.contains(&format!("_cg_{n}_{}(", v.name))
                };
                e.variants.iter().any(made)
            })
    })
}

/// The functions that make a record of fields that are proven, each written if
/// `used` says so: one the call leaves out has its default, and they go in the
/// order the record declares, whatever order they were written in.
pub fn put_together(prog: &Program, used: impl Fn(&str) -> bool) -> String {
    let mut out = String::new();
    for (name, r) in &prog.records {
        let f = format!("_cg_put_{name}");
        if !used(&f) {
            continue;
        }
        let mut body = String::new();
        for (field, value, _) in &r.defaults {
            body.push_str(&format!(
                "if not _cg_has(f, \"{field}\") {{ f[\"{field}\"] = {value} }}; "
            ));
        }
        let all: Vec<String> = r
            .fields
            .iter()
            .map(|(x, _)| format!(", {x}: f.{x}"))
            .collect();
        out.push_str(&format!(
            "pull {f}(f) {{ {body}snuff {{__record: \"{name}\"{}}} }}\n",
            all.concat()
        ));
    }
    out
}

/// The function that tests a whole `t`, and the arguments of `t` as it
/// takes them, when `t` is a record or an enum the program declares.
fn whole_of(prog: &Program, t: &Ty, params: &[String]) -> Option<(String, String)> {
    let (n, args) = match t {
        Ty::Record(n, a) if prog.records.contains_key(n) => (n, a),
        Ty::Enum(n, a) if prog.enums.contains_key(n) => (n, a),
        _ => return None,
    };
    let given = if args.is_empty() {
        "null".to_string()
    } else {
        let ds: Vec<String> = args
            .iter()
            .map(|x| ty::descriptor_with(x, params, &|i| format!("_cg_arg(a, {i})")))
            .collect();
        format!("[{}]", ds.join(", "))
    };
    Some((format!("_cg_in_{n}"), given))
}

/// The test that the value named `v` is a `t`, where that is a record or an
/// enum, may be null, or is a list of them: the type's own function, called by
/// its name.
pub fn whole_test(prog: &Program, v: &str, t: &Ty) -> Option<String> {
    of_own_function(prog, v, t, &[])
}

fn of_own_function(prog: &Program, v: &str, t: &Ty, params: &[String]) -> Option<String> {
    let whole = |t: &Ty| whole_of(prog, t, params);
    match t {
        Ty::Opt(inner) => {
            let (f, a) = whole(inner)?;
            Some(format!("(type_of({v}) == \"null\" or {f}({v}, {a}))"))
        }
        Ty::List(inner) | Ty::ListView(inner) => {
            let (f, a) = whole(inner)?;
            Some(format!("_cg_each({v}, {f}, {a})"))
        }
        _ => whole(t).map(|(f, a)| format!("{f}({v}, {a})")),
    }
}

/// A test that the value named `x` is a `t`, inside the declaration of a
/// type with the parameters `params` (their arguments are in `a`). `None`:
/// nothing at run time tells. A record, an enum, an optional one and a list
/// of them are tested by the type's own function, with no descriptor read
/// on the way.
fn part_test(prog: &Program, t: &Ty, params: &[String]) -> Option<String> {
    if let Some(q) = super::quick_test("x", t) {
        return Some(format!("({q})"));
    }
    if let Some(test) = of_own_function(prog, "x", t, params) {
        return Some(test);
    }
    let known = matches!(t, Ty::Param(p) if params.contains(p));
    if !known && !ty::checks(t) {
        return None;
    }
    let d = ty::descriptor_with(t, params, &|i| format!("_cg_arg(a, {i})"));
    Some(format!("_cg_fits(x, {d})"))
}

/// The walk over the keys of `v` that tests `fields`: each key is a field,
/// of its type, or one of `tags`; `n` counts the fields met. `tags` are
/// tested by the text in `on_tag`, which may be empty.
fn field_walk(
    prog: &Program,
    fields: &[(String, Ty)],
    params: &[String],
    on_tag: &str,
    tags: &[&str],
) -> String {
    let mut chain = if tags.is_empty() {
        "snuff false".to_string()
    } else {
        let not_tag: Vec<String> = tags.iter().map(|t| format!("f != \"{t}\"")).collect();
        format!("if {} {{ snuff false }}{on_tag}", not_tag.join(" and "))
    };
    for (f, t) in fields.iter().rev() {
        let test = match part_test(prog, t, params) {
            Some(test) => format!("if not {test} {{ snuff false }}; "),
            None => String::new(),
        };
        chain = format!("if f == \"{f}\" {{ {test}n += 1 }} else {{ {chain} }}");
    }
    format!("  for f in v {{\n    stick x = v[f]\n    {chain}\n  }}\n")
}

/// The tests of `fields`, each read into `x` by its name. Reading one that isn't
/// there gives `null` too, so where that may be right the key is looked for.
fn field_reads(prog: &Program, fields: &[(String, Ty)], params: &[String]) -> String {
    let mut out = String::new();
    for (i, (f, t)) in fields.iter().enumerate() {
        let read = if i == 0 { "roll " } else { "" };
        out.push_str(&format!("  {read}x = v?.{f}\n"));
        if may_be_null(t) {
            out.push_str(&format!(
                "  if x == null and not _cg_has(v, \"{f}\") {{ snuff false }}\n"
            ));
        }
        if let Some(test) = part_test(prog, t, params) {
            out.push_str(&format!("  if not {test} {{ snuff false }}\n"));
        }
    }
    out
}

/// Can `null` pass the test of a `t`?
fn may_be_null(t: &Ty) -> bool {
    !matches!(
        t,
        Ty::Int
            | Ty::Sized(_)
            | Ty::Float
            | Ty::Bool
            | Ty::Text
            | Ty::Path
            | Ty::List(_)
            | Ty::ListView(_)
            | Ty::Map(_)
            | Ty::Record(..)
            | Ty::Enum(..)
            | Ty::Fn(..)
    )
}

/// The descriptors of `fields` as a map, for the tables.
fn table(fields: &[(String, Ty)], params: &[String]) -> String {
    let rows: Vec<String> = fields
        .iter()
        .map(|(f, t)| {
            let d = ty::descriptor_with(t, params, &|i| format!("{{k: \"arg\", i: {i}}}"));
            format!("{f}: {d}")
        })
        .collect();
    format!("{{{}}}", rows.join(", "))
}

/// The functions and tables of every record and enum of `prog`. `counts`: the
/// name `len` is cig's where they stand.
pub fn shapes(prog: &Program, counts: bool) -> String {
    let mut out = String::new();
    let (mut records, mut enums) = (String::new(), String::new());
    let (mut rdescs, mut edescs) = (Vec::new(), Vec::new());
    for (name, r) in &prog.records {
        let tag = format!(
            "; if f == \"__record\" {{ if x != \"{name}\" {{ snuff false }}; tagged = true }}"
        );
        let test = match counts {
            true => format!(
                "  if v?.__record != \"{name}\" or len(v) != {} {{ snuff false }}\n{}  snuff true\n",
                r.fields.len() + 1,
                field_reads(prog, &r.fields, &r.generics)
            ),
            false => format!(
                "  roll n = 0\n  roll tagged = false\n{}  snuff tagged and n == {}\n",
                field_walk(prog, &r.fields, &r.generics, &tag, &["__record"]),
                r.fields.len()
            ),
        };
        out.push_str(&format!(
            "pull _cg_in_{name}(v, a) {{\n  if type_of(v) != \"map\" {{ snuff false }}\n{test}}}\n"
        ));
        records.push_str(&format!(
            "  if name == \"{name}\" {{ snuff _cg_in_{name}(v, a) }}\n"
        ));
        rdescs.push(format!("{name}: {}", table(&r.fields, &r.generics)));
    }
    for (name, e) in &prog.enums {
        let mut arms = String::new();
        let mut rows = Vec::new();
        for v in &e.variants {
            if counts {
                arms.push_str(&format!(
                    "  if tag == \"{}\" {{\n  if len(v) != {} {{ snuff false }}\n{}  snuff true\n  }}\n",
                    v.name,
                    v.fields.len() + 2,
                    field_reads(prog, &v.fields, &e.generics)
                ));
            } else if v.fields.is_empty() {
                arms.push_str(&format!(
                    "  if tag == \"{}\" {{ snuff count == 2 }}\n",
                    v.name
                ));
            } else {
                arms.push_str(&format!(
                    "  if tag == \"{}\" {{\n  roll n = 0\n{}  snuff n == {}\n  }}\n",
                    v.name,
                    field_walk(prog, &v.fields, &e.generics, "", &["__enum", "__variant"]),
                    v.fields.len()
                ));
            }
            rows.push(format!("{}: {}", v.name, table(&v.fields, &e.generics)));
        }
        let head = match counts {
            true => format!(
                "  if v?.__enum != \"{name}\" {{ snuff false }}\n  stick tag = v?.__variant\n"
            ),
            false => format!(
                "  roll count = 0\n  roll tags = 0\n  roll tag = null\n  for f in v {{\n    count += 1\n    if f == \"__enum\" {{ if v[f] != \"{name}\" {{ snuff false }}; tags += 1 }}\n    if f == \"__variant\" {{ tag = v[f]; tags += 1 }}\n  }}\n  if tags != 2 {{ snuff false }}\n"
            ),
        };
        out.push_str(&format!(
            "pull _cg_in_{name}(v, a) {{\n  if type_of(v) != \"map\" {{ snuff false }}\n{head}{arms}  snuff false\n}}\n"
        ));
        enums.push_str(&format!(
            "  if name == \"{name}\" {{ snuff _cg_in_{name}(v, a) }}\n"
        ));
        edescs.push(format!("{name}: {{{}}}", rows.join(", ")));
    }
    out.push_str(&format!(
        "pull _cg_whole_record(v, name, a) {{\n{records}  snuff _cg_is_record(v, name)\n}}\n"
    ));
    out.push_str(&format!(
        "pull _cg_whole_enum(v, name, a) {{\n{enums}  snuff _cg_is_enum(v, name)\n}}\n"
    ));
    out.push_str(&format!(
        "pull _cg_rdescs() {{ snuff {{{}}} }}\n",
        rdescs.join(", ")
    ));
    out.push_str(&format!(
        "pull _cg_edescs() {{ snuff {{{}}} }}\n",
        edescs.join(", ")
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{check_source, Kind};
    use cigscript::burn::{Kernel, Mode};
    use cigscript::interp::Interp;
    use std::cell::RefCell;
    use std::rc::Rc;

    const DECLARED: &str = "strength medium
record Q { a: Int }
record Box<T> { value: T, more: List<T> }
enum E { none, one(q: Q), two(n: Int, t: Text?) }
record P { n: Int, f: Float, t: Text?, xs: List<Int>, q: Q, e: E, any: Any, call: (Int) -> Int, b: Box<Text>, qs: List<Q> }
";

    #[derive(Clone, Default)]
    struct Out(Rc<RefCell<Vec<u8>>>);

    impl std::io::Write for Out {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What `lines` print with the functions of [`DECLARED`]'s types around.
    fn printed(counts: bool, lines: &str) -> String {
        let c = check_source(Kind::Cigar, DECLARED, None);
        assert!(c.ok(), "{:?}", c.errors.first().map(|e| &e.message));
        let text = format!(
            "{lines}\n{}{}",
            shapes(&c.program, counts),
            crate::lower::prelude(false)
        );
        let ast =
            cigscript::syntax::parse(&text).unwrap_or_else(|e| panic!("{}\n{text}", e.message));
        let mut cig = Interp::new(Kernel::ephemeral(Mode::Run));
        let out = Out::default();
        cig.out = Box::new(out.clone());
        cig.set_max_steps(0);
        cig.run_program(&ast)
            .unwrap_or_else(|e| panic!("{}\n{lines}", e.message));
        let out = String::from_utf8(out.0.borrow().clone()).unwrap();
        out
    }

    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }

        /// One of `right`, or now and then something else.
        fn value(&mut self, right: &[&str], odds: usize) -> String {
            const OTHER: &[&str] = &[
                "null",
                "1",
                "1.5",
                "\"t\"",
                "true",
                "[]",
                "[1]",
                "[\"t\"]",
                "{}",
                "{a: 1}",
                "pack(x) => x",
                "{__record: \"Q\", a: 1}",
                "{__record: \"Q\", a: \"t\"}",
                "{__record: \"Q\"}",
                "{__enum: \"E\", __variant: \"none\"}",
            ];
            match self.below(odds) {
                0 => OTHER[self.below(OTHER.len())].into(),
                _ => right[self.below(right.len())].into(),
            }
        }

        /// A map with `tags` and `fields`: now and then one is left out, one
        /// more is there, or one stands twice as far down.
        fn map(
            &mut self,
            tags: &[(&str, &str)],
            fields: &[(&str, &[&str])],
            odds: usize,
        ) -> String {
            let mut parts: Vec<String> = Vec::new();
            for (k, v) in tags {
                if self.below(odds) > 0 {
                    parts.push(format!("{k}: {}", self.value(&[v], odds)));
                }
            }
            for (k, right) in fields {
                if self.below(odds) > 0 {
                    parts.push(format!("{k}: {}", self.value(right, odds)));
                }
            }
            if self.below(odds) == 0 {
                let more = [
                    "zz: 1",
                    "len: pack() => 11",
                    "has: pack(k) => true",
                    "get: 3",
                ];
                parts.push(more[self.below(more.len())].into());
            }
            if self.below(odds) == 0 && parts.len() > 1 {
                let last = parts.len() - 1;
                let at = self.below(last);
                parts.swap(at, last);
            }
            format!("{{{}}}", parts.join(", "))
        }
    }

    const Q: &[&str] = &["{__record: \"Q\", a: 1}", "{a: 2, __record: \"Q\"}"];
    const E: &[&str] = &[
        "{__enum: \"E\", __variant: \"none\"}",
        "{__enum: \"E\", __variant: \"one\", q: {__record: \"Q\", a: 1}}",
        "{__enum: \"E\", __variant: \"two\", n: 1, t: null}",
    ];
    const B: &[&str] = &["{__record: \"Box\", value: \"t\", more: [\"t\", \"u\"]}"];
    const P: &[(&str, &[&str])] = &[
        ("n", &["1"]),
        ("f", &["1.5", "2"]),
        ("t", &["null", "\"t\""]),
        ("xs", &["[]", "[1, 2]"]),
        ("q", Q),
        ("e", E),
        ("any", &["null", "1", "[]"]),
        ("call", &["pack(x) => x"]),
        ("b", B),
        ("qs", &["[]", "[{__record: \"Q\", a: 1}]"]),
    ];

    /// By its fields and by its keys, a value is one or it isn't.
    #[test]
    fn reading_the_fields_finds_what_walking_the_keys_does() {
        let mut rng = Rng(20_261_227);
        let mut lines = String::new();
        let mut asked = 0;
        for i in 0..3_000 {
            // Most have one thing wrong with them, or none.
            let odds = [4, 12, 40][i % 3];
            let (test, value) = match i % 4 {
                0 | 1 => (
                    "_cg_in_P(V, null)",
                    rng.map(&[("__record", "\"P\"")], P, odds),
                ),
                2 => {
                    let two: &[(&str, &[&str])] = &[("n", &["1"]), ("t", &["null", "\"t\""])];
                    let one: &[(&str, &[&str])] = &[("q", Q)];
                    let none: &[(&str, &[&str])] = &[];
                    let (variant, fields) =
                        [("\"two\"", two), ("\"one\"", one), ("\"none\"", none)][rng.below(3)];
                    let tags = [("__enum", "\"E\""), ("__variant", variant)];
                    ("_cg_in_E(V, null)", rng.map(&tags, fields, odds.min(12)))
                }
                _ => {
                    let fields: &[(&str, &[&str])] =
                        &[("value", &["\"t\""]), ("more", &["[]", "[\"t\"]"])];
                    (
                        "_cg_in_Box(V, [{k: \"text\"}])",
                        rng.map(&[("__record", "\"Box\"")], fields, odds.min(12)),
                    )
                }
            };
            lines.push_str(&format!("exhale {}\n", test.replace('V', &value)));
            asked += 1;
        }
        for other in ["null", "1", "\"P\"", "[]", "pack() => 1", "{}"] {
            for t in ["P", "E", "Box"] {
                lines.push_str(&format!("exhale _cg_in_{t}({other}, null)\n"));
                asked += 1;
            }
        }
        let (by_fields, by_keys) = (printed(true, &lines), printed(false, &lines));
        for ((line, a), b) in lines.lines().zip(by_fields.lines()).zip(by_keys.lines()) {
            assert_eq!(a, b, "by its fields {a}, by its keys {b}: {line}");
        }
        let right = by_fields.lines().filter(|l| *l == "true").count();
        assert_eq!(by_fields.lines().count(), asked);
        assert!(
            right > asked / 5 && right < asked * 4 / 5,
            "{right} of {asked}"
        );
    }

    /// Where the file has a `len` of its own at the top, no helper asks it.
    #[test]
    fn a_files_own_len_is_not_asked() {
        for (src, own) in [
            (
                "record P { len: Int }\nstick p = P { len: 1 }\nexhale p.len\n",
                false,
            ),
            (
                "record P { a: Int }\npull f(len: Int) -> Int { snuff len }\nexhale f(1)\n",
                false,
            ),
            (
                "record P { a: Int }\npull len(v: Any) -> Int { snuff 9 }\nexhale len(1)\n",
                true,
            ),
            ("record P { a: Int }\nstick len = 3\nexhale len\n", true),
        ] {
            let c = check_source(Kind::Cigar, &format!("strength medium\n{src}"), None);
            assert!(c.ok(), "{src}: {:?}", c.errors.first().map(|e| &e.message));
            let text = &c.source_as_cigscript_saw_it;
            let test = &text[text.find("pull _cg_in_P(").expect("the test of a `P`")..];
            let test = &test[..test.find("\n}\n").unwrap()];
            assert_eq!(!test.contains("len(v)"), own, "{src}{test}");
        }
    }
}
