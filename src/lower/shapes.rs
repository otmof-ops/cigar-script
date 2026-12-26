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
//!   variant the enum has, and what that variant carries. The fields are
//!   read by walking the map's keys: a map answers `v.has(...)` itself when
//!   it holds a function of that name.
//!   A part that is itself a record or an enum, an optional one or a list
//!   of them is tested by that type's function (`_cg_each` for the list).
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

/// A test that the value named `x` is a `t`, inside the declaration of a
/// type with the parameters `params` (their arguments are in `a`). `None`:
/// nothing at run time tells. A record, an enum, an optional one and a list
/// of them are tested by the type's own function, with no descriptor read
/// on the way.
fn part_test(prog: &Program, t: &Ty, params: &[String]) -> Option<String> {
    if let Some(q) = super::quick_test("x", t) {
        return Some(format!("({q})"));
    }
    if let Some((f, a)) = whole_of(prog, t, params) {
        return Some(format!("{f}(x, {a})"));
    }
    match t {
        Ty::Opt(inner) => {
            if let Some((f, a)) = whole_of(prog, inner, params) {
                return Some(format!("(type_of(x) == \"null\" or {f}(x, {a}))"));
            }
        }
        Ty::List(inner) | Ty::ListView(inner) => {
            if let Some((f, a)) = whole_of(prog, inner, params) {
                return Some(format!("_cg_each(x, {f}, {a})"));
            }
        }
        _ => {}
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

/// The functions and tables of every record and enum of `prog`.
pub fn shapes(prog: &Program) -> String {
    let mut out = String::new();
    let (mut records, mut enums) = (String::new(), String::new());
    let (mut rdescs, mut edescs) = (Vec::new(), Vec::new());
    for (name, r) in &prog.records {
        let tag = format!(
            "; if f == \"__record\" {{ if x != \"{name}\" {{ snuff false }}; tagged = true }}"
        );
        out.push_str(&format!(
            "pull _cg_in_{name}(v, a) {{\n  if type_of(v) != \"map\" {{ snuff false }}\n  roll n = 0\n  roll tagged = false\n{}  snuff tagged and n == {}\n}}\n",
            field_walk(prog, &r.fields, &r.generics, &tag, &["__record"]),
            r.fields.len()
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
            if v.fields.is_empty() {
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
        out.push_str(&format!(
            "pull _cg_in_{name}(v, a) {{\n  if type_of(v) != \"map\" {{ snuff false }}\n  roll count = 0\n  roll tags = 0\n  roll tag = null\n  for f in v {{\n    count += 1\n    if f == \"__enum\" {{ if v[f] != \"{name}\" {{ snuff false }}; tags += 1 }}\n    if f == \"__variant\" {{ tag = v[f]; tags += 1 }}\n  }}\n  if tags != 2 {{ snuff false }}\n{arms}  snuff false\n}}\n"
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
