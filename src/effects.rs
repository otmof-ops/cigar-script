// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! What a function writes that is not its own (#22 D2, S8).
//!
//! A `stick` is deeply immutable through its name, and a turn of a
//! `parallel` loop writes nothing from outside the loop. Both rules are
//! about writes, and a write can sit inside a function that is called:
//! `add(a)` changes `a` when `add` pushes to its parameter. This module
//! reads every function of a file once and says, for each:
//!
//! - which parameters it writes through (`xs.push(1)`, `p.x = 2`,
//!   `xs[0] = 1`, or handing the parameter on to a function that writes
//!   it);
//! - which names from outside it assigns or writes through;
//! - which parameters it gives a part of back (`snuff g[0]`), so that a
//!   write to the result is a write to the argument.
//!
//! It works on names, on cig's AST of the lowered text, and knows no types.
//! A method with the name of a list's or a map's writing method counts as a
//! write whatever it is called on, which errs towards a write. Two things
//! are not followed, and the language reference says so: a function value
//! handed in as an argument, and `x into y` inside a function, which adds
//! to a list, sends on a channel or writes a file by `y`'s type.

use cigscript::syntax::ast::*;
use std::collections::{HashMap, HashSet};

/// The methods of a list and of a map that write the value they are called
/// on. cig's `sort`, `reverse` and `unique` give a new list.
pub const MUTATORS: &[&str] = &[
    "push", "pop", "insert", "remove", "set", "delete", "clear", "extend", "inc",
];

/// What one function writes, and what it gives back.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Effects {
    /// By position: the parameters it writes through.
    pub params: Vec<bool>,
    /// By position: the parameters it gives a part of back.
    pub returns: Vec<bool>,
    /// The names from outside the function that it assigns or writes through.
    pub outer: HashSet<String>,
}

/// Every function of a file: each `pull` at any depth, each
/// `stick f = pack(...)`, and each method of an `impl` under the name the
/// lowering gives it.
///
/// Two functions can have one name (one inside another, or two inside two
/// others), and a variable can have a function's. So each `pull` is kept by
/// where it starts, for whoever knows which function a name means where it
/// stands. By the name alone the answer is everything any function of that
/// name does: what is right for a name that can mean more than one of them.
#[derive(Default)]
pub struct Table {
    names: HashMap<String, Effects>,
    pulls: HashMap<usize, Effects>,
    packs: HashMap<String, Effects>,
}

impl Table {
    /// What every function called `name` does, taken together.
    pub fn get(&self, name: &str) -> Option<&Effects> {
        self.names.get(name)
    }

    /// What the `pull` that starts at `start` does.
    pub fn pull(&self, start: usize) -> Option<&Effects> {
        self.pulls.get(&start)
    }

    /// What the function values bound to `name` (`stick name = pack(...)`)
    /// do, taken together. A parameter that holds a function has none.
    pub fn pack(&self, name: &str) -> Option<&Effects> {
        self.packs.get(name)
    }
}

/// Where a function is written.
#[derive(Clone, Copy)]
enum Place {
    Pull(usize),
    Pack,
}

/// What a write through an expression reaches.
#[derive(Clone, Debug, PartialEq)]
enum Root {
    Param(usize),
    Outer(String),
}

/// A call inside a function: who is called, and what each argument reaches.
/// A method call's receiver is its first argument.
struct Call {
    callee: String,
    method: bool,
    args: Vec<Option<Root>>,
}

struct Walk<'a> {
    params: &'a [String],
    /// Every name the function declares, anywhere in it.
    locals: HashSet<String>,
    /// A name of the function's own that stands for a parameter or for a
    /// name from outside (`roll row = grid[0]`, `for row in grid`).
    alias: HashMap<String, Root>,
    fx: Effects,
    calls: Vec<Call>,
    /// Inside a function value written in the function: its `snuff` is not
    /// the function's.
    packs: usize,
}

fn path_root(e: &Expr) -> Option<&String> {
    match &e.kind {
        ExprKind::Ident(n) => Some(n),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => path_root(object),
        _ => None,
    }
}

/// The names `ss` declares at any depth, the parameters of the function
/// values written in them included.
fn declared(ss: &[Stmt], out: &mut HashSet<String>) {
    for s in ss {
        match s {
            Stmt::Declare { name, value, .. } => {
                out.insert(name.clone());
                declared_in(value, out);
            }
            Stmt::Assign { value, .. } => declared_in(value, out),
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (c, b) in branches {
                    declared_in(c, out);
                    declared(&b.stmts, out);
                }
                if let Some(b) = otherwise {
                    declared(&b.stmts, out);
                }
            }
            Stmt::While { body, .. } => declared(&body.stmts, out),
            Stmt::For {
                var, iter, body, ..
            } => {
                out.insert(var.clone());
                declared_in(iter, out);
                declared(&body.stmts, out);
            }
            Stmt::Try {
                body,
                catch_var,
                handler,
                finally,
                ..
            } => {
                declared(&body.stmts, out);
                out.extend(catch_var.iter().cloned());
                for b in handler.iter().chain(finally.iter()) {
                    declared(&b.stmts, out);
                }
            }
            Stmt::Burn {
                state,
                body,
                unburn,
                ..
            } => {
                out.extend(state.iter().cloned());
                declared(&body.stmts, out);
                if let Some(u) = unburn {
                    declared(&u.stmts, out);
                }
            }
            Stmt::Snuff { value: Some(v), .. } | Stmt::Cough { value: v, .. } | Stmt::Expr(v) => {
                declared_in(v, out)
            }
            Stmt::Exhale { values, .. } => values.iter().for_each(|v| declared_in(v, out)),
            _ => {}
        }
    }
}

fn declared_in(e: &Expr, out: &mut HashSet<String>) {
    match &e.kind {
        ExprKind::Lambda { params, body } => {
            out.extend(params.iter().cloned());
            match body {
                LambdaBody::Expr(x) => declared_in(x, out),
                LambdaBody::Block(b) => declared(&b.stmts, out),
            }
        }
        ExprKind::Method { receiver, args, .. } => {
            declared_in(receiver, out);
            args.iter().for_each(|a| declared_in(a, out));
        }
        ExprKind::Call { callee, args } => {
            declared_in(callee, out);
            args.iter().for_each(|a| declared_in(a, out));
        }
        ExprKind::List(items) => items.iter().for_each(|a| declared_in(a, out)),
        ExprKind::Map(entries) => entries.iter().for_each(|(_, v)| declared_in(v, out)),
        ExprKind::Unary { expr, .. } => declared_in(expr, out),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Pipe { lhs, rhs } => {
            declared_in(lhs, out);
            declared_in(rhs, out);
        }
        ExprKind::Member { object, .. } => declared_in(object, out),
        ExprKind::Index { object, index } => {
            declared_in(object, out);
            declared_in(index, out);
        }
        _ => {}
    }
}

impl Walk<'_> {
    /// What a name stands for: a parameter, a name from outside, or the
    /// function's own value (`None`).
    fn name(&self, n: &str) -> Option<Root> {
        if let Some(r) = self.alias.get(n) {
            return Some(r.clone());
        }
        if self.locals.contains(n) {
            return None;
        }
        if let Some(i) = self.params.iter().position(|p| p == n) {
            return Some(Root::Param(i));
        }
        Some(Root::Outer(n.to_string()))
    }

    fn root(&self, e: &Expr) -> Option<Root> {
        self.name(path_root(e)?)
    }

    fn wrote(&mut self, r: Option<Root>) {
        match r {
            Some(Root::Param(i)) => self.fx.params[i] = true,
            Some(Root::Outer(n)) => {
                self.fx.outer.insert(n);
            }
            None => {}
        }
    }

    /// `name` now stands for what `value` reaches, or for a value of its own.
    fn point(&mut self, name: &str, value: &Expr) {
        match self.root(value) {
            Some(r) => {
                self.alias.insert(name.to_string(), r);
            }
            None => {
                self.alias.remove(name);
            }
        }
    }

    fn stmts(&mut self, ss: &[Stmt]) {
        for s in ss {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Declare { name, value, .. } => {
                self.expr(value);
                self.point(name, value);
            }
            Stmt::Assign { target, value, .. } => {
                self.expr(value);
                match target {
                    AssignTarget::Var(n, _) if self.locals.contains(n) => self.point(n, value),
                    AssignTarget::Var(n, _) if self.params.contains(n) => {}
                    AssignTarget::Var(n, _) => {
                        self.fx.outer.insert(n.clone());
                    }
                    AssignTarget::Index { object, index } => {
                        self.expr(object);
                        self.expr(index);
                        let r = self.root(object);
                        self.wrote(r);
                    }
                    AssignTarget::Member { object, .. } => {
                        self.expr(object);
                        let r = self.root(object);
                        self.wrote(r);
                    }
                }
            }
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (c, b) in branches {
                    self.expr(c);
                    self.stmts(&b.stmts);
                }
                if let Some(b) = otherwise {
                    self.stmts(&b.stmts);
                }
            }
            Stmt::While { cond, body, .. } => {
                self.expr(cond);
                self.stmts(&body.stmts);
            }
            Stmt::For {
                var, iter, body, ..
            } => {
                self.expr(iter);
                // Each item is a part of what is looped over.
                self.point(var, iter);
                self.stmts(&body.stmts);
            }
            Stmt::Try {
                body,
                handler,
                finally,
                ..
            } => {
                self.stmts(&body.stmts);
                for b in handler.iter().chain(finally.iter()) {
                    self.stmts(&b.stmts);
                }
            }
            Stmt::Burn {
                label,
                body,
                unburn,
                ..
            } => {
                if let Some(l) = label {
                    self.expr(l);
                }
                self.stmts(&body.stmts);
                if let Some(u) = unburn {
                    self.stmts(&u.stmts);
                }
            }
            Stmt::Snuff { value: Some(v), .. } => {
                self.expr(v);
                if self.packs == 0 {
                    if let Some(Root::Param(i)) = self.root(v) {
                        self.fx.returns[i] = true;
                    }
                }
            }
            Stmt::Cough { value, .. } | Stmt::Expr(value) => self.expr(value),
            Stmt::Exhale { values, .. } => values.iter().for_each(|v| self.expr(v)),
            Stmt::Chain(c) => c.steps.iter().for_each(|e| self.expr(e)),
            Stmt::Pack(p) => p.roots.iter().for_each(|e| self.expr(e)),
            // A function written inside is called by its name.
            _ => {}
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Method {
                receiver,
                name,
                args,
                ..
            } => {
                let recv = self.root(receiver);
                if MUTATORS.contains(&name.as_str()) {
                    self.wrote(recv.clone());
                }
                let mut reached = vec![recv];
                reached.extend(args.iter().map(|a| self.root(a)));
                self.calls.push(Call {
                    callee: name.clone(),
                    method: true,
                    args: reached,
                });
                self.expr(receiver);
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Call { callee, args } => {
                if let ExprKind::Ident(f) = &callee.kind {
                    let reached = args.iter().map(|a| self.root(a)).collect();
                    self.calls.push(Call {
                        callee: f.clone(),
                        method: false,
                        args: reached,
                    });
                } else {
                    self.expr(callee);
                }
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Lambda { body, .. } => {
                // A function value written here: what it writes when it is
                // called is counted as the function's.
                self.packs += 1;
                match body {
                    LambdaBody::Expr(x) => self.expr(x),
                    LambdaBody::Block(b) => self.stmts(&b.stmts),
                }
                self.packs -= 1;
            }
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPiece::Expr(x) = p {
                        self.expr(x);
                    }
                }
            }
            ExprKind::List(items) => items.iter().for_each(|a| self.expr(a)),
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    if let MapKey::Dynamic(x) = k {
                        self.expr(x);
                    }
                    self.expr(v);
                }
            }
            ExprKind::Unary { expr, .. } => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } | ExprKind::Pipe { lhs, rhs } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Member { object, .. } => self.expr(object),
            ExprKind::Index { object, index } => {
                self.expr(object);
                self.expr(index);
            }
            _ => {}
        }
    }
}

/// One function as it was read: what it does itself, whom it calls, and
/// how its own names are told from the ones outside.
struct Read {
    params: Vec<String>,
    locals: HashSet<String>,
    fx: Effects,
    calls: Vec<Call>,
}

/// A function's body: the statements of a `pull` or of a `pack` with a
/// block, or the expression of a `pack`.
enum Body<'a> {
    Expr(&'a Expr),
    Stmts(&'a [Stmt]),
}

fn read(params: &[String], body: Body) -> Read {
    let mut locals = HashSet::new();
    match &body {
        Body::Expr(x) => declared_in(x, &mut locals),
        Body::Stmts(ss) => declared(ss, &mut locals),
    }
    let mut w = Walk {
        params,
        locals,
        alias: HashMap::new(),
        fx: Effects {
            params: vec![false; params.len()],
            returns: vec![false; params.len()],
            outer: HashSet::new(),
        },
        calls: Vec::new(),
        packs: 0,
    };
    match body {
        Body::Expr(x) => {
            w.expr(x);
            // A function value's expression is what it gives back.
            if let Some(Root::Param(i)) = w.root(x) {
                w.fx.returns[i] = true;
            }
        }
        Body::Stmts(ss) => w.stmts(ss),
    }
    Read {
        params: params.to_vec(),
        locals: w.locals,
        fx: w.fx,
        calls: w.calls,
    }
}

/// Every function under `ss`, at any depth.
fn functions(ss: &[Stmt], out: &mut Vec<(String, Place, Read)>) {
    for s in ss {
        match s {
            Stmt::Pull(f) => {
                let params: Vec<String> = f.params.iter().cloned().collect();
                out.push((
                    f.name.clone(),
                    Place::Pull(f.span.start),
                    read(&params, Body::Stmts(&f.body.stmts)),
                ));
                functions(&f.body.stmts, out);
            }
            Stmt::Declare { name, value, .. } => {
                if let ExprKind::Lambda { params, body } = &value.kind {
                    let params: Vec<String> = params.iter().cloned().collect();
                    let body = match body {
                        LambdaBody::Expr(x) => Body::Expr(x),
                        LambdaBody::Block(b) => Body::Stmts(&b.stmts),
                    };
                    out.push((name.clone(), Place::Pack, read(&params, body)));
                }
            }
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (_, b) in branches {
                    functions(&b.stmts, out);
                }
                if let Some(b) = otherwise {
                    functions(&b.stmts, out);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => functions(&body.stmts, out),
            Stmt::Try {
                body,
                handler,
                finally,
                ..
            } => {
                functions(&body.stmts, out);
                for b in handler.iter().chain(finally.iter()) {
                    functions(&b.stmts, out);
                }
            }
            Stmt::Burn { body, unburn, .. } => {
                functions(&body.stmts, out);
                if let Some(u) = unburn {
                    functions(&u.stmts, out);
                }
            }
            _ => {}
        }
    }
}

/// The functions a call may reach: the one of that name, or for a method
/// every `impl`'s method of that name.
pub fn targets<'t>(table: &'t Table, callee: &str, method: bool) -> Vec<&'t Effects> {
    if !method {
        return table.get(callee).into_iter().collect();
    }
    let tail = format!("_{callee}");
    table
        .names
        .iter()
        .filter(|(k, _)| k.starts_with("_cg_impl_") && k.ends_with(&tail))
        .map(|(_, v)| v)
        .collect()
}

/// What every function of the file writes, with what the functions it calls
/// write through what it hands them.
pub fn summarize(ast: &Program) -> Table {
    let mut fns = Vec::new();
    functions(&ast.body, &mut fns);
    let mut table = Table::default();
    // Each function's own, and under its name everything any function of
    // that name does.
    let mut own: Vec<Effects> = fns.iter().map(|(_, _, r)| r.fx.clone()).collect();
    for (name, _, r) in &fns {
        join(table.names.entry(name.clone()).or_default(), &r.fx);
    }
    // A function writes what the functions it calls write: until nothing
    // more is found.
    loop {
        let mut changed = false;
        for (at, (name, _, r)) in fns.iter().enumerate() {
            let mut add = Effects::default();
            add.params.resize(r.params.len(), false);
            let wrote = |root: &Option<Root>, add: &mut Effects| match root {
                Some(Root::Param(i)) => add.params[*i] = true,
                Some(Root::Outer(n)) => {
                    add.outer.insert(n.clone());
                }
                None => {}
            };
            for c in &r.calls {
                for t in targets(&table, &c.callee, c.method) {
                    for (i, w) in t.params.iter().enumerate() {
                        if *w {
                            if let Some(root) = c.args.get(i) {
                                wrote(root, &mut add);
                            }
                        }
                    }
                    for n in &t.outer {
                        // A name of this function's own that a function
                        // written inside it writes is not from outside.
                        if r.locals.contains(n) {
                            continue;
                        }
                        match r.params.iter().position(|p| p == n) {
                            Some(i) => add.params[i] = true,
                            None => {
                                add.outer.insert(n.clone());
                            }
                        }
                    }
                }
            }
            let e = &mut own[at];
            for (i, w) in add.params.iter().enumerate() {
                if *w && !e.params[i] {
                    e.params[i] = true;
                    changed = true;
                }
            }
            for n in add.outer {
                changed |= e.outer.insert(n);
            }
            let all = table
                .names
                .get_mut(name)
                .expect("every function has an entry");
            join(all, &own[at]);
        }
        if !changed {
            break;
        }
    }
    for ((name, place, _), fx) in fns.iter().zip(own) {
        match place {
            Place::Pull(start) => {
                table.pulls.insert(*start, fx);
            }
            Place::Pack => join(table.packs.entry(name.clone()).or_default(), &fx),
        }
    }
    table
}

/// `all` does what it did and what `one` does.
fn join(all: &mut Effects, one: &Effects) {
    if all.params.len() < one.params.len() {
        all.params.resize(one.params.len(), false);
        all.returns.resize(one.returns.len(), false);
    }
    for (i, w) in one.params.iter().enumerate() {
        all.params[i] |= *w;
        all.returns[i] |= one.returns.get(i) == Some(&true);
    }
    all.outer.extend(one.outer.iter().cloned());
}
