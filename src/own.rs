// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! Ownership at full (#12): `owned`, `borrow` and `move`, checked statically
//! and per block, on cig's AST of the lowered text.
//!
//! - A name given to an `owned` parameter, or to `move`, is gone: using it
//!   again in that block is `E1501`, naming where it went.
//! - A `borrow` parameter is the caller's: returning it, storing it (into a
//!   list, a map or a field) or giving it away (to `owned`, to `move`) is
//!   `E1502`.
//!
//! A binding moves too (#22 S5): `stick alias = data` gives `data` away when
//! it is a list, a map, a record or a channel, and so does storing it in a
//! list, a map or a field, or sending it.
//!
//! A function value (`pack`) that reads a name borrows it; giving the name
//! away while the function is still used afterwards is `E1503` (S6). One
//! that is stored or sent, or written `move pack`, owns what it captures.
//!
//! A name given away on some paths is gone after they join, as in Rust
//! (S7): using it is `E1503`, naming the branch. A path that ends in `snuff`
//! or `cough` does not join; one that ends in `break` joins after the loop.
//!
//! A name bound to a part of a value (`roll row = grid[0]`, the name of a
//! `for` over it, what a function gives back of its argument) is not a
//! second owner: the part cannot be stored or given away (`E1502`, with
//! `.copy()`), and the value cannot be given away while the part is still
//! used (`E1503`). The type checker says which bindings hold such a part.
//!
//! A function reads the names declared outside it and cannot give them
//! away (`E1502`); giving one away while the function is called later is
//! `E1503`, as for a function value. A parameter with no mode is lent, and
//! cannot be given away either.
//!
//! Ownership is erased when the program runs: `move x` is `x`.
//!
//! At medium, [`boundary`] checks where a medium file calls a full one (#22
//! D3): a medium caller's value is lent, so it keeps it after the call,
//! unless the full function takes the parameter `owned`. Then the call
//! writes `move x` (and `x` is gone after it, as at full) or `x.copy()`;
//! a bare name is `E1502`. Nothing else at medium moves.

use crate::types::{self, Mode, Ty};
use cigscript::diagnostics::{Diagnostic, Kind};
use cigscript::syntax::ast::*;
use cigscript::syntax::span::Span;
use std::collections::{HashMap, HashSet};

/// Check every function and the top level.
pub fn check(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
    parts: &HashMap<usize, String>,
) -> Vec<Diagnostic> {
    walk(ast, prog, original, false, parts)
}

/// Does a medium file need [`boundary`]: does it call a module function
/// that takes a parameter `owned` (only a full module can), or write `move`?
pub fn crosses(prog: &types::Program) -> bool {
    !prog.moves.is_empty()
        || prog
            .module_fns
            .values()
            .any(|s| s.params.iter().any(|p| p.mode == Mode::Owned))
}

/// A medium file's calls into full functions (#22 D3 (ii)). The value is
/// lent: the caller keeps it, unless the parameter is `owned`, where the
/// call gives it with `move` (gone afterwards, `E1501`) or gives a copy
/// with `.copy()`. A bare non-copy name there is `E1502`. A `move` written
/// anywhere else in a medium file is `E1101`.
pub fn boundary(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
) -> Vec<Diagnostic> {
    walk(ast, prog, original, true, &HashMap::new())
}

fn walk(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
    medium: bool,
    parts: &HashMap<usize, String>,
) -> Vec<Diagnostic> {
    let mut modes: HashMap<String, Vec<Mode>> = HashMap::new();
    let mut params: HashMap<String, Vec<Option<Ty>>> = HashMap::new();
    for s in prog.fns.values() {
        modes.insert(s.name.clone(), s.params.iter().map(|p| p.mode).collect());
        params.insert(
            s.name.clone(),
            s.params.iter().map(|p| p.ty.clone()).collect(),
        );
    }
    // A module's functions, as this file calls them: `plan.take` and, for a
    // name brought in with braces, `take`.
    for (k, s) in &prog.module_fns {
        modes.insert(k.clone(), s.params.iter().map(|p| p.mode).collect());
        params.insert(k.clone(), s.params.iter().map(|p| p.ty.clone()).collect());
    }
    let mut rets: HashMap<String, Option<Ty>> = HashMap::new();
    for s in prog.fns.values() {
        rets.insert(s.name.clone(), s.ret.clone());
    }
    for (k, s) in &prog.module_fns {
        rets.insert(k.clone(), s.ret.clone());
    }
    let mut o = Own {
        prog,
        medium,
        lent_ok: HashSet::new(),
        params,
        called: 0,
        modes,
        rets,
        original,
        diags: Vec::new(),
        reported: HashSet::new(),
        borrowed: HashSet::new(),
        lambdas: 0,
        heavy: HashSet::new(),
        closures: HashMap::new(),
        loops: Vec::new(),
        inside: None,
        vars: {
            let mut v = HashSet::new();
            declared_names(&ast.body, &mut v);
            v
        },
        effects: crate::effects::summarize(ast),
        lists: {
            let mut v = HashSet::new();
            list_names(&ast.body, prog, &mut v);
            for s in prog.fns.values() {
                for p in &s.params {
                    if p.ty.as_ref().is_some_and(holds_items) {
                        v.insert(p.name.clone());
                    }
                }
            }
            v
        },
        parts,
        part_names: HashMap::new(),
        borrowed_parts: HashMap::new(),
        lent: HashSet::new(),
        outside: HashSet::new(),
        global_heavy: HashSet::new(),
        once: HashSet::new(),
        binding_pack: false,
        pack_gave: false,
        repeats: false,
        names: Vec::new(),
    };
    if !medium {
        // What the file's own statements declare with a value a binding
        // moves: a function reads these and cannot give them away.
        for s in &ast.body {
            if let Stmt::Declare {
                name, value, span, ..
            } = s
            {
                let typed = prog.bindings.get(&span.start).map(|t| o.heavy_ty(t));
                if typed.unwrap_or_else(|| o.is_heavy(value)) {
                    o.heavy.insert(name.clone());
                }
            }
        }
        o.global_heavy = std::mem::take(&mut o.heavy);
        // A function borrows the names it reads from outside, as a function
        // value does, and so does a function that calls it.
        let mut reads: HashMap<String, (Vec<String>, Span)> = HashMap::new();
        for s in &ast.body {
            if let Stmt::Pull(f) = s {
                if f.name.starts_with("_cg_") {
                    continue;
                }
                reads.insert(f.name.clone(), (reads_of(f), f.span));
            }
        }
        loop {
            let mut more: Vec<(String, String)> = Vec::new();
            for (f, (caps, _)) in &reads {
                for c in caps {
                    if let Some((inner, _)) = reads.get(c) {
                        for n in inner {
                            if !caps.contains(n) && n != f {
                                more.push((f.clone(), n.clone()));
                            }
                        }
                    }
                }
            }
            if more.is_empty() {
                break;
            }
            for (f, n) in more {
                if let Some((caps, _)) = reads.get_mut(&f) {
                    if !caps.contains(&n) {
                        caps.push(n);
                    }
                }
            }
        }
        o.closures = reads;
    }
    let mut moved = HashMap::new();
    o.stmts(&ast.body, &mut moved);
    o.diags
}

struct Own<'a> {
    prog: &'a types::Program,
    /// A medium file: only the calls into full functions move (D3 (ii)).
    medium: bool,
    /// At medium, the `move x` written as the argument of an `owned`
    /// parameter: the one place a medium file may write `move`.
    lent_ok: HashSet<usize>,
    /// The declared parameter types of each function, by name.
    params: HashMap<String, Vec<Option<Ty>>>,
    /// Set while the callee of a call is walked: a name there is called,
    /// not made into a function value.
    called: usize,
    modes: HashMap<String, Vec<Mode>>,
    /// The declared result of each function, by name.
    rets: HashMap<String, Option<Ty>>,
    original: &'a dyn Fn(usize) -> usize,
    diags: Vec<Diagnostic>,
    reported: HashSet<(String, usize)>,
    /// The `borrow` parameters of the function being checked.
    borrowed: HashSet<String>,
    /// How many function values (`pack`) enclose the expression.
    lambdas: usize,
    /// Names known to hold a list, a map, a record or a channel: the values a
    /// binding moves. Anything not known is treated as a copy.
    heavy: HashSet<String>,
    /// Function values that borrow names: the names, and where the function
    /// is written.
    closures: HashMap<String, (Vec<String>, Span)>,
    /// The loops being walked, innermost last.
    loops: Vec<LoopCtx>,
    /// The string whose `${...}` is being walked: where its errors are said.
    inside: Option<Span>,
    /// Every name the program declares: what a parallel loop's turn could
    /// write that it does not own (#22 S8).
    vars: HashSet<String>,
    /// What each function writes: a turn that calls one writes it too.
    effects: crate::effects::Table,
    /// The names known to hold a list, a map or a set: `x into xs` adds to
    /// one of these, where into a channel it sends and into a path it
    /// writes a file.
    lists: HashSet<String>,
    /// From the type checker: the statements whose name holds a part of a
    /// named value, of a type a binding moves.
    parts: &'a HashMap<usize, String>,
    /// The names that hold such a part here, and what each is a part of.
    part_names: HashMap<String, String>,
    /// The names that hold a part of a borrowed value, and of which.
    borrowed_parts: HashMap<String, String>,
    /// The parameters of the function being walked that have no mode and
    /// a type a binding moves: lent by the caller.
    lent: HashSet<String>,
    /// The names declared outside the function being walked that it reads.
    outside: HashSet<String>,
    /// What the file's own statements declare that a binding moves.
    global_heavy: HashSet<String>,
    /// Function values that give away something they captured when they
    /// run: each can run once.
    once: HashSet<String>,
    /// The function value about to be walked is being bound to a name.
    binding_pack: bool,
    /// The function value just walked gives away something it captured.
    pack_gave: bool,
    /// The function value about to be walked is handed to a method that
    /// runs it for every item.
    repeats: bool,
    /// The blocks around the statement being read, innermost last: the
    /// names each has declared so far, and its functions.
    names: Vec<Names>,
}

/// What a block brings: the variables declared in it up to the statement
/// being read, and its `pull`s by where each starts (a `pull` is there from
/// the block's first statement on).
#[derive(Default)]
struct Names {
    vars: HashSet<String>,
    pulls: HashMap<String, usize>,
}

/// What a name means where it stands.
enum Meant<'a> {
    /// A variable: a function value at most, which carries no modes.
    Variable,
    /// The function written in the nearest block around.
    Function(&'a types::FnSig),
    /// Nothing of the file's that a block declares: a module's function by
    /// its key (`plan.take`, or `take` brought in by `use`), or a built-in.
    Other,
}

/// The names a function reads from around it, and where it is written.
type Reads = (Vec<String>, Span);

/// The names a function reads that are not its own: not a parameter, and
/// not declared in its body.
fn reads_of(f: &FnDecl) -> Vec<String> {
    let mut all = Vec::new();
    block_names(&f.body.stmts, &mut all);
    let mut own = HashSet::new();
    declared_names(&f.body.stmts, &mut own);
    let mut caps: Vec<String> = Vec::new();
    for n in all {
        if !f.params.contains(&n) && !own.contains(&n) && !caps.contains(&n) {
            caps.push(n);
        }
    }
    caps
}

/// Where a loop's `break` and `continue` leave the moves.
#[derive(Default)]
struct LoopCtx {
    breaks: Vec<(Moved, u32)>,
    continues: Vec<Moved>,
}

/// Why a name is gone.
#[derive(Clone, Debug)]
enum How {
    /// Given away: to an `owned` parameter, to `move`, to a binding.
    Plain,
    /// Moved into a function value written `move pack` or stored.
    Captured,
    /// Given away on some paths only; says which.
    Maybe(String),
    /// The key is a function value that borrows `name`, which was given away
    /// since; using the function is the error. The span is the function's.
    Borrowed(String, Span),
    /// The key holds a part of `name`, which was given away since; using the
    /// part is the error. The span is where the part was taken.
    Held(String, Span),
    /// The key is a function value that gives away what it captured when it
    /// runs, and it ran.
    Ran,
}

#[derive(Clone, Debug)]
struct Gone {
    at: Span,
    how: How,
}

/// Names that are gone, and where each went.
type Moved = HashMap<String, Gone>;

/// A list, map, record or channel; [`Own::heavy_ty`] also lets a record
/// that carries `derive(Copy)` through as a copy.
fn is_heavy_ty(t: &Ty) -> bool {
    matches!(
        t,
        Ty::List(_) | Ty::Map(_) | Ty::KeyMap(..) | Ty::Set(_) | Ty::Record(..) | Ty::Channel(_)
    )
}

/// The names a loop body declares at its own level, and its variable.
fn declared_in<'a>(body: &'a [Stmt], var: Option<&'a String>) -> HashSet<&'a String> {
    body.iter()
        .filter_map(|s| match s {
            Stmt::Declare { name, .. } => Some(name),
            _ => None,
        })
        .chain(var)
        .collect()
}

/// Where the paths of a branch meet. A name given away on every path that
/// reaches the join is gone; on some of them, it may be.
fn join(moved: &mut Moved, ends: Vec<(Moved, String)>, complete: bool) {
    let mut fresh: Vec<(String, Gone, String, usize)> = Vec::new();
    for (state, label) in &ends {
        for (n, g) in state {
            if moved.contains_key(n) || fresh.iter().any(|(m, ..)| m == n) {
                continue;
            }
            let all = ends.iter().filter(|(s, _)| s.contains_key(n)).count();
            fresh.push((n.clone(), g.clone(), label.clone(), all));
        }
    }
    fresh.sort_by_key(|(_, g, ..)| g.at.start);
    for (n, g, label, count) in fresh {
        let how = match g.how {
            How::Plain | How::Captured if !(complete && count == ends.len()) => How::Maybe(label),
            other => other,
        };
        moved.insert(n, Gone { at: g.at, how });
    }
}

/// Every name an expression mentions.
fn names(e: &Expr, out: &mut Vec<String>) {
    match &e.kind {
        ExprKind::Ident(n) => out.push(n.clone()),
        ExprKind::Null | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) => {}
        ExprKind::Str(parts) => {
            for p in parts {
                if let StrPiece::Expr(x) = p {
                    names(x, out);
                }
            }
        }
        ExprKind::List(items) => items.iter().for_each(|i| names(i, out)),
        ExprKind::Map(entries) => {
            for (k, v) in entries {
                if let MapKey::Dynamic(x) = k {
                    names(x, out);
                }
                names(v, out);
            }
        }
        ExprKind::Unary { expr, .. } => names(expr, out),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Pipe { lhs, rhs } => {
            names(lhs, out);
            names(rhs, out);
        }
        ExprKind::Call { callee, args } => {
            names(callee, out);
            args.iter().for_each(|a| names(a, out));
        }
        ExprKind::Method { receiver, args, .. } => {
            names(receiver, out);
            args.iter().for_each(|a| names(a, out));
        }
        ExprKind::Member { object, .. } => names(object, out),
        ExprKind::Index { object, index } => {
            names(object, out);
            names(index, out);
        }
        ExprKind::Lambda { body, .. } => match body {
            LambdaBody::Expr(x) => names(x, out),
            LambdaBody::Block(b) => block_names(&b.stmts, out),
        },
    }
}

fn block_names(ss: &[Stmt], out: &mut Vec<String>) {
    for s in ss {
        match s {
            Stmt::Declare { value, .. } => names(value, out),
            Stmt::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Var(..) => {}
                    AssignTarget::Index { object, index } => {
                        names(object, out);
                        names(index, out);
                    }
                    AssignTarget::Member { object, .. } => names(object, out),
                }
                names(value, out);
            }
            Stmt::Snuff { value, .. } => {
                if let Some(v) = value {
                    names(v, out);
                }
            }
            Stmt::Exhale { values, .. } => values.iter().for_each(|v| names(v, out)),
            Stmt::Cough { value, .. } => names(value, out),
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (c, b) in branches {
                    names(c, out);
                    block_names(&b.stmts, out);
                }
                if let Some(b) = otherwise {
                    block_names(&b.stmts, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                names(cond, out);
                block_names(&body.stmts, out);
            }
            Stmt::For { iter, body, .. } => {
                names(iter, out);
                block_names(&body.stmts, out);
            }
            Stmt::Try {
                body,
                handler,
                finally,
                ..
            } => {
                block_names(&body.stmts, out);
                for b in [handler, finally].into_iter().flatten() {
                    block_names(&b.stmts, out);
                }
            }
            Stmt::Burn { body, unburn, .. } => {
                block_names(&body.stmts, out);
                if let Some(b) = unburn {
                    block_names(&b.stmts, out);
                }
            }
            Stmt::Expr(e) => names(e, out),
            Stmt::Pull(_) | Stmt::Chain(_) | Stmt::Pack(_) | Stmt::Break(_) | Stmt::Continue(_) => {
            }
        }
    }
}

/// Methods that change a list or a map where it is: a parallel loop's turn
/// calling one on a value from outside the loop writes it (#22 S8).
use crate::effects::MUTATORS;

/// The variable at the root of `a`, `a.b`, `a[i]` or `a.b[i].c`.
/// `_cg_new_R(...)`: a record literal, as the lowering writes it.
fn is_record_literal(callee: &Expr) -> bool {
    matches!(&callee.kind, ExprKind::Ident(f) if f.starts_with("_cg_new_"))
}

fn path_root(e: &Expr) -> Option<&String> {
    match &e.kind {
        ExprKind::Ident(n) => Some(n),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => path_root(object),
        _ => None,
    }
}

/// Does a value of this type hold items that `into` adds to?
fn holds_items(t: &Ty) -> bool {
    match t {
        Ty::List(_) | Ty::Map(_) | Ty::KeyMap(..) | Ty::Set(_) => true,
        Ty::Opt(i) => holds_items(i),
        _ => false,
    }
}

/// The names declared, anywhere in `ss`, with a list or a map written out
/// or with the type of one.
fn list_names(ss: &[Stmt], prog: &types::Program, out: &mut HashSet<String>) {
    for s in ss {
        match s {
            Stmt::Declare {
                name, value, span, ..
            } => {
                let typed = prog.bindings.get(&span.start).is_some_and(holds_items);
                if typed || matches!(value.kind, ExprKind::List(_) | ExprKind::Map(_)) {
                    out.insert(name.clone());
                }
            }
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (_, b) in branches {
                    list_names(&b.stmts, prog, out);
                }
                if let Some(b) = otherwise {
                    list_names(&b.stmts, prog, out);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => list_names(&body.stmts, prog, out),
            Stmt::Try {
                body,
                handler,
                finally,
                ..
            } => {
                list_names(&body.stmts, prog, out);
                for b in handler.iter().chain(finally.iter()) {
                    list_names(&b.stmts, prog, out);
                }
            }
            Stmt::Burn { body, unburn, .. } => {
                list_names(&body.stmts, prog, out);
                if let Some(u) = unburn {
                    list_names(&u.stmts, prog, out);
                }
            }
            Stmt::Pull(f) => list_names(&f.body.stmts, prog, out),
            _ => {}
        }
    }
}

/// Every name a `stick`, `roll`, `for`, `burn (state)`, `ashtray` or a
/// parameter declares, anywhere in `ss`.
fn declared_names(ss: &[Stmt], out: &mut HashSet<String>) {
    for s in ss {
        match s {
            Stmt::Declare { name, .. } => {
                out.insert(name.clone());
            }
            Stmt::For { var, body, .. } => {
                out.insert(var.clone());
                declared_names(&body.stmts, out);
            }
            Stmt::While { body, .. } => declared_names(&body.stmts, out),
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (_, b) in branches {
                    declared_names(&b.stmts, out);
                }
                if let Some(b) = otherwise {
                    declared_names(&b.stmts, out);
                }
            }
            Stmt::Try {
                body,
                catch_var,
                handler,
                finally,
                ..
            } => {
                declared_names(&body.stmts, out);
                out.extend(catch_var.iter().cloned());
                for b in handler.iter().chain(finally.iter()) {
                    declared_names(&b.stmts, out);
                }
            }
            Stmt::Burn {
                state,
                body,
                unburn,
                ..
            } => {
                out.extend(state.iter().cloned());
                declared_names(&body.stmts, out);
                if let Some(u) = unburn {
                    declared_names(&u.stmts, out);
                }
            }
            Stmt::Pull(f) => {
                out.extend(f.params.iter().cloned());
                declared_names(&f.body.stmts, out);
            }
            _ => {}
        }
    }
}

impl Own<'_> {
    /// Does a value of type `t` move when bound (#22 D3 (i)): a list, a map,
    /// a channel, or a record that does not carry `derive(Copy)`?
    fn heavy_ty(&self, t: &Ty) -> bool {
        match t {
            Ty::Record(n, _) => !self.prog.is_copy(n),
            _ => is_heavy_ty(t),
        }
    }

    /// #22 S8: the turns of a `parallel` loop may run side by side, so a
    /// turn writes only what it declares itself: never a name, list, map or
    /// record from outside the loop, directly or through a name it made for
    /// one. Reading is fine, and a channel takes a send from any turn.
    fn parallel_writes(&mut self, var: &str, body: &[Stmt]) {
        let mut inner = HashSet::from([var.to_string()]);
        let mut alias = HashMap::new();
        self.turn_stmts(body, &mut inner, &mut alias);
    }

    /// The outer name a write to `n` reaches from inside a turn, if any.
    fn outer_of(
        &self,
        n: &str,
        inner: &HashSet<String>,
        alias: &HashMap<String, String>,
    ) -> Option<String> {
        if let Some(o) = alias.get(n) {
            return Some(o.clone());
        }
        if n.starts_with("__cg_") || inner.contains(n) || !self.vars.contains(n) {
            return None;
        }
        Some(n.to_string())
    }

    fn shared_write(&mut self, outer: &str, via: &str, span: Span) {
        let who = if outer == via {
            format!("`{outer}`")
        } else {
            format!("`{outer}` (as `{via}`)")
        };
        self.err(
            "E1521",
            format!("{who} is written by every turn of a parallel loop: use a channel, or `parallel … reduce`"),
            span,
            "the turns can run at the same time: give each turn's value back with `parallel … collect`, \
             combine them with `parallel … reduce(+)`, or send them on a channel"
                .to_string(),
        );
    }

    /// A turn calls a function (or a method, with its receiver first among
    /// `args`): what the function writes through a parameter the turn
    /// writes through the argument, and what it writes from outside itself
    /// the turn writes too.
    fn turn_call(
        &mut self,
        callee: &str,
        method: bool,
        args: &[&Expr],
        span: Span,
        inner: &HashSet<String>,
        alias: &HashMap<String, String>,
    ) {
        // A function value the turn made itself is read where it is written.
        if !method && inner.contains(callee) {
            return;
        }
        let (mut through, mut outside) = (Vec::new(), Vec::new());
        for fx in crate::effects::targets(&self.effects, callee, method) {
            through.extend((0..args.len()).filter(|i| fx.params.get(*i) == Some(&true)));
            outside.extend(fx.outer.iter().cloned());
        }
        for i in through {
            if let Some(r) = path_root(args[i]) {
                if let Some(o) = self.outer_of(r, inner, alias) {
                    self.shared_write_in(&o, callee, args[i].span);
                }
            }
        }
        outside.sort();
        outside.dedup();
        for n in outside {
            if let Some(o) = self.outer_of(&n, inner, alias) {
                self.shared_write_in(&o, callee, span);
            }
        }
    }

    fn shared_write_in(&mut self, outer: &str, callee: &str, span: Span) {
        let shown = callee
            .rsplit('_')
            .next()
            .filter(|_| callee.starts_with("_cg_impl_"));
        let shown = shown.unwrap_or(callee);
        self.err(
            "E1521",
            format!("`{outer}` is written by every turn of a parallel loop, in `{shown}`: use a channel, or `parallel … reduce`"),
            span,
            format!(
                "`{shown}` writes it, and the turns can run at the same time: have `{shown}` give its value back and collect it with \
                 `parallel … collect`, combine with `parallel … reduce(+)`, or send it on a channel"
            ),
        );
    }

    /// Point `n`, a name the turn declared, at what `value` reaches outside.
    fn point(
        &self,
        n: &str,
        value: &Expr,
        inner: &HashSet<String>,
        alias: &mut HashMap<String, String>,
    ) {
        match path_root(value).and_then(|r| self.outer_of(r, inner, alias)) {
            Some(o) => {
                alias.insert(n.to_string(), o);
            }
            None => {
                alias.remove(n);
            }
        }
    }

    fn turn_stmts(
        &mut self,
        ss: &[Stmt],
        inner: &mut HashSet<String>,
        alias: &mut HashMap<String, String>,
    ) {
        for s in ss {
            self.turn_stmt(s, inner, alias);
        }
    }

    /// A nested block: what it declares ends with it.
    fn turn_block(&mut self, b: &Block, inner: &HashSet<String>, alias: &HashMap<String, String>) {
        let (mut i, mut a) = (inner.clone(), alias.clone());
        self.turn_stmts(&b.stmts, &mut i, &mut a);
    }

    fn turn_stmt(
        &mut self,
        s: &Stmt,
        inner: &mut HashSet<String>,
        alias: &mut HashMap<String, String>,
    ) {
        match s {
            Stmt::Declare { name, value, .. } => {
                self.turn_expr(value, inner, alias);
                inner.insert(name.clone());
                self.point(name, value, inner, alias);
            }
            Stmt::Assign {
                target,
                value,
                span,
                ..
            } => {
                self.turn_expr(value, inner, alias);
                let root = match target {
                    AssignTarget::Var(n, _) if inner.contains(n) && !alias.contains_key(n) => {
                        // The turn's own name, pointed somewhere else.
                        self.point(n, value, inner, alias);
                        None
                    }
                    AssignTarget::Var(n, _) if inner.contains(n) => {
                        self.point(n, value, inner, alias);
                        None
                    }
                    AssignTarget::Var(n, _) => Some(n),
                    AssignTarget::Index { object, index } => {
                        self.turn_expr(index, inner, alias);
                        self.turn_expr(object, inner, alias);
                        path_root(object)
                    }
                    AssignTarget::Member { object, .. } => {
                        self.turn_expr(object, inner, alias);
                        path_root(object)
                    }
                };
                if let Some(r) = root {
                    if let Some(o) = self.outer_of(r, inner, alias) {
                        self.shared_write(&o, r, *span);
                    }
                }
            }
            Stmt::Expr(e) | Stmt::Cough { value: e, .. } => self.turn_expr(e, inner, alias),
            Stmt::Snuff { value: Some(v), .. } => self.turn_expr(v, inner, alias),
            Stmt::Exhale { values, .. } => {
                for v in values {
                    self.turn_expr(v, inner, alias);
                }
            }
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                for (c, b) in branches {
                    self.turn_expr(c, inner, alias);
                    self.turn_block(b, inner, alias);
                }
                if let Some(b) = otherwise {
                    self.turn_block(b, inner, alias);
                }
            }
            Stmt::While { cond, body, .. } => {
                self.turn_expr(cond, inner, alias);
                self.turn_block(body, inner, alias);
            }
            Stmt::For {
                var, iter, body, ..
            } => {
                self.turn_expr(iter, inner, alias);
                let mut i = inner.clone();
                i.insert(var.clone());
                let mut a = alias.clone();
                // Each item is a part of what is looped over.
                self.point(var, iter, inner, &mut a);
                self.turn_stmts(&body.stmts, &mut i, &mut a);
            }
            Stmt::Try {
                body,
                catch_var,
                handler,
                finally,
                ..
            } => {
                self.turn_block(body, inner, alias);
                if let Some(h) = handler {
                    let mut i = inner.clone();
                    i.extend(catch_var.iter().cloned());
                    let mut a = alias.clone();
                    self.turn_stmts(&h.stmts, &mut i, &mut a);
                }
                if let Some(f) = finally {
                    self.turn_block(f, inner, alias);
                }
            }
            Stmt::Burn {
                state,
                label,
                body,
                unburn,
                ..
            } => {
                if let Some(l) = label {
                    self.turn_expr(l, inner, alias);
                }
                let mut i = inner.clone();
                i.extend(state.iter().cloned());
                let a = alias.clone();
                self.turn_stmts(&body.stmts, &mut i.clone(), &mut a.clone());
                if let Some(u) = unburn {
                    self.turn_stmts(&u.stmts, &mut i, &mut a.clone());
                }
            }
            _ => {}
        }
    }

    fn turn_expr(&mut self, e: &Expr, inner: &HashSet<String>, alias: &HashMap<String, String>) {
        match &e.kind {
            ExprKind::Method {
                receiver,
                name,
                args,
                ..
            } => {
                if MUTATORS.contains(&name.as_str()) {
                    if let Some(r) = path_root(receiver) {
                        if let Some(o) = self.outer_of(r, inner, alias) {
                            self.shared_write(&o, r, e.span);
                        }
                    }
                }
                let mut handed: Vec<&Expr> = vec![receiver];
                handed.extend(args.iter());
                self.turn_call(name, true, &handed, e.span, inner, alias);
                self.turn_expr(receiver, inner, alias);
                for a in args {
                    self.turn_expr(a, inner, alias);
                }
            }
            ExprKind::Str(parts) => {
                let outer = self.inside;
                self.inside = Some(outer.unwrap_or(e.span));
                for p in parts {
                    if let StrPiece::Expr(x) = p {
                        self.turn_expr(x, inner, alias);
                    }
                }
                self.inside = outer;
            }
            ExprKind::List(items) => {
                for i in items {
                    self.turn_expr(i, inner, alias);
                }
            }
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    if let MapKey::Dynamic(x) = k {
                        self.turn_expr(x, inner, alias);
                    }
                    self.turn_expr(v, inner, alias);
                }
            }
            ExprKind::Unary { expr, .. } => self.turn_expr(expr, inner, alias),
            ExprKind::Binary { lhs, rhs, .. } | ExprKind::Pipe { lhs, rhs } => {
                self.turn_expr(lhs, inner, alias);
                self.turn_expr(rhs, inner, alias);
            }
            ExprKind::Call { callee, args } => {
                if let ExprKind::Ident(f) = &callee.kind {
                    // `x into xs`, as the lowering writes it, adds to `xs`
                    // when `xs` is a list.
                    if f == "_cg_layer_into" && args.len() == 2 {
                        if let Some(r) = path_root(&args[1]) {
                            if let Some(o) = self.outer_of(r, inner, alias) {
                                if self.lists.contains(&o) {
                                    self.shared_write(&o, r, e.span);
                                }
                            }
                        }
                    }
                    let handed: Vec<&Expr> = args.iter().collect();
                    self.turn_call(f, false, &handed, e.span, inner, alias);
                }
                self.turn_expr(callee, inner, alias);
                for a in args {
                    self.turn_expr(a, inner, alias);
                }
            }
            ExprKind::Member { object, .. } => self.turn_expr(object, inner, alias),
            ExprKind::Index { object, index } => {
                self.turn_expr(object, inner, alias);
                self.turn_expr(index, inner, alias);
            }
            ExprKind::Lambda { params, body } => {
                let mut i = inner.clone();
                i.extend(params.iter().cloned());
                let mut a = alias.clone();
                for p in params.iter() {
                    a.remove(p);
                }
                match body {
                    LambdaBody::Expr(x) => self.turn_expr(x, &i, &a),
                    LambdaBody::Block(b) => self.turn_stmts(&b.stmts, &mut i, &mut a),
                }
            }
            _ => {}
        }
    }

    fn err(&mut self, code: &'static str, msg: String, span: Span, hint: String) {
        let span = self.inside.unwrap_or(span);
        let (s, e) = ((self.original)(span.start), (self.original)(span.end));
        if !self.reported.insert((msg.clone(), s)) {
            return;
        }
        let mut d = Diagnostic::new(Kind::Check, msg).with_hint(hint);
        d.code = code;
        d.span = Some(Span::new(s, e.max(s), span.line, span.col));
        d.line = Some(span.line);
        d.col = Some(span.col);
        self.diags.push(d);
    }

    /// A run of statements. False when the path ends inside it (`snuff`,
    /// `cough`, `break`, `continue`): nothing after it runs.
    fn stmts(&mut self, ss: &[Stmt], moved: &mut Moved) -> bool {
        let pulls = ss
            .iter()
            .filter_map(|s| match s {
                Stmt::Pull(f) => Some((f.name.clone(), f.span.start)),
                _ => None,
            })
            .collect();
        // A function written inside another borrows the names it reads
        // from around it, as a function value bound to a name does: it is
        // there from the block's first statement on. (The file's own are
        // read before the walk starts, with what each calls.)
        let inner = !self.medium && !self.names.is_empty();
        let mut before: Vec<(String, Option<Reads>)> = Vec::new();
        if inner {
            for s in ss {
                if let Stmt::Pull(f) = s {
                    let was = self.closures.insert(f.name.clone(), (reads_of(f), f.span));
                    before.push((f.name.clone(), was));
                }
            }
        }
        self.names.push(Names {
            vars: HashSet::new(),
            pulls,
        });
        let flows = ss.iter().all(|s| self.stmt(s, moved));
        self.names.pop();
        for (name, was) in before.into_iter().rev() {
            match was {
                Some(c) => self.closures.insert(name, c),
                None => self.closures.remove(&name),
            };
        }
        flows
    }

    /// The names `vars` are declared for what `inside` reads: a function's
    /// parameters, a loop's variable.
    fn with_names<T>(&mut self, vars: &[String], inside: impl FnOnce(&mut Self) -> T) -> T {
        self.names.push(Names {
            vars: vars.iter().cloned().collect(),
            pulls: HashMap::new(),
        });
        let out = inside(self);
        self.names.pop();
        out
    }

    /// What `name` means where the statement being read stands: the nearest
    /// variable or function around. Two functions can have one name, and a
    /// variable a function's: the tables by name alone hold only one.
    fn meant(&self, name: &str) -> Meant<'_> {
        for b in self.names.iter().rev() {
            if b.vars.contains(name) {
                return Meant::Variable;
            }
            if let Some(sig) = b.pulls.get(name).and_then(|at| self.prog.fns.get(at)) {
                return Meant::Function(sig);
            }
        }
        Meant::Other
    }

    /// The modes of the parameters of the function `key` means here.
    fn modes_of(&self, key: &str) -> Option<Vec<Mode>> {
        match self.meant(key) {
            Meant::Variable => None,
            Meant::Function(s) => Some(s.params.iter().map(|p| p.mode).collect()),
            Meant::Other => self.modes.get(key).cloned(),
        }
    }

    /// The declared type of parameter `i` of the function `key` means here.
    fn param_ty(&self, key: &str, i: usize) -> Option<Ty> {
        match self.meant(key) {
            Meant::Variable => None,
            Meant::Function(s) => s.params.get(i).and_then(|p| p.ty.clone()),
            Meant::Other => self
                .params
                .get(key)
                .and_then(|ps| ps.get(i))
                .cloned()
                .flatten(),
        }
    }

    /// The declared result of the function `key` means here.
    fn ret_of(&self, key: &str) -> Option<Ty> {
        match self.meant(key) {
            Meant::Variable => None,
            Meant::Function(s) => s.ret.clone(),
            Meant::Other => self.rets.get(key).cloned().flatten(),
        }
    }

    /// A nested block: its moves end with it.
    fn block(&mut self, b: &Block, moved: &Moved) {
        let mut inner = moved.clone();
        self.stmts(&b.stmts, &mut inner);
    }

    /// `n` is given away; a function value that borrowed it is now stale.
    fn take(&mut self, n: &str, at: Span, how: How, moved: &mut Moved) {
        let at = self.inside.unwrap_or(at);
        moved.insert(n.to_string(), Gone { at, how });
        let mut stale: Vec<(String, Span)> = self
            .closures
            .iter()
            .filter(|(f, (caps, _))| f.as_str() != n && caps.iter().any(|c| c == n))
            .map(|(f, (_, sp))| (f.clone(), *sp))
            .collect();
        stale.sort_by_key(|(_, sp)| sp.start);
        for (f, sp) in stale {
            let how = if self.part_names.contains_key(&f) {
                How::Held(n.to_string(), sp)
            } else {
                How::Borrowed(n.to_string(), sp)
            };
            moved.entry(f).or_insert(Gone { at, how });
        }
    }

    /// Is the name known to hold a value a binding moves?
    fn moves_name(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Ident(n) if self.heavy.contains(n) && !self.borrowed.contains(n) => {
                Some(n.clone())
            }
            _ => None,
        }
    }

    /// Does the value hold a list, a map, a record or a channel?
    fn is_heavy(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::List(_) | ExprKind::Map(_) => true,
            ExprKind::Ident(n) => self.heavy.contains(n),
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Ident(f) => {
                    f == "_cg_channel"
                        || f.strip_prefix("_cg_new_")
                            .is_some_and(|r| !self.prog.is_copy(r))
                        || self.ret_of(f).is_some_and(|t| self.heavy_ty(&t))
                }
                _ => false,
            },
            ExprKind::Method { receiver, name, .. } => {
                if name == "copy" {
                    return self.is_heavy(receiver);
                }
                match &receiver.kind {
                    ExprKind::Ident(l) => self
                        .ret_of(&format!("{l}.{name}"))
                        .is_some_and(|t| self.heavy_ty(&t)),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// The names a function value reads from outside and that a binding
    /// would move.
    fn captures(&self, params: &[String], body: &LambdaBody) -> Vec<String> {
        if self.medium {
            return Vec::new();
        }
        let mut all = Vec::new();
        match body {
            LambdaBody::Expr(x) => names(x, &mut all),
            LambdaBody::Block(b) => block_names(&b.stmts, &mut all),
        }
        let mut out: Vec<String> = Vec::new();
        for n in all {
            if self.heavy.contains(&n)
                && !self.borrowed.contains(&n)
                && !params.contains(&n)
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    }

    /// A value kept: moved into a binding, a list, a map, a field, or sent.
    /// A name is given away; a function value moves what it reads.
    fn keep(&mut self, v: &Expr, moved: &mut Moved) {
        if self.medium {
            // Medium keeps shared semantics: a binding or a store moves
            // nothing.
            return;
        }
        if self.part_kept(v, "stored", "store") {
            return;
        }
        if let Some(n) = self.moves_name(v) {
            self.take(&n, v.span, How::Plain, moved);
        } else if let ExprKind::Lambda { params, body } = &v.kind {
            for c in self.captures(params, body) {
                self.take(&c, v.span, How::Captured, moved);
            }
        }
    }

    fn stmt(&mut self, s: &Stmt, moved: &mut Moved) -> bool {
        match s {
            Stmt::Declare {
                name, value, span, ..
            } => {
                // `stick take = plan.take`: what `use tools.plan.{take}`
                // binds, not a function value the file makes.
                let bound_by_use = matches!(&value.kind, ExprKind::Member { object, name: m, .. }
                    if m == name
                        && matches!(&object.kind, ExprKind::Ident(l)
                            if self.prog.module_fns.contains_key(&format!("{l}.{m}")))
                        && self.prog.module_fns.contains_key(name));
                if bound_by_use {
                    return true;
                }
                self.binding_pack = matches!(value.kind, ExprKind::Lambda { .. });
                self.pack_gave = false;
                self.expr(value, moved);
                self.binding_pack = false;
                // From here on the name is this variable, whatever function
                // has it too.
                if let Some(b) = self.names.last_mut() {
                    b.vars.insert(name.clone());
                }
                let gives = std::mem::take(&mut self.pack_gave);
                if gives {
                    self.once.insert(name.clone());
                } else {
                    self.once.remove(name);
                }
                // The name an arm of a `match` gives the value matched
                // (`left => ...`) is that value under one more name the
                // lowering needed in between: nothing is stored or given.
                let arm_of = match &value.kind {
                    ExprKind::Ident(v) if v.starts_with("__cg_m") => Some(v.clone()),
                    _ => None,
                };
                let owned_by_name = !name.starts_with("__cg_") && arm_of.is_none();
                if name.starts_with("__cg_v") {
                    // `snuff x` with a result type is lowered through a
                    // temporary: returning a borrow.
                    self.returned(value);
                } else if owned_by_name {
                    self.stored(value);
                }
                let typed = self
                    .prog
                    .bindings
                    .get(&span.start)
                    .map(|t| self.heavy_ty(t));
                let heavy = typed.unwrap_or_else(|| self.is_heavy(value));
                if owned_by_name {
                    if matches!(value.kind, ExprKind::Ident(_)) {
                        self.keep(value, moved);
                    }
                    if let ExprKind::Lambda { params, body } = &value.kind {
                        if self.prog.moves.contains(&value.span.start) {
                            self.closures.remove(name);
                        } else {
                            let caps = self.captures(params, body);
                            self.closures.insert(name.clone(), (caps, value.span));
                        }
                    } else {
                        self.closures.remove(name);
                    }
                }
                moved.remove(name);
                if heavy && owned_by_name {
                    self.heavy.insert(name.clone());
                } else {
                    self.heavy.remove(name);
                }
                self.note_part(name, span.start, value.span);
                if let Some(matched) = arm_of {
                    // What the value matched is a part of, the name is too.
                    if self.borrowed.contains(&matched) {
                        self.borrowed.insert(name.clone());
                        if let Some(of) = self.borrowed_parts.get(&matched).cloned() {
                            self.borrowed_parts.insert(name.clone(), of);
                        }
                    }
                    if let Some((of, sp)) = self.closures.get(&matched).cloned() {
                        if of.len() == 1 && self.heavy.contains(&of[0]) {
                            self.part_names.insert(name.clone(), of[0].clone());
                            self.closures.insert(name.clone(), (of, sp));
                        }
                    }
                }
                true
            }
            Stmt::Assign {
                target,
                value,
                op,
                span,
            } => {
                self.expr(value, moved);
                match target {
                    AssignTarget::Var(n, _) => {
                        if *op == AssignOp::Set {
                            if matches!(value.kind, ExprKind::Ident(_)) {
                                self.keep(value, moved);
                            }
                            if self.is_heavy(value) {
                                self.heavy.insert(n.clone());
                            }
                            self.closures.remove(n);
                            self.once.remove(n);
                            self.lent.remove(n);
                            self.note_part(n, span.start, value.span);
                        }
                        moved.remove(n);
                        // What borrowed `n`, or held a part of it, reaches
                        // the new value from here.
                        moved.retain(|_, g| {
                            !matches!(&g.how, How::Borrowed(w, _) | How::Held(w, _) if w == n)
                        });
                    }
                    AssignTarget::Index { object, index } => {
                        self.expr(object, moved);
                        self.expr(index, moved);
                        self.stored(value);
                        self.keep(value, moved);
                    }
                    AssignTarget::Member { object, .. } => {
                        self.expr(object, moved);
                        self.stored(value);
                        self.keep(value, moved);
                    }
                }
                true
            }
            Stmt::Pull(f) => {
                self.pull(f);
                true
            }
            Stmt::Chain(c) => {
                for e in &c.steps {
                    self.expr(e, moved);
                }
                true
            }
            Stmt::Pack(p) => {
                for e in &p.roots {
                    self.expr(e, moved);
                }
                true
            }
            Stmt::Snuff { value, .. } => {
                if let Some(v) = value {
                    self.expr(v, moved);
                    self.returned(v);
                }
                false
            }
            Stmt::Exhale { values, .. } => {
                for v in values {
                    self.expr(v, moved);
                }
                true
            }
            Stmt::Cough { value, .. } => {
                self.expr(value, moved);
                false
            }
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                let mut ends: Vec<(Moved, String)> = Vec::new();
                for (i, (c, b)) in branches.iter().enumerate() {
                    self.expr(c, moved);
                    let mut inner = moved.clone();
                    if self.stmts(&b.stmts, &mut inner) {
                        let mut ns = Vec::new();
                        names(c, &mut ns);
                        let label = if ns.iter().any(|n| n.starts_with("__cg_m")) {
                            "in this `match` arm"
                        } else if i == 0 {
                            "inside this `if`"
                        } else {
                            "inside this `else if`"
                        };
                        ends.push((inner, label.to_string()));
                    }
                }
                if let Some(b) = otherwise {
                    let mut inner = moved.clone();
                    if self.stmts(&b.stmts, &mut inner) {
                        ends.push((inner, "inside this `else`".to_string()));
                    }
                }
                let complete = otherwise.is_some();
                if ends.is_empty() && complete {
                    return false;
                }
                join(moved, ends, complete);
                true
            }
            Stmt::While { cond, body, .. } => {
                let before = moved.clone();
                self.expr(cond, moved);
                // The condition runs every time round: what it gives away
                // is gone the second time.
                let mut again: Vec<(String, Span)> = moved
                    .iter()
                    .filter(|(n, g)| {
                        !before.contains_key(*n) && matches!(g.how, How::Plain | How::Captured)
                    })
                    .map(|(n, g)| (n.clone(), g.at))
                    .collect();
                again.sort_by_key(|(_, at)| at.start);
                for (n, at) in again {
                    self.err(
                        "E1501",
                        format!("`{n}` is given away in a loop's condition, so the next time round it is gone"),
                        at,
                        format!("give away a copy (`{n}.copy()`), or give it away before the loop"),
                    );
                }
                self.looping(&body.stmts, moved, None);
                true
            }
            Stmt::For {
                var,
                iter,
                body,
                span,
            } => {
                self.expr(iter, moved);
                if self.prog.parallel_fors.contains(&span.start) {
                    self.parallel_writes(var, &body.stmts);
                }
                // Each item is a part of what is looped over.
                let of = self.parts.get(&span.start).cloned().filter(|r| {
                    !self.medium && (self.heavy.contains(r) || self.borrowed.contains(r))
                });
                let outer = match &of {
                    Some(r) => self.part_names.insert(var.clone(), r.clone()),
                    None => None,
                };
                self.with_names(std::slice::from_ref(var), |o| {
                    o.looping(&body.stmts, moved, Some(var))
                });
                if of.is_some() {
                    match outer {
                        Some(r) => self.part_names.insert(var.clone(), r),
                        None => self.part_names.remove(var),
                    };
                }
                true
            }
            Stmt::Break(sp) => {
                if let Some(l) = self.loops.last_mut() {
                    l.breaks.push((moved.clone(), sp.line));
                }
                false
            }
            Stmt::Continue(_) => {
                if let Some(l) = self.loops.last_mut() {
                    l.continues.push(moved.clone());
                }
                false
            }
            Stmt::Try {
                body,
                catch_var,
                handler,
                finally,
                ..
            } => {
                let before = moved.clone();
                let mut tried = moved.clone();
                let body_flows = self.stmts(&body.stmts, &mut tried);
                // What the body gave away may be gone wherever it stopped.
                let maybe = |from: &Moved, into: &mut Moved, label: &str| {
                    let mut added = Vec::new();
                    for (n, g) in from {
                        if !into.contains_key(n) {
                            let how = match &g.how {
                                How::Plain | How::Captured => How::Maybe(label.to_string()),
                                other => other.clone(),
                            };
                            into.insert(n.clone(), Gone { at: g.at, how });
                            added.push(n.clone());
                        }
                    }
                    added
                };
                let mut flows = body_flows;
                let mut handled = Moved::new();
                if let Some(h) = handler {
                    let mut inner = before.clone();
                    maybe(&tried, &mut inner, "inside this `try`");
                    if let Some(v) = catch_var {
                        inner.remove(v);
                    }
                    let caught: Vec<String> = catch_var.iter().cloned().collect();
                    let h_flows = self.with_names(&caught, |o| o.stmts(&h.stmts, &mut inner));
                    handled = inner.clone();
                    let mut ends: Vec<(Moved, String)> = Vec::new();
                    if body_flows {
                        ends.push((tried.clone(), "inside this `try`".to_string()));
                    }
                    if h_flows {
                        ends.push((inner, "inside this `ashtray`".to_string()));
                    }
                    flows = !ends.is_empty();
                    join(moved, ends, true);
                    // Gone on the way through the handler only if the body
                    // got that far.
                    for (n, g) in &handled {
                        if let (How::Maybe(_), Some(m)) = (&g.how, moved.get_mut(n)) {
                            if matches!(m.how, How::Plain | How::Captured)
                                && !before.contains_key(n)
                            {
                                m.how = g.how.clone();
                            }
                        }
                    }
                } else if body_flows {
                    for (n, g) in &tried {
                        moved.entry(n.clone()).or_insert_with(|| g.clone());
                    }
                }
                if let Some(f) = finally {
                    // `finally` runs however the body and the handler ended.
                    let mut last = moved.clone();
                    let mut added = maybe(&tried, &mut last, "inside this `try`");
                    added.extend(maybe(&handled, &mut last, "inside this `ashtray`"));
                    self.stmts(&f.stmts, &mut last);
                    for (n, g) in last {
                        if !added.contains(&n) {
                            moved.entry(n).or_insert(g);
                        }
                    }
                }
                flows
            }
            Stmt::Burn {
                label,
                body,
                unburn,
                ..
            } => {
                if let Some(l) = label {
                    self.expr(l, moved);
                }
                self.block(body, moved);
                if let Some(u) = unburn {
                    self.block(u, moved);
                }
                true
            }
            Stmt::Expr(e) => {
                self.expr(e, moved);
                true
            }
        }
    }

    /// A loop body. Moves that reach the end of a turn, or a `continue`, are
    /// there the next time round; moves before a `break` are there after the
    /// loop, on that path only.
    fn looping(&mut self, body: &[Stmt], moved: &mut Moved, var: Option<&String>) {
        let mut inner = moved.clone();
        if let Some(v) = var {
            inner.remove(v);
        }
        self.loops.push(LoopCtx::default());
        let flows = self.stmts(body, &mut inner);
        let ctx = self.loops.pop().unwrap_or_default();
        let mut end = if flows { inner } else { moved.clone() };
        for c in ctx.continues {
            for (n, g) in c {
                end.entry(n).or_insert(g);
            }
        }
        self.moved_in_loop(body, moved, &end, var);
        let declared = declared_in(body, var);
        for (state, line) in ctx.breaks {
            let mut gone: Vec<(String, Gone)> = state
                .into_iter()
                .filter(|(n, _)| !moved.contains_key(n) && !declared.contains(n))
                .collect();
            gone.sort_by_key(|(_, g)| g.at.start);
            for (n, g) in gone {
                let how = match g.how {
                    How::Plain | How::Captured => {
                        How::Maybe(format!("before the `break` on line {line}"))
                    }
                    other => other,
                };
                moved.entry(n).or_insert(Gone { at: g.at, how });
            }
        }
    }

    /// A name from outside a loop, given away inside it: the next time
    /// round, it is gone.
    fn moved_in_loop(
        &mut self,
        body: &[Stmt],
        before: &Moved,
        after: &Moved,
        var: Option<&String>,
    ) {
        let declared = declared_in(body, var);
        let mut gone: Vec<(&String, &Gone)> = after
            .iter()
            .filter(|(n, g)| {
                !before.contains_key(*n)
                    && !declared.contains(*n)
                    && !matches!(g.how, How::Borrowed(..))
            })
            .collect();
        gone.sort_by_key(|(_, g)| g.at.start);
        for (n, g) in gone {
            self.err(
                "E1501",
                format!("`{n}` is given away inside a loop, so the next time round it is gone"),
                g.at,
                format!("give away a copy (`{n}.copy()`), or make `{n}` inside the loop"),
            );
        }
    }

    fn pull(&mut self, f: &FnDecl) {
        if f.name.starts_with("_cg_") && !f.name.starts_with("_cg_impl_") {
            return;
        }
        let sig = self.prog.fns.get(&f.span.start);
        let modes = sig.map(|s| s.params.iter().map(|p| p.mode).collect::<Vec<_>>());
        let owned_heavy: Vec<bool> = sig
            .map(|s| {
                s.params
                    .iter()
                    .map(|p| {
                        p.mode == Mode::Owned && p.ty.as_ref().is_some_and(|t| self.heavy_ty(t))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let saved = std::mem::take(&mut self.borrowed);
        let saved_heavy = std::mem::take(&mut self.heavy);
        let saved_closures = std::mem::take(&mut self.closures);
        let saved_loops = std::mem::take(&mut self.loops);
        if let Some(m) = modes {
            for (p, mode) in f.params.iter().zip(m) {
                if mode == Mode::Borrow {
                    self.borrowed.insert(p.clone());
                }
            }
        }
        for (p, h) in f.params.iter().zip(owned_heavy) {
            if h {
                self.heavy.insert(p.clone());
            }
        }
        // A parameter with no mode is lent, as from a medium caller (#22
        // D3): the caller keeps the value, so it is not this function's to
        // give away. The names from outside that the function reads are not
        // its own either.
        let saved_lent = std::mem::take(&mut self.lent);
        let saved_outside = std::mem::take(&mut self.outside);
        let saved_parts = std::mem::take(&mut self.part_names);
        let saved_borrowed_parts = std::mem::take(&mut self.borrowed_parts);
        let saved_once = std::mem::take(&mut self.once);
        if !self.medium {
            if let Some(s) = sig {
                for (p, q) in f.params.iter().zip(&s.params) {
                    if q.mode == Mode::Shared && q.ty.as_ref().is_some_and(|t| self.heavy_ty(t)) {
                        self.lent.insert(p.clone());
                    }
                }
            }
            let mut used = Vec::new();
            block_names(&f.body.stmts, &mut used);
            let mut own = HashSet::new();
            declared_names(&f.body.stmts, &mut own);
            for n in used {
                if (saved_heavy.contains(&n) || self.global_heavy.contains(&n))
                    && !f.params.contains(&n)
                    && !own.contains(&n)
                {
                    self.outside.insert(n);
                }
            }
        }
        let mut moved = Moved::new();
        let params: Vec<String> = f.params.iter().cloned().collect();
        self.with_names(&params, |o| o.stmts(&f.body.stmts, &mut moved));
        self.borrowed = saved;
        self.heavy = saved_heavy;
        self.closures = saved_closures;
        self.loops = saved_loops;
        self.lent = saved_lent;
        self.outside = saved_outside;
        self.part_names = saved_parts;
        self.borrowed_parts = saved_borrowed_parts;
        self.once = saved_once;
    }

    fn is_borrow(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Ident(n) if self.borrowed.contains(n) => Some(n.clone()),
            _ => None,
        }
    }

    fn returned(&mut self, v: &Expr) {
        if let Some(n) = self.is_borrow(v) {
            if let Some(of) = self.borrowed_parts.get(&n).cloned() {
                self.err(
                    "E1502",
                    format!("a part of `{of}`, which is borrowed, cannot be returned"),
                    v.span,
                    format!("return a copy of the part (`.copy()`), or take `{of}` `owned`"),
                );
                return;
            }
            self.err(
                "E1502",
                format!("`{n}` is borrowed, so it cannot be returned"),
                v.span,
                format!("return a copy (`{n}.copy()`), or take it `owned`"),
            );
        }
    }

    /// `v` is a name that holds a part of another value: it is not a second
    /// owner, so it is not stored or given away.
    fn part_kept(&mut self, v: &Expr, done: &str, verb: &str) -> bool {
        let ExprKind::Ident(n) = &v.kind else {
            return false;
        };
        let Some(of) = self.part_names.get(n).cloned() else {
            return false;
        };
        self.err(
            "E1502",
            format!("`{n}` is a part of `{of}`, so it cannot be {done}"),
            v.span,
            format!("{verb} a copy (`{n}.copy()`): `{of}` still holds this one"),
        );
        true
    }

    /// The statement at `at` gave `name` a value: a part of a named value,
    /// if the type checker said so, or a value of its own.
    fn note_part(&mut self, name: &str, at: usize, sp: Span) {
        if self.part_names.remove(name).is_some() {
            self.closures.remove(name);
        }
        if self.medium {
            return;
        }
        let Some(of) = self.parts.get(&at).cloned() else {
            return;
        };
        if self.borrowed.contains(&of) {
            // A part of what is borrowed is borrowed.
            self.borrowed.insert(name.to_string());
            self.borrowed_parts.insert(name.to_string(), of);
        } else if self.heavy.contains(&of) {
            // The whole cannot be given away while the part is still used.
            self.closures
                .insert(name.to_string(), (vec![of.clone()], sp));
            if !name.starts_with("__cg_") {
                self.part_names.insert(name.to_string(), of);
            }
        }
    }

    fn stored(&mut self, v: &Expr) {
        if self.part_kept(v, "stored", "store") {
            return;
        }
        if let Some(n) = self.is_borrow(v) {
            self.err(
                "E1502",
                format!("`{n}` is borrowed, so it cannot be stored"),
                v.span,
                format!("store a copy (`{n}.copy()`), or take it `owned`"),
            );
        }
    }

    /// `e` is used; then, if it is a name given away, it is gone.
    fn give(&mut self, e: &Expr, how: &str, moved: &mut Moved) {
        if self.part_kept(e, "given away", "give") {
            return;
        }
        if let ExprKind::Ident(n) = &e.kind {
            if self.outside.contains(n) {
                self.err(
                    "E1502",
                    format!("`{n}` is declared outside this function, which reads it and cannot give it away ({how})"),
                    e.span,
                    format!("give a copy (`{n}.copy()`), or take `{n}` as an `owned` parameter"),
                );
                return;
            }
            if self.lent.contains(n) {
                self.err(
                    "E1502",
                    format!("`{n}` is lent to this function (its parameter has no mode), so it cannot be given away ({how})"),
                    e.span,
                    format!("give a copy (`{n}.copy()`), or declare the parameter `owned {n}`"),
                );
                return;
            }
        }
        if let Some(n) = self.is_borrow(e) {
            self.err(
                "E1502",
                format!("`{n}` is borrowed, so it cannot be given away ({how})"),
                e.span,
                format!("give a copy (`{n}.copy()`), or take `{n}` `owned`"),
            );
            return;
        }
        if let ExprKind::Ident(n) = &e.kind {
            self.take(n, e.span, How::Plain, moved);
        }
    }

    /// `n` is used and is not there: say why.
    fn used_after(&mut self, n: &str, g: &Gone, at: Span) {
        let line = g.at.line;
        match &g.how {
            How::Plain => self.err(
                "E1501",
                format!("`{n}` was given away on line {line} and cannot be used after"),
                at,
                format!("use it before it is moved, or move a copy (`{n}.copy()`)"),
            ),
            How::Captured => self.err(
                "E1501",
                format!("`{n}` was moved into a function on line {line} and cannot be used after"),
                at,
                format!("capture a copy (`{n}.copy()`), or drop `move` and let the function borrow it"),
            ),
            How::Maybe(branch) => self.err(
                "E1503",
                format!("`{n}` may have been given away on line {line} ({branch})"),
                at,
                format!(
                    "give away a copy (`{n}.copy()`), or leave the branch right after giving it away"
                ),
            ),
            How::Borrowed(what, f) => self.err(
                "E1503",
                format!(
                    "`{what}` is borrowed by the function on line {}, which is still used on line {}",
                    f.line, at.line
                ),
                g.at,
                format!(
                    "give away a copy (`{what}.copy()`), or finish with `{n}` before giving `{what}` away"
                ),
            ),
            How::Held(what, f) => self.err(
                "E1503",
                format!(
                    "`{what}` is given away while `{n}`, a part of it since line {}, is still used on line {}",
                    f.line, at.line
                ),
                g.at,
                format!(
                    "finish with `{n}` before giving `{what}` away, or make `{n}` a copy of the part (`.copy()`)"
                ),
            ),
            How::Ran => self.err(
                "E1501",
                format!("`{n}` gives away what it captured when it runs, and it ran on line {line}"),
                at,
                format!("call `{n}` once, or have it give away a copy"),
            ),
        }
    }

    /// At medium, argument `i` of a call to `key` (shown as `shown`): lent,
    /// unless the parameter is `owned`. There, `move x` gives `x` away and
    /// `x.copy()` gives a copy; a bare name holding a non-copy value is
    /// `E1502`, since a lent value cannot be given away.
    fn lend(&mut self, key: &str, shown: &str, i: usize, a: &Expr, owned: bool, moved: &mut Moved) {
        let written_move = self.prog.moves.contains(&a.span.start);
        if owned && written_move {
            self.lent_ok.insert(a.span.start);
        }
        self.expr(a, moved);
        if !owned || written_move {
            return;
        }
        let heavy_param = self.declared_heavy(key, i);
        self.not_a_place(a, shown, heavy_param, false);
    }

    /// Is parameter `i` of `key` declared as a non-copy type?
    /// Is parameter `i` of `key` declared as a copy type (#22 D3 (i))? An
    /// `owned` one then takes a copy, and the caller keeps its value.
    fn copy_param(&self, key: &str, i: usize) -> bool {
        self.param_ty(key, i)
            .is_some_and(|t| self.prog.copy_type(&t))
    }

    fn declared_heavy(&self, key: &str, i: usize) -> bool {
        self.param_ty(key, i).is_some_and(|t| self.heavy_ty(&t))
    }

    /// An argument given to an `owned` parameter of `shown` must be the
    /// callee's alone (#22 D3). `.copy()` and a value made at the call are;
    /// a name or a part of one (`r.items`, `xs[0]`) holding a non-copy value
    /// is still the caller's: `E1502`. Inside a list, map or record written
    /// at the call, a non-copy name is the caller's too. `heavy` says the
    /// parameter's declared type is non-copy; `inside` that `a` sits in such
    /// a literal, whose element types this pass does not see.
    fn not_a_place(&mut self, a: &Expr, shown: &str, heavy: bool, inside: bool) {
        match &a.kind {
            ExprKind::Method { name, .. } if name == "copy" => {}
            ExprKind::Ident(n) => {
                if !(self.heavy.contains(n) || heavy) {
                    // A copy type (a scalar, `Text`) is copied: nothing to give.
                    return;
                }
                let (msg, hint) = if inside {
                    (
                        format!("`{n}` is put in a value given to `{shown}`, which takes it `owned`, and the caller still holds `{n}`"),
                        format!("put a copy in it (`{n}.copy()`)"),
                    )
                } else {
                    (
                        format!("`{n}` is lent to `{shown}`, a full function that takes it `owned`: a medium file gives a value away only by saying so"),
                        format!("write `move {n}` to give it away (it is gone after the call), or `{n}.copy()` to give a copy and keep `{n}`"),
                    )
                };
                self.err("E1502", msg, a.span, hint);
            }
            ExprKind::Member { .. } | ExprKind::Index { .. } if heavy && !inside => {
                if let Some(root) = path_root(a).cloned() {
                    self.part_given(&root, shown, a.span);
                }
            }
            ExprKind::List(items) => {
                for x in items {
                    self.not_a_place(x, shown, false, true);
                }
            }
            ExprKind::Map(entries) => {
                for (_, v) in entries {
                    self.not_a_place(v, shown, false, true);
                }
            }
            ExprKind::Call { callee, args } if is_record_literal(callee) => {
                for x in args {
                    self.not_a_place(x, shown, false, true);
                }
            }
            // `plan.Holder { ... }`: a module's record literal.
            ExprKind::Method { name, args, .. } if name.starts_with("_cg_new_") => {
                for x in args {
                    self.not_a_place(x, shown, false, true);
                }
            }
            _ => {}
        }
    }

    /// At full, a field or an element given to an `owned` parameter of
    /// `key` without `move` of the whole or `.copy()`: the same as medium.
    fn part_at_full(&mut self, a: &Expr, key: &str, i: usize) {
        if !matches!(a.kind, ExprKind::Member { .. } | ExprKind::Index { .. })
            || self.prog.moves.contains(&a.span.start)
            || !self.declared_heavy(key, i)
        {
            return;
        }
        if let Some(root) = path_root(a).cloned() {
            let shown = key.rsplit('.').next().unwrap_or(key).to_string();
            self.part_given(&root, &shown, a.span);
        }
    }

    /// A part of `root` (a field, an element) given to an `owned` parameter:
    /// `root` still holds it, and a part cannot be moved out of its holder.
    fn part_given(&mut self, root: &str, shown: &str, at: Span) {
        self.err(
            "E1502",
            format!(
                "a part of `{root}` is given to `{shown}`, which takes it `owned`, and `{root}` still holds it"
            ),
            at,
            "give a copy: end the path with `.copy()`; a part cannot be moved out of what holds it"
                .to_string(),
        );
    }

    /// `key` (`take`, or `plan.take`) written as a value, not called. A
    /// function type carries no parameter modes, so a call through the value
    /// would give away an argument with nothing to say so: a function with
    /// an `owned` parameter is called by name only (#22 D3).
    fn owned_fn_value(&mut self, key: &str, at: Span) {
        if key.starts_with("_cg") || key.contains("._cg") {
            return;
        }
        let Some(modes) = self.modes_of(key) else {
            return;
        };
        let Some(i) = modes.iter().position(|m| *m == Mode::Owned) else {
            return;
        };
        let shown = key.rsplit('.').next().unwrap_or(key);
        let mut args: Vec<String> = (0..modes.len()).map(|k| format!("a{k}")).collect();
        args[i] = format!("a{i}.copy()");
        let params: Vec<String> = (0..modes.len()).map(|k| format!("a{k}")).collect();
        self.err(
            "E1502",
            format!(
                "`{shown}` takes a parameter `owned`, so it cannot be used as a function value: a call through the value would give its argument away unseen"
            ),
            at,
            format!(
                "call `{shown}` by name where the value is given (`{key}(move x)` or `{key}(x.copy())`), or pass a function that does: `pack({}) => {key}({})`",
                params.join(", "),
                args.join(", ")
            ),
        );
    }

    /// A `move` in a medium file that is not given to an `owned` parameter
    /// of a full function.
    fn stray_move(&mut self, at: Span) {
        self.err(
            "E1101",
            "using moves needs strength full; this file is medium".to_string(),
            at,
            "at medium, `move` is written only where a full function takes the value `owned`; to move anywhere else, put `strength full` at the top of the file".to_string(),
        );
    }

    fn expr(&mut self, e: &Expr, moved: &mut Moved) {
        match &e.kind {
            ExprKind::Ident(n) => {
                // A local function, or one a `use m.{take}` brought in.
                if self.called == 0
                    && (!self.vars.contains(n) || self.prog.module_fns.contains_key(n))
                {
                    self.owned_fn_value(n, e.span);
                }
                if let Some(g) = moved.get(n).cloned() {
                    self.used_after(n, &g, e.span);
                }
                if self.lambdas > 0 {
                    if let Some(b) = self.is_borrow(e) {
                        self.err(
                            "E1502",
                            format!("`{b}` is borrowed, so a function value cannot keep it"),
                            e.span,
                            format!("pass it in as an argument, or capture a copy (`{b}.copy()`)"),
                        );
                    }
                }
                if self.prog.moves.contains(&e.span.start) {
                    if self.medium && !self.lent_ok.contains(&e.span.start) {
                        self.stray_move(e.span);
                    } else {
                        self.give(e, "to `move`", moved);
                    }
                }
            }
            ExprKind::Null | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) => {}
            ExprKind::Str(parts) => {
                // cig parses each `${...}` on its own, so the spans inside
                // count from the interpolation: say it at the string.
                let outer = self.inside;
                self.inside = Some(outer.unwrap_or(e.span));
                for p in parts {
                    if let StrPiece::Expr(x) = p {
                        self.expr(x, moved);
                    }
                }
                self.inside = outer;
            }
            ExprKind::List(items) => {
                for i in items {
                    self.expr(i, moved);
                    self.stored(i);
                    self.keep(i, moved);
                }
            }
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    if let MapKey::Dynamic(x) = k {
                        self.expr(x, moved);
                    }
                    self.expr(v, moved);
                    self.stored(v);
                    self.keep(v, moved);
                }
            }
            ExprKind::Unary { expr, .. } => self.expr(expr, moved),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs, moved);
                self.expr(rhs, moved);
            }
            ExprKind::Call { callee, args } => {
                // A function called by name is not a function value.
                let by_name = matches!(callee.kind, ExprKind::Ident(_));
                self.called += usize::from(by_name);
                self.expr(callee, moved);
                self.called -= usize::from(by_name);
                let modes = match &callee.kind {
                    ExprKind::Ident(f) => self.modes_of(f),
                    _ => None,
                };
                let f = match &callee.kind {
                    ExprKind::Ident(f) => f.clone(),
                    _ => String::new(),
                };
                for (i, a) in args.iter().enumerate() {
                    let owned = modes.as_ref().and_then(|m| m.get(i)) == Some(&Mode::Owned);
                    if self.medium {
                        self.lend(&f, &f, i, a, owned, moved);
                        continue;
                    }
                    self.expr(a, moved);
                    if owned && !self.copy_param(&f, i) {
                        self.give(a, &format!("to `{f}`, which takes it `owned`"), moved);
                        self.part_at_full(a, &f, i);
                    }
                }
                // A function value that gives away what it captured has
                // nothing left to give the second time. (`x into xs` is not
                // a move: one value goes into several sinks, a list, a
                // channel and a path, in the layers' own example.)
                if !self.medium && self.once.contains(&f) {
                    self.take(&f, e.span, How::Ran, moved);
                }
            }
            ExprKind::Method {
                receiver,
                name,
                args,
                ..
            } => {
                self.expr(receiver, moved);
                // `plan.take(a)`: a module's function, with its modes.
                let key = match &receiver.kind {
                    ExprKind::Ident(l) => format!("{l}.{name}"),
                    _ => String::new(),
                };
                let modes = self.modes_of(&key);
                for (i, a) in args.iter().enumerate() {
                    if self.medium {
                        let owned = modes.as_ref().and_then(|m| m.get(i)) == Some(&Mode::Owned);
                        self.lend(&key, name, i, a, owned, moved);
                        continue;
                    }
                    self.repeats = matches!(a.kind, ExprKind::Lambda { .. })
                        && matches!(
                            name.as_str(),
                            "map"
                                | "filter"
                                | "each"
                                | "any"
                                | "all"
                                | "find"
                                | "reduce"
                                | "sort_by"
                        );
                    self.expr(a, moved);
                    self.repeats = false;
                    if matches!(name.as_str(), "push" | "insert" | "set") {
                        self.stored(a);
                    }
                    if matches!(name.as_str(), "push" | "insert" | "set" | "send") {
                        self.keep(a, moved);
                    }
                    if modes.as_ref().and_then(|m| m.get(i)) == Some(&Mode::Owned)
                        && !self.copy_param(&key, i)
                    {
                        self.give(a, &format!("to `{name}`, which takes it `owned`"), moved);
                        self.part_at_full(a, &key, i);
                    }
                }
            }
            ExprKind::Member { object, name, .. } => {
                // `plan.take` as a value: `plan` is the module's binding.
                if let ExprKind::Ident(l) = &object.kind {
                    let key = format!("{l}.{name}");
                    if self.prog.module_fns.contains_key(&key) {
                        self.owned_fn_value(&key, e.span);
                    }
                }
                self.expr(object, moved)
            }
            ExprKind::Index { object, index } => {
                self.expr(object, moved);
                self.expr(index, moved);
            }
            ExprKind::Lambda { params, body } => {
                let bound = std::mem::take(&mut self.binding_pack);
                let repeats = std::mem::take(&mut self.repeats);
                let caps = self.captures(params, body);
                let mut inner = moved.clone();
                self.lambdas += 1;
                let own: Vec<String> = params.iter().cloned().collect();
                self.with_names(&own, |o| match body {
                    LambdaBody::Expr(x) => o.expr(x, &mut inner),
                    LambdaBody::Block(b) => {
                        o.stmts(&b.stmts, &mut inner);
                    }
                });
                self.lambdas -= 1;
                // A function that gives a name away owns it.
                let mut given: Vec<(&String, &Gone)> = inner
                    .iter()
                    .filter(|(n, _)| caps.contains(*n) && !moved.contains_key(*n))
                    .collect();
                given.sort_by_key(|(_, g)| g.at.start);
                let given: Vec<(String, Span)> =
                    given.into_iter().map(|(n, g)| (n.clone(), g.at)).collect();
                if bound {
                    self.pack_gave = !given.is_empty();
                }
                for (n, at) in given {
                    if repeats {
                        // `xs.map(pack(v) => consume(data))` runs for every
                        // item, and there is one `data`.
                        self.err(
                            "E1501",
                            format!("`{n}` is given away inside a function that runs for every item, so the second time it is gone"),
                            at,
                            format!("give away a copy (`{n}.copy()`), or give it away outside the function"),
                        );
                    }
                    self.take(&n, at, How::Captured, moved);
                }
                if self.prog.moves.contains(&e.span.start) {
                    for c in caps {
                        self.take(&c, e.span, How::Captured, moved);
                    }
                }
            }
            ExprKind::Pipe { lhs, rhs } => {
                self.expr(lhs, moved);
                self.expr(rhs, moved);
            }
        }
    }
}
