// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! Where a list or a map is written to that nobody else has (decision 0004).
//!
//! A `List<Any>` may hold anything, so a write into one makes nothing false of
//! it. What it can make false is another name for the same list, which says
//! `List<Int>`: the list came from there, or was handed on and tested then. A
//! program that writes into one keeps every check for that reason.
//!
//! But a list made by the code that writes to it, and not given to anybody yet,
//! has no other name. That is what most scripts do:
//!
//! ```text
//! roll out = []
//! for line in lines { out.push(line.trim()) }
//! snuff out
//! ```
//!
//! [`alone`] finds those writes, by the tree alone: a name declared with a list
//! or a map written out, and used until then for nothing but reading it, writing
//! into it and giving it back. What is read below and not known to be harmless
//! gives the list away. The order of the text is the order things run in but for
//! loops, whose next turn comes after the end of this one, and for functions,
//! which run whenever they are called: one that writes is only taken where it is
//! handed to a call that doesn't keep it, which the checker knows ([`Alone`]).

use crate::types;
use cigscript::syntax::ast::*;
use std::collections::{HashMap, HashSet};

/// The writes into what nobody else has: where the written name stands, and
/// the function values (by where they start) that must not outlive the call
/// they are handed to.
pub type Alone = HashMap<usize, Vec<usize>>;

pub fn alone(ast: &Program, prog: &types::Program) -> Alone {
    let theirs = prog.interfaces.values().flat_map(|i| &i.methods);
    let mut walk = Walk {
        scopes: vec![Scope::default()],
        ends: vec![0],
        theirs: theirs.map(|m| m.name.as_str()).collect(),
        ..Walk::default()
    };
    walk.stmts(&ast.body);
    walk.leave();
    walk.alone
}

/// The methods of lists and maps that give nobody the list or map itself.
const READS: &[&str] = &[
    "all",
    "any",
    "chunks",
    "contains",
    "count",
    "each",
    "entries",
    "enumerate",
    "filter",
    "find",
    "first",
    "flatten",
    "get",
    "has",
    "index_of",
    "is_empty",
    "join",
    "keys",
    "last",
    "len",
    "map",
    "max",
    "merge",
    "min",
    "reduce",
    "repeat",
    "reverse",
    "slice",
    "sort",
    "sort_by",
    "sum",
    "unique",
    "values",
    "zip",
];

/// The methods that write, and give back what they wrote into.
const GIVES_ITSELF: &[&str] = &["push", "insert", "set", "extend"];

/// The functions that only look at what they are handed.
const LOOKS: &[&str] = &[
    "len",
    "str",
    "repr",
    "type_of",
    "_cg_fits",
    "_cg_why",
    "_cg_left_out",
    "_cg_show",
];

/// One name with a list or a map its declaration writes out.
struct Var {
    /// How many functions and loops it stands inside of.
    functions: usize,
    loops: usize,
    writes: Vec<Write>,
    /// Where others get it: in the text, and the outermost loop around that
    /// which the name stands outside of.
    given: Vec<(usize, Option<usize>)>,
    /// A function that may run at any time gives it away.
    lost: bool,
}

struct Write {
    /// Where the name stands.
    name: usize,
    /// The end of the statement: all of it is worked out before the write.
    done: usize,
    around: Option<usize>,
    /// The function values it is written in.
    within: Vec<usize>,
}

/// One block, or what a function's parameters or a loop's variable stand in.
#[derive(Default)]
struct Scope<'a> {
    /// What each name is; `None` for one that isn't followed.
    names: HashMap<&'a str, Option<Var>>,
    /// The names that functions written here read from around them. One that is
    /// declared further down is what they may read when they are called.
    read_early: HashSet<&'a str>,
}

#[derive(Default)]
struct Walk<'a> {
    scopes: Vec<Scope<'a>>,
    /// Where the loops around start.
    loops: Vec<usize>,
    /// Where the function values around start (`None`: a `pull`, or what runs
    /// when a burn is undone).
    functions: Vec<Option<usize>>,
    /// How many scopes there were when each of those began.
    outside: Vec<usize>,
    /// The methods the file's own interfaces have: one may be an `impl`'s,
    /// which gets the list.
    theirs: HashSet<&'a str>,
    /// Where the statement ends that is walked now, in each function around.
    ends: Vec<usize>,
    /// How many `try` with a `finally` are around, in this function.
    finally: Vec<usize>,
    alone: Alone,
}

impl<'a> Walk<'a> {
    fn block(&mut self, b: &'a Block) {
        self.scopes.push(Scope::default());
        self.stmts(&b.stmts);
        self.leave();
    }

    /// The innermost scope is over: what was written into where.
    fn leave(&mut self) {
        let Some(scope) = self.scopes.pop() else {
            return;
        };
        let vars = scope.names.into_values().flatten();
        for var in vars.filter(|v| !v.lost) {
            for w in var.writes {
                let before = |(at, around): &(usize, Option<usize>)| {
                    // A function value may run again after the call it is in.
                    *at < w.done || around.is_some() && *around == w.around
                };
                if !var.given.iter().any(before) {
                    self.alone.insert(w.name, w.within);
                }
            }
        }
    }

    fn name(&mut self, n: &'a str, var: Option<Var>) {
        if let Some(scope) = self.scopes.last_mut() {
            // One declared twice in one block isn't followed: cig refuses it, or
            // reads either.
            let var = var.filter(|_| !scope.names.contains_key(n));
            scope.names.insert(n, var);
        }
    }

    fn var(&mut self, n: &'a str) -> Option<&mut Var> {
        let has = |s: &Scope| s.names.contains_key(n);
        let at = self.scopes.iter().rposition(has);
        // Read by a function from around it: any block between the two can
        // bring the name yet.
        let own = self.outside.last().copied().unwrap_or(0);
        for s in &mut self.scopes[at.unwrap_or(0).min(own)..own] {
            s.read_early.insert(n);
        }
        self.scopes[at?].names.get_mut(n)?.as_mut()
    }

    /// What is worked out next is no statement of its own: the condition of an
    /// `if` or a loop, up to `end`.
    fn up_to(&mut self, end: usize) {
        if let Some(last) = self.ends.last_mut() {
            *last = end;
        }
    }

    /// Others get what `n` stands for, `at` this place.
    fn give(&mut self, n: &'a str, at: usize) {
        let functions = self.functions.len();
        let loops = self.loops.clone();
        if let Some(v) = self.var(n) {
            v.lost |= functions > v.functions;
            v.given.push((at, loops.get(v.loops).copied()));
        }
    }

    fn write(&mut self, n: &'a str, name: usize) {
        let functions = self.functions.clone();
        let (loops, ends) = (self.loops.clone(), self.ends.clone());
        let Some(v) = self.var(n) else { return };
        // Inside a function that isn't a value written where it is handed over
        // nothing says when the write runs.
        let Some(within) = functions[v.functions..].iter().copied().collect() else {
            return;
        };
        v.writes.push(Write {
            name,
            done: ends[v.functions],
            around: loops.get(v.loops).copied(),
            within,
        });
    }

    fn stmts(&mut self, stmts: &'a [Stmt]) {
        for s in stmts {
            // A function can be called ahead of where it is written.
            if let Stmt::Pull(f) = s {
                self.name(&f.name, None);
            }
        }
        for s in stmts {
            self.up_to(s.span().end);
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Declare { name, value, .. } => {
                // The lowering binds what a function gives back to test it.
                match &value.kind {
                    ExprKind::Ident(n) if name.starts_with("__cg_v") => self.gives_back(n, value),
                    _ => self.expr(value),
                }
                let early = self
                    .scopes
                    .last()
                    .is_some_and(|s| s.read_early.contains(name.as_str()));
                let followed = is_written_out(value) && !early;
                let var = followed.then(|| Var {
                    functions: self.functions.len(),
                    loops: self.loops.len(),
                    writes: Vec::new(),
                    given: Vec::new(),
                    lost: false,
                });
                self.name(name, var);
            }
            Stmt::Assign {
                target, value, op, ..
            } => {
                self.expr(value);
                match target {
                    AssignTarget::Var(n, _) => {
                        // From here on it is something else, or a new list
                        // made of the old one.
                        if *op == AssignOp::Set && !is_written_out(value) {
                            self.give(n, value.span.end);
                        }
                    }
                    AssignTarget::Index { object, index } => {
                        self.expr(index);
                        self.written(object);
                    }
                    AssignTarget::Member { object, .. } => self.written(object),
                }
            }
            Stmt::Pull(f) => {
                self.function(None, f.params.iter().map(String::as_str), |walk| {
                    walk.stmts(&f.body.stmts);
                });
            }
            Stmt::Snuff { value: Some(v), .. } => match &v.kind {
                ExprKind::Ident(n) => self.gives_back(n, v),
                _ => self.expr(v),
            },
            Stmt::Snuff { value: None, .. } => {}
            Stmt::Exhale { values, .. } => values.iter().for_each(|v| self.read(v)),
            Stmt::Cough { value, .. } => self.expr(value),
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (cond, body) in branches {
                    self.up_to(cond.span.end);
                    self.read(cond);
                    self.block(body);
                }
                otherwise.iter().for_each(|b| self.block(b));
            }
            Stmt::While { cond, body, span } => {
                self.loops.push(span.start);
                self.up_to(cond.span.end);
                self.read(cond);
                self.block(body);
                self.loops.pop();
            }
            Stmt::For {
                var,
                iter,
                body,
                span,
            } => {
                self.up_to(iter.span.end);
                self.read(iter);
                self.loops.push(span.start);
                self.scopes.push(Scope::default());
                self.name(var, None);
                self.block(body);
                self.leave();
                self.loops.pop();
            }
            Stmt::Try {
                body,
                catch_var,
                handler,
                finally,
                ..
            } => {
                let before = self.finally.len();
                self.finally
                    .extend(finally.as_ref().map(|_| self.functions.len()));
                self.block(body);
                self.scopes.push(Scope::default());
                if let Some(v) = catch_var {
                    self.name(v, None);
                }
                handler.iter().for_each(|b| self.block(b));
                self.leave();
                self.finally.truncate(before);
                finally.iter().for_each(|b| self.block(b));
            }
            Stmt::Burn {
                state,
                label,
                body,
                unburn,
                ..
            } => {
                label.iter().for_each(|l| self.read(l));
                self.scopes.push(Scope::default());
                if let Some(n) = state {
                    self.name(n, None);
                }
                self.block(body);
                if let Some(undo) = unburn {
                    // It runs when the burn is undone, whenever that is.
                    self.function(None, std::iter::empty(), |walk| walk.block(undo));
                }
                self.leave();
            }
            Stmt::Chain(c) => {
                c.steps.iter().for_each(|s| self.expr(s));
                self.name(&c.name, None);
            }
            Stmt::Pack(p) => {
                p.roots.iter().for_each(|e| self.expr(e));
                p.options.iter().for_each(|o| self.expr(&o.value));
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Expr(e) => match &e.kind {
                // What it gives back is dropped.
                ExprKind::Method {
                    receiver,
                    name,
                    args,
                    ..
                } if self.writes(name) => {
                    args.iter().for_each(|a| self.expr(a));
                    self.written(receiver);
                }
                _ => self.expr(e),
            },
        }
    }

    fn function(
        &mut self,
        value: Option<usize>,
        params: impl Iterator<Item = &'a str>,
        body: impl FnOnce(&mut Self),
    ) {
        self.functions.push(value);
        self.outside.push(self.scopes.len());
        self.ends.push(0);
        self.scopes.push(Scope::default());
        for p in params {
            self.name(p, None);
        }
        body(self);
        self.leave();
        self.ends.pop();
        self.outside.pop();
        self.functions.pop();
    }

    /// The function gives `n` back, and is over: nothing in it is written
    /// after that, but in a `finally`.
    fn gives_back(&mut self, n: &'a str, e: &'a Expr) {
        let inside = self.functions.len();
        let mine = self.var(n).is_some_and(|v| v.functions == inside);
        if !mine || self.finally.contains(&inside) {
            self.give(n, e.span.start);
        }
    }

    /// `e` is written into.
    fn written(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Ident(n) => self.write(n, e.span.start),
            _ => self.expr(e),
        }
    }

    /// Is `f` one of cig's functions, or one the lowering writes beside the
    /// file, that only looks at what it is handed?
    fn only_looks(&self, f: &str) -> bool {
        let theirs = || self.scopes.iter().any(|s| s.names.contains_key(f));
        LOOKS.contains(&f) && (f.starts_with("_cg_") || !theirs())
    }

    /// Is `name` a method of cig's that writes into the list or the map it is
    /// called on?
    fn writes(&self, name: &str) -> bool {
        crate::effects::MUTATORS.contains(&name) && !self.theirs.contains(name)
    }

    /// `e` is looked at, and nobody gets it.
    fn read(&mut self, e: &'a Expr) {
        if !matches!(e.kind, ExprKind::Ident(_)) {
            self.expr(e);
        }
    }

    /// Whoever asks for `e` gets it.
    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Null | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) => {}
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPiece::Expr(x) = p {
                        self.read(x);
                    }
                }
            }
            ExprKind::Ident(n) => self.give(n, e.span.start),
            ExprKind::List(items) => items.iter().for_each(|i| self.expr(i)),
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    if let MapKey::Dynamic(k) = k {
                        self.read(k);
                    }
                    self.expr(v);
                }
            }
            ExprKind::Unary { expr, .. } => self.read(expr),
            ExprKind::Binary { op, lhs, rhs } => match op {
                // One of the two itself.
                BinOp::And | BinOp::Or | BinOp::Coalesce => {
                    self.expr(lhs);
                    self.expr(rhs);
                }
                _ => {
                    self.read(lhs);
                    self.read(rhs);
                }
            },
            ExprKind::Call { callee, args } => {
                let looks = matches!(&callee.kind, ExprKind::Ident(f) if self.only_looks(f));
                self.expr(callee);
                for a in args {
                    match looks {
                        true => self.read(a),
                        false => self.expr(a),
                    }
                }
            }
            ExprKind::Method {
                receiver,
                name,
                args,
                ..
            } => {
                args.iter().for_each(|a| self.expr(a));
                let name = name.as_str();
                if self.writes(name) {
                    self.written(receiver);
                    if GIVES_ITSELF.contains(&name) {
                        self.expr(receiver);
                    }
                } else if READS.contains(&name) && !self.theirs.contains(name) {
                    self.read(receiver);
                } else {
                    self.expr(receiver);
                }
            }
            ExprKind::Member { object, .. } => self.read(object),
            ExprKind::Index { object, index } => {
                self.read(object);
                self.read(index);
            }
            ExprKind::Lambda { params, body } => {
                let at = Some(e.span.start);
                self.function(at, params.iter().map(String::as_str), |walk| match body {
                    LambdaBody::Expr(x) => {
                        walk.up_to(x.span.end);
                        walk.expr(x);
                    }
                    LambdaBody::Block(b) => walk.stmts(&b.stmts),
                });
            }
            ExprKind::Pipe { lhs, rhs } => {
                self.expr(lhs);
                self.expr(rhs);
            }
        }
    }
}

/// Is `e` a list or a map that is made here, and is nobody's yet?
fn is_written_out(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::List(_) | ExprKind::Map(_) => true,
        // `[null].repeat(n)`: a method of a list written out is cig's own.
        ExprKind::Method { receiver, name, .. } => {
            name == "repeat" && matches!(receiver.kind, ExprKind::List(_))
        }
        ExprKind::Call { callee, args } => {
            matches!(&callee.kind, ExprKind::Ident(f) if f == "_cg_check")
                && args.first().is_some_and(is_written_out)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of each write into `out` in `src`, in the order of the text: does nobody
    /// else have it, and in how many function values does it stand?
    fn writes(src: &str) -> Vec<Option<usize>> {
        let ast = cigscript::syntax::parse(src).unwrap_or_else(|e| panic!("{}\n{src}", e.message));
        let found = alone(&ast, &types::Program::default());
        let write = |(at, _): &(usize, &str)| {
            [".push(", "[", ".key ="]
                .iter()
                .any(|w| src[at + 3..].starts_with(w))
                && !src[at + 3..].starts_with("[0])")
        };
        let at = src.match_indices("out").filter(write);
        at.map(|(at, _)| found.get(&at).map(Vec::len)).collect()
    }

    #[test]
    fn what_only_its_maker_has() {
        for (src, want) in [
            ("roll out = []\nout.push(1)\n", vec![Some(0)]),
            ("roll out = {}\nout[\"a\"] = 1\nout.key = 2\n", vec![Some(0), Some(0)]),
            ("roll out = [null].repeat(3)\nfor i in 0..3 { out[i] = i }\n", vec![Some(0)]),
            // Looked at in every way that hands nobody the list itself.
            (
                "roll out = []\nfor i in 0..3 { if out.len() > 1 and out != [2] { exhale \"${out}\", out }; out.push(out.map(pack(x) => x)) }\n",
                vec![Some(0)],
            ),
            ("roll out = []\nout.push(str(out) + out.join(\",\"))\n", vec![Some(0)]),
            // Given back: the function is over.
            (
                "pull f(xs) { roll out = []; for x in xs { if x { snuff out }; out.push(x) }; snuff out }\n",
                vec![Some(0)],
            ),
            // Given to others afterwards.
            ("roll out = []\nout.push(1)\nf(out)\n", vec![Some(0)]),
            // Another list each turn.
            ("for i in 0..3 { roll out = []; out.push(i); f(out) }\n", vec![Some(0)]),
            // A new list in the same name.
            ("roll out = []\nout = [1]\nout.push(2)\n", vec![Some(0)]),
            // Written to by a function value: whoever it is handed to must not
            // keep it.
            ("roll out = []\neach(xs, pack(x) { out.push(x) })\n", vec![Some(1)]),
            ("roll out = []\nf(pack() { g(pack() { out.push(1) }) })\n", vec![Some(2)]),
            // A function has a list of this name of its own.
            (
                "pull f() { roll out = []; g(pack() { out.push(1) }) }\nroll out = []\nout.push(1)\n",
                vec![Some(1), Some(0)],
            ),
        ] {
            assert_eq!(writes(src), want, "{src}");
        }
    }

    #[test]
    fn what_somebody_else_has_by_then() {
        for src in [
            "roll out = xs\nout.push(1)\n",
            "roll out = []\nf(out)\nout.push(1)\n",
            "roll out = []\nstick b = out\nout.push(1)\n",
            "roll out = []\nroll b = [out]\nout.push(1)\n",
            "roll out = []\nroll b = {a: out}\nout.push(1)\n",
            "roll out = []\nm.a = out\nout.push(1)\n",
            "roll out = []\nout = xs\nout.push(1)\n",
            "roll out = []\nstick b = other ?? out\nout.push(1)\n",
            "roll out = []\nstick b = out.push(0)\nout.push(1)\n",
            "roll out = []\nout.push(f(out))\n",
            "roll out = []\nout >> f\nout.push(1)\n",
            "roll out = []\nout.theirs()\nout.push(1)\n",
            "roll out = []\ntry { cough out } ashtray e { out.push(1) }\n",
            // The next turn comes after the end of this one.
            "roll out = []\nfor i in 0..3 { out.push(i); f(out) }\n",
            "roll out = []\nwhile f(out) { out.push(1) }\n",
            // In a condition, ahead of the write in it.
            "roll out = []\nif a { g() } else if f(out) and out.push(1) == null { g() }\n",
            // A function that may run at any time gives it away, or writes.
            "roll out = []\npull f() { snuff out }\nout.push(1)\n",
            "roll out = []\nf()\nout.push(1)\npull f() { keep(out) }\n",
            "roll out = []\nf(pack() => out)\nout.push(1)\n",
            "roll out = []\npull f() { out.push(1) }\n",
            "roll out = []\nburn { g() } unburn { out.push(1) }\n",
            // One written above the name can read it all the same.
            "pull f() { keep(out) }\nroll out = []\nout.push(1)\n",
            "pull g() { pull f() { keep(out) }\nroll out = []\nf()\nout.push(1) }\n",
            // After the function gave it back.
            "pull f() { roll out = []; try { snuff out } finally { out.push(1) } }\n",
            // Others of the name.
            "pull f(out) { out.push(1) }\n",
            "for out in xs { out.push(1) }\n",
            "try { g() } ashtray out { out.push(1) }\n",
        ] {
            let found = writes(src);
            assert!(
                !found.is_empty() && found.iter().all(|w| w.is_none()),
                "{src}: {found:?}"
            );
        }
    }

    /// What a function is handed by, when the list is given away in the same
    /// call.
    #[test]
    fn a_function_that_writes_and_the_list_in_one_call() {
        let src = "roll out = []\neach(out, pack(x) { out.push(x) })\n";
        assert_eq!(writes(src), [None]);
        let src = "roll out = []\neach(pack(x) { out.push(x) }, out)\n";
        assert_eq!(writes(src), [None]);
    }

    #[test]
    fn a_method_of_the_files_own_gets_the_list() {
        let method = types::FnSig {
            name: "first".into(),
            ..Default::default()
        };
        let mut prog = types::Program::default();
        let firsts = types::InterfaceDecl {
            name: "Firsts".into(),
            methods: vec![method],
            defaults: Vec::new(),
            public: false,
            at: Default::default(),
        };
        prog.interfaces.insert("Firsts".into(), firsts);
        let src = "roll out = []\nout.first()\nout.push(1)\n";
        let ast = cigscript::syntax::parse(src).unwrap();
        assert!(alone(&ast, &prog).is_empty());
        assert_eq!(alone(&ast, &types::Program::default()).len(), 1);
    }
}
