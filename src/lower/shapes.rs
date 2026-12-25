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

use super::ty;
use crate::types::{Program, Ty};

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
