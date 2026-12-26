// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! What a program holds once, whichever of its files asked for it (#68).
//!
//! An `impl` is the whole program's: a bounded function in a module is
//! called with a type of the file that uses the module, and finds that
//! file's `impl`. So the things that answer "which `impl` has this value"
//! are written where the whole program is known, after every file and every
//! module of it has been lowered, and not with any one file:
//!
//! - **The dispatchers**, `_cg_dispatch_Iface_method(self, ...)`: one for
//!   each method of each interface of the program, over every `impl` of it
//!   in the program. A file that is the whole program picks by the value
//!   beside the statement, with its own `impl`s, as before. A module does
//!   the same with the `impl`s it knows, and goes on to the program's
//!   dispatcher for the ones it cannot know.
//! - **The table of `impl` functions**, `_cg_impls`. A module's body is the
//!   body of a function (`_cg_mod_...`), so the functions of the `impl`s it
//!   writes are inside it. The module puts them in the table where each
//!   `impl` stands, and the program has a function of each one's name that calls
//!   what the table holds, so a call by that name works from any file. In
//!   the module itself the name is the function. Before the module's body
//!   has run that far the table holds, under each name, a function that
//!   says so (`E1305`).
//! - **The helpers** the prelude's interfaces, `derive`, sets and keyed
//!   maps are lowered to ([`SHARED`], and the built-in types' impls):
//!   two files that need one share it.

use super::{derive, impl_fn_name, impls, keyed, standard, Module};
use crate::types::{ImplDecl, InterfaceDecl, Program};
use std::collections::{BTreeMap, BTreeSet};

/// The table of the functions of the modules' `impl`s, by name.
pub const TABLE: &str = "_cg_impls";

/// The helpers a program holds once, by the name a file asks for each with
/// ([`Program::shared`]).
pub const SHARED: [(&str, &str); 6] = [
    ("keyed", keyed::KEYED),
    ("copy", derive::COPY_VALUE),
    derive::FIELD_HELPERS[0],
    derive::FIELD_HELPERS[1],
    derive::FIELD_HELPERS[2],
    derive::FIELD_HELPERS[3],
];

/// The whole program, as the file being lowered knows it: itself and every
/// module lowered so far.
pub(super) struct Whole {
    interfaces: BTreeMap<String, InterfaceDecl>,
    impls: Vec<ImplDecl>,
    standard: BTreeSet<String>,
    shared: BTreeSet<String>,
    /// The functions of the modules' `impl`s that stand inside a module:
    /// the name, the parameters, and the module.
    far: Vec<(String, Vec<String>, String)>,
}

/// The modules `prog`'s file reaches: the ones it uses, the ones those use,
/// and so on. For the file that is the program that is every module; a
/// module does not reach the ones lowered beside it for another file.
pub(super) fn reached<'m>(
    prog: &Program,
    modules: &'m BTreeMap<String, Module>,
) -> BTreeMap<&'m String, &'m Module> {
    let mut out = BTreeMap::new();
    let mut next: Vec<&String> = prog.uses.iter().collect();
    while let Some(name) = next.pop() {
        if let Some((key, m)) = modules.get_key_value(name) {
            if out.insert(key, m).is_none() {
                next.extend(m.program.uses.iter());
            }
        }
    }
    out
}

impl Whole {
    pub(super) fn of(prog: &Program, modules: &BTreeMap<String, Module>) -> Whole {
        let modules = reached(prog, modules);
        let mut w = Whole {
            interfaces: prog.interfaces.clone(),
            impls: Vec::new(),
            standard: prog.standard.clone(),
            shared: prog.shared.clone(),
            far: Vec::new(),
        };
        let mut seen = BTreeSet::new();
        let mut far = BTreeSet::new();
        let programs = std::iter::once(prog).chain(modules.values().map(|m| &m.program));
        for p in programs {
            for im in &p.impls {
                if seen.insert((im.interface.clone(), im.for_ty.to_string())) {
                    w.impls.push(im.clone());
                }
            }
        }
        for m in modules.values() {
            let p = &m.program;
            for (n, i) in &p.interfaces {
                w.interfaces.entry(n.clone()).or_insert_with(|| i.clone());
            }
            w.standard.extend(p.standard.iter().cloned());
            w.shared.extend(p.shared.iter().cloned());
            for (name, params) in &p.impl_fns {
                if far.insert(name.clone()) {
                    w.far.push((name.clone(), params.clone(), m.name.clone()));
                }
            }
        }
        w
    }

    /// Does the program keep a table of `impl` functions: a module of it
    /// writes an `impl`, or the file being lowered is a module that does.
    fn has_table(&self, prog: &Program) -> bool {
        !self.far.is_empty() || (prog.module && !prog.impl_fns.is_empty())
    }

    /// What goes in front of the first line of the file that is the
    /// program: the table, before anything runs. A module puts its `impl`s'
    /// functions in it where each `impl` stands (`L::close_impl`).
    pub(super) fn head(&self, prog: &Program) -> Option<String> {
        (!prog.module && !self.far.is_empty())
            .then(|| format!("roll {TABLE} = _cg_impls_start(); "))
    }

    /// The program's part of the lowered text. A module's is read by the
    /// check of the module alone and goes no further: the program that uses
    /// the module writes its own.
    pub(super) fn text(&self, prog: &Program) -> String {
        let mut out = standard::functions(&self.standard);
        for (name, text) in SHARED {
            if self.shared.contains(name) {
                out.push_str(text);
            }
        }
        out.push_str(&dispatchers(&self.interfaces, &self.impls));
        if self.has_table(prog) {
            if prog.module {
                // The module alone: its own table, for its own check.
                out.push_str(&format!("roll {TABLE} = {{}}\n"));
            }
            out.push_str(&format!(
                "pull _cg_impl_put(m) {{ for k in m {{ {TABLE}[k] = m[k] }}; snuff null }}\n"
            ));
            // Until a module's body has run as far as an `impl`, each of
            // the `impl`'s functions in the table is one that says so
            // (`E1305`): a method of a module's `impl` is there once the
            // `use` has run, as the module's functions are.
            let mut early = String::new();
            for (name, params, module) in &self.far {
                // A module names its own functions itself.
                if prog.module && prog.impl_fns.iter().any(|f| f.0 == *name) {
                    continue;
                }
                let ps = params.join(", ");
                out.push_str(&format!(
                    "pull {name}({ps}) {{ snuff {TABLE}.{name}({ps}) }}\n"
                ));
                if !early.is_empty() {
                    early.push_str(", ");
                }
                early.push_str(&format!(
                    "{name}: pack({ps}) => _cg_impl_early(\"{module}\")"
                ));
            }
            out.push_str(&format!(
                "pull _cg_impl_early(m) {{ cough {{code: \"E1305\", message: \"E1305 an `impl` of module `\" + m + \"` is called before the module has run as far as the `impl`\"}} }}\n\
                 pull _cg_impls_start() {{ snuff {{{early}}} }}\n"
            ));
        }
        out
    }
}

/// `pull _cg_dispatch_Iface_m(self, ...)`, for a receiver whose type the
/// checker could not tell: picks the implementation by the value's tag, or
/// by its kind for text, numbers and lists, and otherwise calls the method
/// the value has itself.
fn dispatchers(interfaces: &BTreeMap<String, InterfaceDecl>, all: &[ImplDecl]) -> String {
    let mut out = String::new();
    for (iname, iface) in interfaces {
        // A method with no `self` (`Default.default`) is called on a
        // type, never picked by a value.
        for m in iface
            .methods
            .iter()
            .filter(|m| m.params.first().is_some_and(|p| p.name == "self"))
        {
            let params: Vec<String> = m
                .params
                .iter()
                .filter(|p| p.name != "self")
                .map(|p| p.name.clone())
                .collect();
            let args = if params.is_empty() {
                String::new()
            } else {
                format!(", {}", params.join(", "))
            };
            let mut body = String::new();
            // Only the impls that define the method (one that does not
            // is E1311, reported by the checker).
            for imp in all
                .iter()
                .filter(|i| i.interface == *iname && i.methods.iter().any(|x| x.name == m.name))
            {
                let f = impl_fn_name(iname, &imp.for_ty, &m.name);
                let test = impls::impl_test(&imp.for_ty, "self");
                body.push_str(&format!("  if {test} {{ snuff {f}(self{args}) }}\n"));
            }
            let plain = params.join(", ");
            out.push_str(&format!(
                "pull _cg_dispatch_{iname}_{}(self{args}) {{\n{body}  snuff self.{}({plain})\n}}\n",
                m.name, m.name
            ));
        }
    }
    out
}
