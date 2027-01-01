// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! CigarScript's static type checker (#8), on cig's AST of the lowered text.
//!
//! The checker is conservative by construction: a type it cannot work out is
//! `Any`, and `Any` never produces an error. It reports only what it can
//! prove wrong (docs: SPEC section 4, codes E1201-E1218, E1311-E1313).

mod alone;
mod bounds;
mod derive;
pub mod fixed;
mod impls;
mod keyed;
pub mod known;
pub mod lint;
mod operators;
pub mod stdlib;

use crate::features::Strength;
use crate::types::{self, At, SizedInt, Ty};
use cigscript::diagnostics::{Diagnostic, Kind};
use cigscript::syntax::ast::*;
use cigscript::syntax::lexer::tokenize;
use cigscript::syntax::span::Span;
use cigscript::syntax::token::TokenKind;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Check a lowered program. `original` maps a lowered byte offset to the original file's.
///
/// Every diagnostic's span carries ORIGINAL byte offsets (`start`/`end`); its
/// `line` is the lowered line (lowering keeps lines) and its `col` is the
/// lowered column, which the caller may recompute from the original text.
pub fn check(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
) -> Vec<Diagnostic> {
    check_all(ast, prog, original).errors
}

/// What checking found: errors, warnings, and the rewrites the types decide
/// (which layer `measure x` means, which `impl` a method call reaches, the
/// range checks of sized numbers), as edits to the lowered text.
#[derive(Default)]
pub struct Output {
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
    pub resolutions: Vec<Resolution>,
    /// Which layer each `into` and `measure` chose, for `cigar explain --layers`.
    pub layers: Vec<LayerNote>,
    /// Each `roll` with no written type that a later assignment made `Any`
    /// (`W1230`, #22 L1): its place in the lowered text, and the finding.
    /// The caller says it for a name the file itself declares: a warning at
    /// medium, an error at full and under `--deny any`.
    pub any_rolls: Vec<(usize, Diagnostic)>,
    /// Each binding, assignment or `for` whose name holds a part of a named
    /// value (`roll row = grid[0]`, `for row in grid`, `stick r = first(g)`
    /// where `first` gives a part back), of a type a binding moves: where the
    /// statement starts in the lowered text, and the name the part is of.
    /// The ownership check, which sees no types, reads it (#22 S5).
    pub parts: HashMap<usize, String>,
    /// The checks the checker proved cannot fail, as edits that leave them
    /// out: a result, a binding, and a function's guards on its parameters,
    /// with the door that keeps them for whoever is not checked. Applied
    /// only when the whole program keeps to what the checker can follow.
    pub elide: Vec<Resolution>,
    /// The same program with every one of those checks kept, as a check
    /// that says it was left out (`_cg_left_out` where `_cg_why` stood): what
    /// the tests run to see that none of them could have failed.
    pub audit: Vec<Resolution>,
    /// Checks the checker writes itself (on a typed `roll` set to an `Any`)
    /// and proved cannot fail: written only into a program that keeps every
    /// check.
    pub kept: Vec<Resolution>,
    /// This file writes where the checker cannot follow the type (through
    /// an `Any`, or a value it cannot see into a typed list, map or field):
    /// what a typed name holds may then differ from its type, and every
    /// check stays.
    pub keeps_checks: bool,
    /// The type of each expression and declared name, for a compiler, and
    /// whether the passes settled: a check that stopped while a `roll` was
    /// still widening is not sure of its types.
    pub known: known::Known,
    pub settled: bool,
    /// What is proven of each function the file exports, for whoever uses it.
    pub proven: HashMap<String, types::Proven>,
    /// Where each such write is, in the lowered text. One in the text the
    /// lowering appends (a derived `impl`, the helpers of a keyed map) is
    /// the lowering's own, into what the helper keeps for itself, and does
    /// not count: the caller knows where the file's own text ends.
    pub unsafe_at: Vec<usize>,
}

/// What a layer expression chose: where it is in the file as written, which
/// layer, for which type, and how it reduces.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerNote {
    /// The expression, in the file as written (byte offsets).
    pub start: usize,
    pub end: usize,
    /// `into`, `measure`, or a declared layer's name.
    pub layer: String,
    /// The type the choice was made by, as written (`Path`, `List<Int>`).
    pub ty: String,
    /// The text of what the type came from (`"report.csv"`).
    pub subject: String,
    /// The text of the value an `into` puts (`rows`); the subject for `measure`.
    pub value: String,
    /// The type of that value.
    pub value_ty: String,
    pub choice: Choice,
    /// Was the expression inside a `burn` block?
    pub in_burn: bool,
}

/// Where the meaning came from.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// A built-in layer: the CigScript function it becomes, and whether it
    /// touches the world.
    Builtin { function: String, effect: bool },
    /// A meaning the file (or a module) declared: `measure for Path = f`.
    Declared { function: String },
    /// The checker could not see the type; the run chooses, on that line.
    Runtime,
}

/// One rewrite of the lowered text, at lowered offsets.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolution {
    /// Replace `[start, end)` (a callee's name) with `text`.
    Rename {
        start: usize,
        end: usize,
        text: String,
    },
    /// `recv.m(args)` becomes `func(recv, args)`: the receiver is
    /// `[recv_start, recv_end)` and the call ends at `call_end`.
    Method {
        recv_start: usize,
        recv_end: usize,
        call_end: usize,
        func: String,
        has_args: bool,
        /// Written `recv?.m(...)`: nothing is called on null.
        safe: bool,
    },
    /// Wrap `[start, end)` in `pre` and `post`.
    Wrap {
        start: usize,
        end: usize,
        pre: String,
        post: String,
    },
    /// Insert `text` at `at`.
    Insert { at: usize, text: String },
    /// Take the statement `[start, end)` out, with the `;` that set it apart.
    Drop { start: usize, end: usize },
}

/// Check a lowered program, and work out its rewrites.
pub fn check_all(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
) -> Output {
    check_all_in(ast, prog, original, "")
}

/// `check_all`, given the file as written so a message can quote the
/// expression it is about (`"report.csv"` is a Path).
pub fn check_all_in(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
    source: &str,
) -> Output {
    check_all_strength(ast, prog, original, source, "", None)
}

/// `check_all_in` with the strength the file is being held to, so rules
/// that vary between `.cig` and `.cigar` and across strengths (#22, D2: a
/// `stick`'s immutability is deep at medium and above) can be applied, and
/// `text`, the lowered text `ast` was read from.
pub fn check_all_strength(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
    source: &str,
    text: &str,
    strength: Option<Strength>,
) -> Output {
    let prog = normalize(prog);
    // A `roll` with no written type takes the type of what it is first set
    // to, and an assignment of another type widens it. A function body, or a
    // loop's next turn, reads it after that assignment though it is written
    // before, so the wider type has to hold from the declaration: when a pass
    // widens a name, the file is checked again with what was found. The third
    // such pass calls what is still widening `Any`, which nothing widens.
    // The same for a name given a value the checker cannot prove (`doubted`):
    // it is not proven from its declaration on. And what the functions that
    // write no result are proven to give (`results`): a pass reads what the
    // pass before it found, and each finding rests on the ones before it
    // alone, so a pass may use them whether or not a later one finds more.
    let mut before = Before {
        alone: alone::alone(ast, &prog),
        ..Before::default()
    };
    let (mut pass, mut rounds) = (0, 0);
    loop {
        let (mut out, widened, doubts, found) =
            check_pass(ast, &prog, original, source, text, strength, &before);
        let settled = widened.is_empty() && doubts.is_subset(&before.doubted);
        // Doubts alone can take more passes: a function hands on what it was
        // handed. There are only so many, and none is ever taken back.
        if settled && found != before.results && rounds < 4 {
            before.results = found;
            rounds += 1;
            continue;
        }
        if settled || pass == 3 && !widened.is_empty() || pass == 12 {
            // Passes ran out with names still turning up: nothing is proven.
            out.keeps_checks |= !settled;
            out.settled = settled;
            return out;
        }
        for (decl, t) in widened {
            before
                .seeds
                .insert(decl, if pass == 2 { Ty::Any } else { t });
        }
        before.doubted.extend(doubts);
        pass += 1;
    }
}

/// What the passes so far found, for the next one: by where each is
/// declared, the type of a `roll` an assignment widened, the names given a
/// value that is not proven, and the results of the functions that write
/// none.
#[derive(Default)]
struct Before {
    /// This one is what the text says, and no pass changes it.
    alone: alone::Alone,
    seeds: HashMap<usize, Ty>,
    doubted: HashSet<Doubt>,
    results: HashMap<usize, Ty>,
}

/// What turned out not to be proven. The next pass doesn't believe it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Doubt {
    /// The value of the name, or the result of the function, declared there.
    Of(usize),
    /// Of the `pull` declared there, the parameter that far along, which is a
    /// function: that it is only ever called with values proven to be of the
    /// types it takes. Then what is handed for it needs no checks of its own.
    Called(usize, usize),
    /// Of the same: that whatever is handed for it is proven to give what the
    /// parameter's type says.
    Gives(usize, usize),
}

/// One way out of a function that writes no result.
#[derive(Clone, Debug, PartialEq)]
enum Out {
    /// A value proven to be of the type.
    Proven(Ty),
    /// What a call of the function that starts there gives: another function
    /// that writes no result, or this one.
    Calls(usize),
    /// Anything else.
    Unproven,
}

/// What each function that writes no result is proven to give, from its ways
/// out (and whether its body always ends in one): a `T` where every way out
/// is a proven `T` or a call of a function that gives a `T`. A function
/// starts from the ways out that need no such call; one with none has no
/// result proven, and neither has one whose ways out differ by more than a
/// null. That is sound because a value that comes back was made by a way out
/// that needed no call. A body that can fall off its end gives null there,
/// and a `T` beside a null is a `T?`, for the function and for every one
/// that hands its result on.
fn decide(ways: &HashMap<usize, (Vec<Out>, bool)>) -> HashMap<usize, Ty> {
    // What each gives as far as it is known: nothing seen to come back yet
    // (`None`), or the one type of everything seen. `failed`: nothing proven.
    let mut given: HashMap<usize, Option<Ty>> = HashMap::new();
    let mut failed: HashSet<usize> = HashSet::new();
    for (f, (outs, ends)) in ways {
        // A body that can fall off its end gives null there.
        let mut all = (!ends).then_some(Ty::Null);
        let mut same = !outs.contains(&Out::Unproven);
        for o in outs {
            if let Out::Proven(t) = o {
                match together(all.as_ref(), t) {
                    Some(t) => all = Some(t),
                    None => same = false,
                }
            }
        }
        if same {
            given.insert(*f, all);
        } else {
            failed.insert(*f);
        }
    }
    // What a function takes over from another is that function's result as
    // it is told, `T?` where the other can give null: a function that moves
    // from `T` to `T?` moves the ones that call it. One that has not been
    // seen to come back adds nothing: a value that comes back was made by a
    // way out that needed no call.
    loop {
        let mut changed = false;
        for (f, (outs, _)) in ways {
            if failed.contains(f) {
                continue;
            }
            for o in outs {
                let Out::Calls(g) = o else { continue };
                if g == f {
                    continue;
                }
                if failed.contains(g) || !ways.contains_key(g) {
                    failed.insert(*f);
                    changed = true;
                    break;
                }
                let Some(theirs) = given.get(g).cloned().flatten() else {
                    continue;
                };
                let mine = given.get(f).cloned().flatten();
                match together(mine.as_ref(), &theirs) {
                    Some(t) if Some(&t) != mine.as_ref() => {
                        given.insert(*f, Some(t));
                        changed = true;
                    }
                    Some(_) => {}
                    None => {
                        failed.insert(*f);
                        changed = true;
                        break;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    // A function that gives null and nothing else proves nothing worth a
    // pass of its own.
    given
        .into_iter()
        .filter(|(f, _)| !failed.contains(f))
        .filter_map(|(f, t)| t.filter(|t| *t != Ty::Null).map(|t| (f, t)))
        .collect()
}

/// The one type two ways out give together: the same type, or `T?` for a `T`
/// beside a `T?` or a null (`T` is less than `T?`, and `T?` less than
/// nothing proven). `None`: they differ.
fn together(a: Option<&Ty>, b: &Ty) -> Option<Ty> {
    let Some(a) = a else {
        return Some(b.clone());
    };
    if a == b {
        return Some(a.clone());
    }
    match (strip_opt(a), strip_opt(b)) {
        (Ty::Null, t) | (t, Ty::Null) => Some(opt(t)),
        (x, y) if x == y => Some(opt(x)),
        _ => None,
    }
}

/// Is `t` a type a result can be proven to be: nothing in it that no test
/// tells (an `Any`, a type parameter, a function's signature)?
fn told(t: &Ty) -> bool {
    match t {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Text | Ty::Path | Ty::Null | Ty::Sized(_) => true,
        Ty::List(a) | Ty::ListView(a) | Ty::Map(a) | Ty::Opt(a) => told(a),
        Ty::Record(_, a) | Ty::Enum(_, a) => a.iter().all(told),
        _ => false,
    }
}

/// One pass of the check, given what earlier passes saw widened.
fn check_pass(
    ast: &Program,
    prog: &types::Program,
    original: &dyn Fn(usize) -> usize,
    source: &str,
    text: &str,
    strength: Option<Strength>,
    before: &Before,
) -> (
    Output,
    HashMap<usize, Ty>,
    HashSet<Doubt>,
    HashMap<usize, Ty>,
) {
    let mut ck = Ck::new(prog, original, &before.alone);
    ck.source = source;
    ck.text = text;
    ck.strength = strength;
    ck.seeds = before.seeds.clone();
    ck.doubted = before.doubted.clone();
    ck.results = before.results.clone();
    // The functions whose result can be found: a `pull` of the file's own
    // that writes none, takes no type parameter, and has a name nothing
    // assigns to.
    let assigned_names = assigned_deep(&ast.body);
    lint::walk_stmts(
        &ast.body,
        &mut |s| {
            let Stmt::Pull(f) = s else { return };
            let open = prog
                .fns
                .get(&f.span.start)
                .is_some_and(|sig| sig.ret.is_none() && sig.generics.is_empty());
            if open && !f.name.starts_with("_cg_") && !assigned_names.contains(&f.name) {
                ck.deciding.insert(f.span.start);
            }
        },
        &mut |_| {},
    );
    ck.quick = type_of_is_cigs(ast);
    ck.effects = crate::effects::summarize(ast);
    ck.validate_decls();
    ck.validate_bounds();
    ck.check_impls();
    ck.check_coherence();
    ck.check_derives();
    ck.scopes.push(HashMap::new());
    // A function declared anywhere in the file may be called before the point
    // where it is written (cig hoists `pull`s), and a function value may run
    // at any call: what each assigns that is not its own is known up front,
    // for the functions and function values written at any depth.
    let (mut by_pulls, mut by_packs) = (HashSet::new(), HashSet::new());
    lint::walk_stmts(
        &ast.body,
        &mut |s| {
            if let Stmt::Pull(f) = s {
                by_pulls.extend(free_assigned(f));
            }
        },
        &mut |e| {
            if let ExprKind::Lambda {
                body: LambdaBody::Block(b),
                ..
            } = &e.kind
            {
                by_packs.extend(assigned(&b.stmts));
            }
        },
    );
    // A door is named after its function: two functions of one name keep
    // their guards.
    let mut named = HashSet::new();
    let mut twice = HashSet::new();
    lint::walk_stmts(
        &ast.body,
        &mut |s| {
            if let Stmt::Pull(f) = s {
                if !named.insert(f.name.clone()) {
                    twice.insert(f.name.clone());
                }
            }
        },
        &mut |_| {},
    );
    ck.blocked.extend(twice);
    ck.closure_assigned.extend(by_pulls);
    ck.closure_assigned.extend(by_packs);
    ck.top_assigned = assigned(&ast.body);
    ck.stmts(&ast.body);
    ck.doors(ast);
    let mut proven = HashMap::new();
    for s in &ast.body {
        let Stmt::Pull(f) = s else { continue };
        let Some(sig) = prog.fns.get(&f.span.start).filter(|s| s.public) else {
            continue;
        };
        let doubt = |d: Doubt| ck.doubted.contains(&d) || ck.doubts.contains(&d);
        let calls = |(i, p): (usize, &types::Param)| {
            matches!(p.ty, Some(Ty::Fn(..))) && !doubt(Doubt::Called(f.span.start, i))
        };
        let of = types::Proven {
            calls: sig.params.iter().enumerate().map(calls).collect(),
            gives: !doubt(Doubt::Of(f.span.start)),
            door: ck.with_doors.contains(&f.name),
            // That takes the text without the checks ([`crate::check`]).
            endless: false,
        };
        proven.insert(f.name.clone(), of);
    }
    // One that nothing in this pass rested on changes nothing.
    let doubts = &ck.doubts & &*ck.believed.borrow();
    (
        Output {
            errors: ck.diags,
            warnings: ck.warnings,
            resolutions: ck.resolutions,
            layers: ck.layers,
            any_rolls: ck.any_rolls,
            parts: ck.parts,
            elide: ck.elide,
            audit: ck.audit,
            kept: ck.kept,
            keeps_checks: ck.unsafe_writes,
            known: ck.known,
            settled: false,
            proven,
            unsafe_at: ck.unsafe_at,
        },
        ck.widened,
        doubts,
        decide(&ck.ways),
    )
}

// ---------------------------------------------------------------- types

/// Record and enum names are resolved by what is declared.
fn norm_ty(t: &Ty, p: &types::Program) -> Ty {
    let go = |t: &Ty| norm_ty(t, p);
    match t {
        Ty::List(a) => Ty::List(Box::new(go(a))),
        Ty::ListView(a) => Ty::ListView(Box::new(go(a))),
        Ty::Map(a) => Ty::Map(Box::new(go(a))),
        Ty::KeyMap(k, v) => Ty::KeyMap(Box::new(go(k)), Box::new(go(v))),
        Ty::Set(a) => Ty::Set(Box::new(go(a))),
        Ty::Opt(a) => Ty::Opt(Box::new(go(a))),
        Ty::Channel(a) => Ty::Channel(Box::new(go(a))),
        Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(go).collect(), Box::new(go(r))),
        Ty::Record(n, a) | Ty::Enum(n, a) => {
            let a: Vec<Ty> = a.iter().map(go).collect();
            if p.enums.contains_key(n) && !p.records.contains_key(n) {
                Ty::Enum(n.clone(), a)
            } else {
                Ty::Record(n.clone(), a)
            }
        }
        o => o.clone(),
    }
}

fn normalize(p: &types::Program) -> types::Program {
    let mut q = p.clone();
    let n = |t: &Ty| norm_ty(t, p);
    for r in q.records.values_mut() {
        for f in r.fields.iter_mut() {
            f.1 = n(&f.1);
        }
    }
    for e in q.enums.values_mut() {
        for v in e.variants.iter_mut() {
            for f in v.fields.iter_mut() {
                f.1 = n(&f.1);
            }
        }
    }
    let sig = |s: &mut types::FnSig| {
        for pa in s.params.iter_mut() {
            pa.ty = pa.ty.as_ref().map(n);
        }
        s.ret = s.ret.as_ref().map(n);
        s.coughs = s.coughs.iter().map(n).collect();
    };
    for s in q.fns.values_mut() {
        sig(s);
    }
    for i in q.interfaces.values_mut() {
        i.methods.iter_mut().for_each(sig);
    }
    for i in q.impls.iter_mut() {
        i.for_ty = n(&i.for_ty);
        i.methods.iter_mut().for_each(sig);
    }
    for b in q.bindings.values_mut() {
        *b = n(b);
    }
    for l in q.lambdas.values_mut() {
        for t in l.iter_mut() {
            *t = t.as_ref().map(n);
        }
    }
    q
}

fn assignable(from: &Ty, to: &Ty) -> bool {
    fits(from, to, false)
}

/// The first place two types differ, going into both the same way: what
/// stands there in each.
fn first_apart<'t>(a: &'t Ty, b: &'t Ty) -> Option<(&'t Ty, &'t Ty)> {
    let all = |xs: &'t [Ty], ys: &'t [Ty]| xs.iter().zip(ys).find_map(|(x, y)| first_apart(x, y));
    match (a, b) {
        (Ty::List(x), Ty::List(y))
        | (Ty::ListView(x), Ty::ListView(y))
        | (Ty::Map(x), Ty::Map(y))
        | (Ty::Set(x), Ty::Set(y))
        | (Ty::Opt(x), Ty::Opt(y))
        | (Ty::Channel(x), Ty::Channel(y)) => first_apart(x, y),
        (Ty::KeyMap(k, v), Ty::KeyMap(l, w)) => first_apart(k, l).or_else(|| first_apart(v, w)),
        (Ty::Fn(ps, r), Ty::Fn(qs, q)) if ps.len() == qs.len() => {
            all(ps, qs).or_else(|| first_apart(r, q))
        }
        (Ty::Record(n, xs), Ty::Record(m, ys)) | (Ty::Enum(n, xs), Ty::Enum(m, ys))
            if n == m && xs.len() == ys.len() =>
        {
            all(xs, ys)
        }
        _ if a == b => None,
        _ => Some((a, b)),
    }
}

/// The variable at the root of `a`, `a.b`, `a[i]` or `a.b[i].c`. The name
/// is what the programmer wrote, so a `stick`'s deep-immutability rule
/// (#22, D2) can find whether the whole path starts at a `stick` or a
/// `roll`.
fn path_root_name(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Ident(n) => Some(n.as_str()),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => path_root_name(object),
        _ => None,
    }
}

/// Methods on `List` and `Map` that write their receiver in place. Used
/// by the D2 rule (#22): calling one on a `stick`-bound container is as
/// much a mutation as `x.field =` or `x[i] =`. The names match the cig
/// convention: `own.rs::MUTATORS` lists the same methods for the S8
/// parallel-body rule, and `cig-script/src/stdlib/methods.rs` is the
/// source: these are the entries that call `borrow_mut`. `sort`,
/// `sort_by` and `reverse` are pure in cig (they clone and return a new
/// list), so they are not here.
const STICK_MUTATORS: &[&str] = crate::effects::MUTATORS;

/// The methods of a list that call what they are handed with the list's items
/// (`reduce` with what the call before gave too, which nothing proves), and
/// keep nothing of it.
const CALLS_WITH_ITEMS: &[&str] = &[
    "map", "filter", "reduce", "each", "any", "all", "find", "sort_by",
];

/// Does a value in a mutable container's type argument fit? A mutable
/// container is invariant: `List<Int>` is not a `List<Any>`, because the
/// `List<Any>` could be written to with a text. `Any` where a type is wanted
/// is the one gradual step that stays (checked when the program runs).
fn invariant(from: &Ty, to: &Ty) -> bool {
    use Ty::*;
    match (from, to) {
        (Any, _) | (Never, _) | (Bytes, _) | (_, Bytes) => true,
        (_, Any) => false,
        (Opt(a), Opt(b)) => invariant(a, b),
        (List(a), List(b)) | (Map(a), Map(b)) | (Channel(a), Channel(b)) => invariant(a, b),
        (Set(a), Set(b)) => invariant(a, b),
        (KeyMap(ka, va), KeyMap(kb, vb)) => invariant(ka, kb) && invariant(va, vb),
        (ListView(a), ListView(b)) => invariant(a, b),
        (Fn(pa, ra), Fn(pb, rb)) => {
            pa.len() == pb.len()
                && pa.iter().zip(pb).all(|(a, b)| invariant(b, a))
                && invariant(ra, rb)
        }
        (Record(a, aa), Record(b, ab)) | (Enum(a, aa), Enum(b, ab)) => {
            a == b
                && (aa.is_empty()
                    || ab.is_empty()
                    || (aa.len() == ab.len() && aa.iter().zip(ab).all(|(x, y)| invariant(x, y))))
        }
        (Text | Path, Text | Path) => true,
        _ => from == to,
    }
}

/// A function's parameter: the type the caller will hand it (`to`) has to
/// fit what the function was written for (`from`), and `Any` is not a
/// stand-in for a type here, because the function would be given a value
/// it was never written for.
fn param_fits(handed: &Ty, written: &Ty, cov: bool) -> bool {
    match (handed, written) {
        (Ty::Any, Ty::Any) => true,
        (Ty::Any, _) => false,
        _ => fits(handed, written, cov),
    }
}

/// `fits(from, to, cov)`; `cov` is true for a value nothing else holds (a
/// list written out, a copy), which may be seen as a list of a wider type.
fn fits(from: &Ty, to: &Ty, cov: bool) -> bool {
    fits_d(from, to, if cov { u32::MAX } else { 0 })
}

/// `fits` for a value whose `fresh` outer layers nothing else holds. Each of
/// those layers may be seen as a container of a wider type; what is inside
/// them may be held by another name, and has to be exactly its type. `[a]`
/// is a new list of the old `a`, so it is a `List<List<Any>>` only if `a` is
/// a `List<Any>`.
fn fits_d(from: &Ty, to: &Ty, fresh: u32) -> bool {
    use Ty::*;
    let cov = fresh > 0;
    let inner = fresh.saturating_sub(1);
    let args = |a: &Ty, b: &Ty| {
        if cov {
            fits_d(a, b, inner)
        } else {
            invariant(a, b)
        }
    };
    match (from, to) {
        (Any, _) | (_, Any) | (Never, _) | (Bytes, _) | (_, Bytes) => true,
        (Opt(a), Opt(b)) => fits_d(a, b, fresh),
        (Null, Opt(_)) | (Null, Null) => true,
        (f, Opt(b)) => fits_d(f, b, fresh),
        (Opt(_), _) => false,
        (Param(a), Param(b)) => a == b,
        (Param(_), _) | (_, Param(_)) => false,
        (Int | Sized(_), Int | Sized(_) | Float) => true,
        (Float, Float | Sized(_)) => true,
        (Text | Path, Text | Path) => true,
        (Bool, Bool) => true,
        (List(a) | ListView(a), ListView(b)) => fits_d(a, b, inner),
        (List(a), List(b)) | (Map(a), Map(b)) | (Channel(a), Channel(b)) => args(a, b),
        (Set(a), Set(b)) => args(a, b),
        (KeyMap(ka, va), KeyMap(kb, vb)) => args(ka, kb) && args(va, vb),
        // `{}` written out starts a `Map<K, V>` (a map with entries is refused
        // where it is bound).
        (Map(_), KeyMap(..)) => cov,
        (Fn(pa, ra), Fn(pb, rb)) => {
            pa.len() == pb.len()
                && pa.iter().zip(pb).all(|(a, b)| param_fits(b, a, cov))
                && fits_d(ra, rb, fresh)
        }
        (Record(a, aa), Record(b, ab)) | (Enum(a, aa), Enum(b, ab)) => {
            a == b
                && (aa.is_empty()
                    || ab.is_empty()
                    || (aa.len() == ab.len() && aa.iter().zip(ab).all(|(x, y)| args(x, y))))
        }
        _ => false,
    }
}

/// How many outer layers of a value nothing else holds. A list written out
/// is new, and so is each list written out inside it; a name inside it is
/// not. A copy is new one layer deep, because `copy` shares what it holds.
fn fresh_depth(e: &Expr) -> u32 {
    let least =
        |ds: &mut dyn Iterator<Item = u32>| 1u32.saturating_add(ds.min().unwrap_or(u32::MAX));
    match &e.kind {
        ExprKind::List(items) => least(&mut items.iter().map(fresh_depth)),
        ExprKind::Map(entries) => least(&mut entries.iter().map(|(_, v)| fresh_depth(v))),
        // A number or a text written out holds nothing.
        _ if literal_ty(e).is_some() => u32::MAX,
        _ if is_fresh(e) => 1,
        _ => 0,
    }
}

/// What a built-in type is to an operator.
#[derive(PartialEq, Clone, Copy)]
enum Shape {
    Num,
    Text,
    List,
    /// A built-in type no operator takes: a truth value, `null`, a map.
    Other,
    /// A record or an enum (their operators are their `impl`s), a type
    /// parameter, `Any`.
    Unknown,
}

fn shape(t: &Ty) -> Shape {
    match t {
        Ty::Int | Ty::Float | Ty::Sized(_) => Shape::Num,
        Ty::Text | Ty::Path => Shape::Text,
        Ty::List(_) | Ty::ListView(_) => Shape::List,
        Ty::Bool
        | Ty::Null
        | Ty::Map(_)
        | Ty::KeyMap(..)
        | Ty::Set(_)
        | Ty::Fn(..)
        | Ty::Channel(_) => Shape::Other,
        _ => Shape::Unknown,
    }
}

/// What a value is to cig's arithmetic.
#[derive(Clone, Copy, PartialEq)]
enum Num {
    /// A whole number, certainly.
    Whole,
    /// A whole number or a float.
    Number,
}

/// A function whose guards on its parameters can move to a door.
struct OpenFn {
    /// Where its `pull` starts: the door is written there, on its line.
    at: usize,
    /// Its guards, as statements to take out, as the audit keeps them, and
    /// as the door's text.
    drops: Vec<Resolution>,
    audits: Vec<Resolution>,
    guards: Vec<String>,
    /// What each of those guards tests: the parameter and the type.
    wants: Vec<(String, Ty)>,
    params: Vec<String>,
    /// Written outside every function and block: a name in one of the
    /// lowering's helpers can mean this one.
    top: bool,
    /// A module hands it to whoever uses the module.
    public: bool,
}

/// A dispatcher declared beside the statement that calls a method on a
/// value the checker cannot see.
struct Dispatcher {
    /// Where its text is among the resolutions.
    slot: usize,
    name: String,
    iface: String,
    method: String,
    /// Its parameters after `self`, with the `, ` before them, and without.
    list: String,
    plain: String,
}

/// A check the lowering wrote as a statement: `if not <test of var>
/// { cough _cg_why(var, <type>, "<what>") }`.
struct Guard {
    var: String,
    /// The call of `_cg_fits` in it, where the test is one.
    test: Option<Span>,
    want: Ty,
    what: String,
    span: Span,
    /// Where `_cg_why` is named in it.
    why: Span,
}

impl Guard {
    /// The guard kept for the audit: what it coughs says it was left out.
    fn kept(&self) -> Resolution {
        Resolution::Rename {
            start: self.why.start,
            end: self.why.end,
            text: "_cg_left_out".into(),
        }
    }
}

fn guard_of(s: &Stmt) -> Option<Guard> {
    let Stmt::If {
        branches,
        otherwise: None,
        span,
    } = s
    else {
        return None;
    };
    let [(cond, blk)] = branches.as_slice() else {
        return None;
    };
    let test = match &cond.kind {
        ExprKind::Unary { expr, .. } => matches!(&expr.kind, ExprKind::Call { callee, .. }
            if matches!(&callee.kind, ExprKind::Ident(f) if f == "_cg_fits"))
        .then_some(expr.span),
        _ => None,
    };
    let [Stmt::Cough { value, .. }] = blk.stmts.as_slice() else {
        return None;
    };
    let ExprKind::Call { callee, args } = &value.kind else {
        return None;
    };
    if !matches!(&callee.kind, ExprKind::Ident(f) if f == "_cg_why") || args.len() != 3 {
        return None;
    }
    let ExprKind::Ident(var) = &args[0].kind else {
        return None;
    };
    Some(Guard {
        var: var.clone(),
        test,
        want: decode_test(&args[1])?,
        what: lit_str(&args[2])?,
        span: *span,
        why: callee.span,
    })
}

/// Does a value of static type `found` need no check to be a `want`? `Any`
/// proves nothing, at any depth: a `List<Any>` is not known to be a
/// `List<Int>`. An `Int` is not known to be in a sized number's range.
fn proves(found: &Ty, want: &Ty) -> bool {
    use Ty::*;
    match (found, want) {
        (_, Any) | (Never, _) => true,
        (Any, _) => false,
        (Null, Opt(_)) | (Null, Null) => true,
        (Opt(a), Opt(b)) => proves(a, b),
        (a, Opt(b)) => proves(a, b),
        (Opt(_), _) => false,
        (Int, Int) | (Bool, Bool) => true,
        (Sized(a), Sized(b)) => a == b,
        (Sized(_), Int) => true,
        (Int | Sized(_) | Float, Float) => true,
        (Text | Path, Text | Path) => true,
        (List(a), List(b)) | (Map(a), Map(b)) => proves(a, b),
        (List(a) | ListView(a), ListView(b)) => proves(a, b),
        // The run-time test of a function is of the kind alone.
        (Fn(..), Fn(..)) => true,
        // A `Box<Any>` is not known to be a `Box<Int>`: the test of a record
        // or an enum looks at the parts its arguments are the types of.
        (Record(a, xs), Record(b, ys)) | (Enum(a, xs), Enum(b, ys)) => {
            a == b
                && ys
                    .iter()
                    .enumerate()
                    .all(|(i, y)| proves(xs.get(i).unwrap_or(&Any), y))
        }
        _ => !crate::lower::ty::checks(want),
    }
}

/// Can a value of type `t` be a function?
fn may_be_a_function(t: &Ty) -> bool {
    match t {
        Ty::Any | Ty::Fn(..) | Ty::Param(_) | Ty::Never => true,
        Ty::Opt(t) => may_be_a_function(t),
        _ => false,
    }
}

/// Does the file give the name `type_of` to nothing of its own?
fn type_of_is_cigs(ast: &Program) -> bool {
    let mut cigs = true;
    lint::walk_stmts(
        &ast.body,
        &mut |s| match s {
            Stmt::Declare { name, .. } if name == "type_of" => cigs = false,
            Stmt::For { var, .. } if var == "type_of" => cigs = false,
            Stmt::Pull(f) if f.name == "type_of" || f.params.iter().any(|p| p == "type_of") => {
                cigs = false
            }
            Stmt::Try {
                catch_var: Some(v), ..
            } if v == "type_of" => cigs = false,
            _ => {}
        },
        &mut |_| {},
    );
    let mut packs = true;
    lint::walk_stmts(&ast.body, &mut |_| {}, &mut |e| {
        if let ExprKind::Lambda { params, .. } = &e.kind {
            if params.iter().any(|p| p == "type_of") {
                packs = false;
            }
        }
    });
    cigs && packs
}

/// The wider of two types a name was found to hold. `join` reads an `Any`
/// as fitting anything, so of a `List<Any>` and a `List<Int>` it can give
/// either: the one with the `Any` is the wider.
fn wider(a: &Ty, b: &Ty) -> Ty {
    if has_any(a) && fits(b, a, true) {
        a.clone()
    } else if has_any(b) && fits(a, b, true) {
        b.clone()
    } else {
        join(a, b)
    }
}

/// Is there an `Any` in `t`?
fn has_any(t: &Ty) -> bool {
    match t {
        Ty::Any => true,
        Ty::List(a) | Ty::ListView(a) | Ty::Map(a) | Ty::Set(a) | Ty::Opt(a) | Ty::Channel(a) => {
            has_any(a)
        }
        Ty::KeyMap(a, b) => has_any(a) || has_any(b),
        _ => false,
    }
}

/// Is there an `Any` in `t`, or among the types a record or an enum in it is
/// given? What is written into a `Vector<Any>` may be in a `Vector<Int>`, which
/// is another name for the same one.
fn any_within(t: &Ty) -> bool {
    match t {
        Ty::Any => true,
        Ty::List(a) | Ty::ListView(a) | Ty::Map(a) | Ty::Set(a) | Ty::Opt(a) | Ty::Channel(a) => {
            any_within(a)
        }
        Ty::KeyMap(a, b) => any_within(a) || any_within(b),
        Ty::Record(_, args) | Ty::Enum(_, args) => args.iter().any(any_within),
        _ => false,
    }
}

/// A name, a field or an item, as a message names it.
fn path(e: &Expr) -> Option<String> {
    Some(match &e.kind {
        ExprKind::Ident(n) if !n.contains("__cg_") => n.clone(),
        ExprKind::Int(n) => n.to_string(),
        ExprKind::Member { object, name, .. } => format!("{}.{name}", path(object)?),
        ExprKind::Index { object, index } => {
            let at = path(index).unwrap_or_else(|| "..".to_string());
            format!("{}[{at}]", path(object)?)
        }
        _ => return None,
    })
}

/// How a value goes into a place that holds something, and what is tested of it then.
#[derive(Clone, Copy)]
enum By {
    /// `x = v`: `v`.
    Set,
    /// `x += v`: the sum.
    Result(BinOp),
    /// `xs += ys` of two lists: `ys`. The list it goes into may be long.
    Operand(BinOp),
}

impl By {
    fn of(op: Option<BinOp>, held: &Ty) -> By {
        match op {
            None => By::Set,
            Some(op @ BinOp::Add) if matches!(strip_opt(held), Ty::List(_)) => By::Operand(op),
            Some(op) => By::Result(op),
        }
    }
}

/// Does `t` name a type parameter? No test at run time tells one.
fn names_a_parameter(t: &Ty) -> bool {
    match t {
        Ty::Param(_) => true,
        Ty::List(a) | Ty::ListView(a) | Ty::Map(a) | Ty::Set(a) | Ty::Opt(a) | Ty::Channel(a) => {
            names_a_parameter(a)
        }
        Ty::KeyMap(a, b) => names_a_parameter(a) || names_a_parameter(b),
        Ty::Record(_, args) | Ty::Enum(_, args) => args.iter().any(names_a_parameter),
        _ => false,
    }
}

/// Can a value of type `t` be changed by whoever is handed it?
fn can_be_written(t: &Ty) -> bool {
    matches!(
        strip_opt(t),
        Ty::List(_)
            | Ty::Map(_)
            | Ty::Set(_)
            | Ty::KeyMap(..)
            | Ty::Channel(_)
            | Ty::Record(..)
            | Ty::Enum(..)
    )
}

/// Does `t` name one of the type parameters `gens`?
fn mentions(t: &Ty, gens: &[String]) -> bool {
    match t {
        Ty::Param(n) => gens.contains(n),
        Ty::List(a) | Ty::ListView(a) | Ty::Map(a) | Ty::Set(a) | Ty::Opt(a) | Ty::Channel(a) => {
            mentions(a, gens)
        }
        Ty::KeyMap(a, b) => mentions(a, gens) || mentions(b, gens),
        Ty::Fn(ps, r) => ps.iter().any(|p| mentions(p, gens)) || mentions(r, gens),
        Ty::Record(_, args) | Ty::Enum(_, args) => args.iter().any(|a| mentions(a, gens)),
        _ => false,
    }
}

/// A value nothing else holds: a list or map written out, or what a method
/// that makes a new list gives back (`a.copy()`).
fn is_fresh(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::List(_) | ExprKind::Map(_) => true,
        ExprKind::Call { callee, .. } => {
            matches!(&callee.kind, ExprKind::Ident(f) if f == "_cg_set_new" || f == "_cg_set_of")
        }
        ExprKind::Binary {
            op: BinOp::Range, ..
        } => true,
        ExprKind::Method {
            name, safe: false, ..
        } => matches!(
            name.as_str(),
            "copy"
                | "map"
                | "filter"
                | "slice"
                | "unique"
                | "flatten"
                | "zip"
                | "enumerate"
                | "chunks"
                | "keys"
                | "values"
                | "entries"
        ),
        _ => false,
    }
}

fn same_ty(a: &Ty, b: &Ty) -> bool {
    !matches!(a, Ty::Any) && !matches!(b, Ty::Any) && assignable(a, b) && assignable(b, a)
}

/// The least type both fit in; `Any` when there is none.
fn join(a: &Ty, b: &Ty) -> Ty {
    match (a, b) {
        (Ty::Null, Ty::Null) => Ty::Null,
        (Ty::Null, Ty::Opt(_)) => b.clone(),
        (Ty::Opt(_), Ty::Null) => a.clone(),
        (Ty::Null, Ty::Any) | (Ty::Any, Ty::Null) => Ty::Any,
        (Ty::Null, t) | (t, Ty::Null) => Ty::Opt(Box::new(t.clone())),
        (Ty::Any, _) | (_, Ty::Any) => Ty::Any,
        _ => match (fits(a, b, true), fits(b, a, true)) {
            (true, true) => says_less(a, b),
            (true, false) => b.clone(),
            (false, true) => a.clone(),
            (false, false) => Ty::Any,
        },
    }
}

/// Of two types that fit each other, `Any` wherever either has it. A `Map<Any>` fits a
/// `Map<Text>` as well as the other way, and `[{a: "x", b: [1]}, {a: "y"}]` is no list of maps
/// of texts.
fn says_less(a: &Ty, b: &Ty) -> Ty {
    use Ty::*;
    let of = |x: &Ty, y: &Ty| Box::new(says_less(x, y));
    let all = |xs: &[Ty], ys: &[Ty]| xs.iter().zip(ys).map(|(x, y)| says_less(x, y)).collect();
    match (a, b) {
        (Any, _) | (_, Any) => Any,
        (List(x), List(y)) => List(of(x, y)),
        (ListView(x), ListView(y)) => ListView(of(x, y)),
        (Map(x), Map(y)) => Map(of(x, y)),
        (Set(x), Set(y)) => Set(of(x, y)),
        (Channel(x), Channel(y)) => Channel(of(x, y)),
        (Opt(x), Opt(y)) => match says_less(x, y) {
            Any => Any,
            t => Opt(Box::new(t)),
        },
        (KeyMap(k, v), KeyMap(l, w)) => KeyMap(of(k, l), of(v, w)),
        (Record(n, xs), Record(m, ys)) if n == m && xs.len() == ys.len() => {
            Record(n.clone(), all(xs, ys))
        }
        (Enum(n, xs), Enum(m, ys)) if n == m && xs.len() == ys.len() => {
            Enum(n.clone(), all(xs, ys))
        }
        _ => b.clone(),
    }
}

fn unify(pat: &Ty, act: &Ty, gens: &[String], b: &mut HashMap<String, Ty>) {
    match (pat, act) {
        (Ty::Param(n), _) if gens.contains(n) => {
            let t = match b.get(n) {
                Some(old) => join(old, act),
                None => act.clone(),
            };
            b.insert(n.clone(), t);
        }
        (Ty::Opt(p), Ty::Opt(a)) => unify(p, a, gens, b),
        (Ty::Opt(_), Ty::Null) => {}
        (Ty::Opt(p), a) => unify(p, a, gens, b),
        (Ty::List(p), Ty::List(a))
        | (Ty::ListView(p), Ty::List(a))
        | (Ty::ListView(p), Ty::ListView(a))
        | (Ty::Map(p), Ty::Map(a))
        | (Ty::Channel(p), Ty::Channel(a)) => unify(p, a, gens, b),
        (Ty::Fn(pp, pr), Ty::Fn(ap, ar)) => {
            for (p, a) in pp.iter().zip(ap) {
                unify(p, a, gens, b);
            }
            unify(pr, ar, gens, b);
        }
        (Ty::Record(n, pa), Ty::Record(m, aa)) | (Ty::Enum(n, pa), Ty::Enum(m, aa)) if n == m => {
            for (p, a) in pa.iter().zip(aa) {
                unify(p, a, gens, b);
            }
        }
        _ => {}
    }
}

/// Replace the call's own type parameters; unbound ones become `Any`.
fn subst(t: &Ty, gens: &[String], b: &HashMap<String, Ty>) -> Ty {
    let go = |t: &Ty| subst(t, gens, b);
    match t {
        Ty::Param(n) if gens.contains(n) => b.get(n).cloned().unwrap_or(Ty::Any),
        Ty::List(a) => Ty::List(Box::new(go(a))),
        Ty::ListView(a) => Ty::ListView(Box::new(go(a))),
        Ty::Map(a) => Ty::Map(Box::new(go(a))),
        Ty::Opt(a) => match go(a) {
            Ty::Opt(i) => Ty::Opt(i),
            Ty::Any => Ty::Any,
            o => Ty::Opt(Box::new(o)),
        },
        Ty::Channel(a) => Ty::Channel(Box::new(go(a))),
        Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(go).collect(), Box::new(go(r))),
        Ty::Record(n, a) => Ty::Record(n.clone(), a.iter().map(go).collect()),
        Ty::Enum(n, a) => Ty::Enum(n.clone(), a.iter().map(go).collect()),
        o => o.clone(),
    }
}

fn lit_str(e: &Expr) -> Option<String> {
    if let ExprKind::Str(parts) = &e.kind {
        let mut s = String::new();
        for p in parts {
            match p {
                StrPiece::Lit(l) => s.push_str(l),
                _ => return None,
            }
        }
        Some(s)
    } else {
        None
    }
}

/// The arguments `args` of a type, by the names of its parameters; a
/// parameter with no argument written is `Any`.
fn given(gens: &[String], args: &[Ty]) -> HashMap<String, Ty> {
    gens.iter()
        .enumerate()
        .map(|(i, g)| (g.clone(), args.get(i).cloned().unwrap_or(Ty::Any)))
        .collect()
}

/// Read a runtime descriptor (`{k: "list", of: {k: "int"}}`) back into a type.
fn decode(e: &Expr) -> Option<Ty> {
    decoded(e, &Ty::Any)
}

/// [`decode`], for the value a test is of. All a descriptor says of a function
/// is that it is one, which is no type to call it by, and is what the test asks.
fn decode_test(e: &Expr) -> Option<Ty> {
    decoded(e, &Ty::Fn(Vec::new(), Box::new(Ty::Any)))
}

fn decoded(e: &Expr, function: &Ty) -> Option<Ty> {
    let ExprKind::Map(entries) = &e.kind else {
        return None;
    };
    let get = |k: &str| {
        entries.iter().find_map(|(key, v)| match key {
            MapKey::Static(s) if s == k => Some(v),
            _ => None,
        })
    };
    let part = |e: &Expr| decoded(e, function).unwrap_or(Ty::Any);
    let inner = || get("of").map_or(Ty::Any, part);
    let name = || get("name").and_then(lit_str).unwrap_or_default();
    // What a generic record or enum is of (`Box<Int>`).
    let args = || match get("args").map(|a| &a.kind) {
        Some(ExprKind::List(items)) => items.iter().map(part).collect(),
        _ => Vec::new(),
    };
    Some(match lit_str(get("k")?)?.as_str() {
        "int" => Ty::Int,
        "float" => Ty::Float,
        "text" => Ty::Text,
        "bool" => Ty::Bool,
        "null" => Ty::Null,
        "list" => Ty::List(Box::new(inner())),
        "map" => Ty::Map(Box::new(inner())),
        "opt" => match inner() {
            Ty::Any => Ty::Any,
            t => Ty::Opt(Box::new(t)),
        },
        "record" => Ty::Record(name(), args()),
        "enum" => Ty::Enum(name(), args()),
        "sized" => SizedInt::ALL
            .iter()
            .find(|(n, _)| *n == name())
            .map(|(_, s)| Ty::Sized(*s))
            .unwrap_or(Ty::Any),
        "fn" => function.clone(),
        _ => Ty::Any,
    })
}

// ---------------------------------------------------------------- state

#[derive(Clone)]
struct Var {
    /// The type here (narrowed inside an `if x != null`).
    ty: Ty,
    /// The type it was declared (or widened) to.
    declared: Ty,
    mutable: bool,
    /// Written by the programmer (a binding in `Program::bindings`, a typed
    /// parameter): assignments are checked against it.
    annotated: bool,
    /// Somebody wrote its type: on the name, or on what it is a part of (`for
    /// row in rows` over a `rows: List<List<Int>>`). What goes into it is held to
    /// that. What goes into a list whose type the checker only found is not:
    /// nobody asked for a `List<Int>`.
    said: bool,
    /// What a `stick` folds to when the checker can see its whole value
    /// (`stick n = 250`, `stick m = n + 10`): the number it always is.
    konst: Option<i64>,
    /// Where a `roll` with no written type is declared (0 for any other
    /// name): what a later assignment widens it to is kept under it.
    decl: usize,
    /// A copy a null check made in an inner scope, not the name's own entry.
    narrowed: bool,
    /// The `stick` this name is another name for a part of (`roll row =
    /// g[0]`, `for row in g`): a write through it would change the `stick`.
    stick_of: Option<String>,
    /// What it holds is what its type says: it was checked on its way in, or
    /// every value it was given came from checked code the checker followed.
    proven: bool,
    /// The name was something else's before this line: another variable's, a
    /// function's or a built-in's.
    hides: bool,
    /// Which value it holds: a new number where it is declared and wherever
    /// it may have been assigned.
    version: u64,
    /// A `stick` declared `a % d`: the two names, and which value each held.
    rem: Option<(String, u64, String, u64)>,
    /// What a `stick` typed `Any` is proven to hold all the same: the result
    /// of a function that writes none.
    made: Option<Ty>,
    /// A parameter of a `pull` that is itself a function: where the `pull` is
    /// declared, and how far along the parameter is ([`Doubt`]).
    param_of: Option<(usize, usize)>,
}

/// Is `t`, what a function handed for a parameter gives, a type parameter of the
/// function it is handed to, and nothing else? Then that one knows nothing of
/// what comes back, and does nothing but hand it on.
fn unread<'g>(t: &Ty, gens: &'g [String]) -> Option<&'g String> {
    match strip_opt(t) {
        Ty::Param(p) => gens.iter().find(|g| **g == p),
        _ => None,
    }
}

/// Where a value is written.
struct To {
    /// The text of it, where that says the same behind the value as in front of it
    /// ([`Ck::plain_text`]).
    text: Option<String>,
    /// Somebody wrote the type of what it is in ([`Var::said`]).
    said: bool,
    /// As a message names it.
    shown: String,
    /// Where the statement starts.
    at: usize,
    /// `op=`, and which.
    by: Option<BinOp>,
}

/// Which program a test in front of a write is for.
#[derive(Clone, Copy)]
enum Test {
    /// One that runs, whether or not the program leaves its proven checks out.
    Real,
    /// The audit: the value is proven, and the test must not fail.
    Audit,
}

/// What a method puts its arguments into.
struct Into {
    /// As a message says it: `` `xs` ``.
    shown: String,
    /// Somebody wrote its type ([`Var::said`]).
    said: bool,
    /// Its text, where the call is a statement of its own and the text says the
    /// same wherever it stands in that statement: a name, a field, an item.
    text: Option<String>,
    /// Is that text a name and no more?
    name: bool,
}

/// The names a block's own statements bring.
struct Names {
    /// The scope they go into.
    scope: usize,
    /// What a `stick`, a `roll` or a `chain` further down declares.
    coming: HashSet<String>,
    /// Its functions, by where each `pull` starts: they are there from the
    /// block's first statement on.
    pulls: HashMap<String, usize>,
}

struct FnCtx {
    name: String,
    /// Where a function of the file's is declared: nothing for a `pack`.
    at: Option<usize>,
    ret: Option<Ty>,
    coughs: Vec<Ty>,
    try_depth: usize,
    /// The ways out met so far, in a function whose result is being found.
    outs: Option<Vec<Out>>,
}

struct Ck<'a> {
    prog: &'a types::Program,
    original: &'a dyn Fn(usize) -> usize,
    diags: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
    resolutions: Vec<Resolution>,
    /// The file as written, when the caller gave it.
    source: &'a str,
    /// The lowered text the tree was read from: spans are places in it.
    text: &'a str,
    /// The strength this file is held to (None = unknown, apply the base
    /// rules). D2 (`stick` deeply immutable) applies at medium and above.
    strength: Option<Strength>,
    /// Every layer choice, for `cigar explain --layers`.
    layers: Vec<LayerNote>,
    /// How many `burn` blocks enclose the statement being checked.
    burn_depth: usize,
    /// The value of a `stick` or `roll` whose arithmetic a statement guard
    /// checks, so it is not wrapped as well.
    guarded: Option<(usize, usize)>,
    /// The end of the statement being checked.
    stmt_end: Option<usize>,
    /// The expression that is a statement of its own (`xs.push(v)`): where it
    /// starts and ends.
    alone_at: Option<(usize, usize)>,
    /// The method being called puts what it is given into what it is called on:
    /// that, and whether somebody wrote its type.
    into: Option<Into>,
    /// Helpers declared in place so far.
    locals: usize,
    /// The argument types of the last call `apply` checked.
    last_args: Vec<Ty>,
    /// What the last call `apply` checked bound each type parameter to.
    last_binds: HashMap<String, Ty>,
    /// What the last call's type parameters are proven to be ([`Ck::told`]).
    last_told: HashMap<String, Ty>,
    /// The name read now is what is called, not a value (its place).
    callee: Option<usize>,
    /// The type parameters of the functions being checked and their bounds
    /// (#38), innermost last.
    bounds: Vec<HashMap<String, Vec<String>>>,
    /// How deep `impl` selection is in checking the bounds of generic
    /// `impl`s (an `impl<T: Show> Show for T` would ask itself forever).
    selecting: std::cell::Cell<usize>,
    scopes: Vec<HashMap<String, Var>>,
    /// The blocks around, outermost first: what each brings by its own
    /// statements.
    blocks: Vec<Names>,
    /// Where the scopes of the function being read start: a `pull`'s or a
    /// function value's, whichever is nearest, and the nearest `pull`'s.
    own_from: usize,
    pull_from: usize,
    fns: HashMap<String, types::FnSig>,
    impl_self: HashMap<String, Ty>,
    /// The functions of the `impl`s written for one type (no type parameter
    /// of the `impl` or of the method, and not the prelude's): their guards
    /// can move to a door, as any function's can.
    impl_open: HashSet<String>,
    /// Those of them a module writes (#68): this file's text does not hold
    /// the function, and reaches it by its door.
    impl_far: HashSet<String>,
    /// The method calls whose value is what one `impl`'s function gave back
    /// under a declared result, by where each is written.
    static_ret: HashSet<(usize, usize)>,
    /// The variants made with every part proven or checked where it is
    /// given, by where each is written: such a value is the whole enum.
    whole: HashMap<(usize, usize), Ty>,
    /// The calls of `exit` that are cig's where they stand: by where each is
    /// written. A file's own `exit` comes back like any function.
    exits: HashSet<usize>,
    /// What the functions that write no result are proven to give, as the
    /// pass before this one found it; the functions it can be found for;
    /// and each one's ways out as this pass meets them, with whether its
    /// body always ends in one.
    results: HashMap<usize, Ty>,
    deciding: HashSet<usize>,
    ways: HashMap<usize, (Vec<Out>, bool)>,
    /// The records made with a part the checker could not prove and could
    /// write no check for, by where each is written.
    loose: HashSet<(usize, usize)>,
    /// What each call of a function with type parameters gives, where the call
    /// and the function are proven ([`Ck::sound_call`]). A parameter no
    /// argument told is a [`Ty::Never`]: whatever is made without knowing it
    /// is right for any.
    given: HashMap<(usize, usize), Ty>,
    /// The dispatchers declared beside a statement.
    dispatchers: Vec<Dispatcher>,
    ctx: Vec<FnCtx>,
    /// Names a closure written so far assigns to: a call may run it, so a
    /// null check on one does not outlast a call.
    closure_assigned: HashSet<String>,
    /// Names the file's own statements assign, outside every function: a
    /// function body can run after any of them.
    top_assigned: HashSet<String>,
    /// What each function being checked assigns, at any depth: a function
    /// value written in it can run after any of them.
    fn_assigned: Vec<HashSet<String>>,
    /// Set for the statement that is an arm of a lowered `match`, and read
    /// back as whether the arm's path ended.
    arm: Option<bool>,
    /// The type of each `roll` with no written type that an earlier pass saw
    /// an assignment widen, by where it is declared.
    seeds: HashMap<usize, Ty>,
    /// What this pass saw widened.
    widened: HashMap<usize, Ty>,
    /// The `roll` a method call writes into, for the call being applied.
    soft: Option<(usize, Option<Ty>)>,
    /// The parameter types a `pack` about to be read takes from where it is
    /// written.
    pack_params: Option<Vec<Option<Ty>>>,
    /// And the types of the values it is only ever called with, where that is
    /// proven.
    pack_proven: Option<Vec<Ty>>,
    /// The method called next calls what it is handed with the items of a list
    /// that is proven to be what its type says.
    with_items: bool,
    /// Which parameters of the function called next are honest
    /// ([`Doubt::Called`]).
    honest: Vec<bool>,
    /// Where a parameter that is a function is named without anybody getting
    /// to call it: handed on to an honest one, or looked at by a check.
    handed: HashSet<usize>,
    /// What each function of the file writes (#22 D2).
    effects: crate::effects::Table,
    /// Each `roll` nobody typed that became `Any`: where it is declared in
    /// the lowered text, and what to say (`W1230`).
    any_rolls: Vec<(usize, Diagnostic)>,
    /// The statements whose name holds a part of a named value.
    parts: HashMap<usize, String>,
    /// The static type of the value the binding being read was given, before
    /// its declared type.
    last_found: Option<Ty>,
    /// By name: the type of the value a binding was just given, and whether
    /// the value is proven. Read by the guard written right after it.
    entered: HashMap<String, (Ty, bool)>,
    /// Checks left out, and the doors: see [`Output::elide`].
    elide: Vec<Resolution>,
    /// See [`Output::audit`].
    audit: Vec<Resolution>,
    /// See [`Output::kept`].
    kept: Vec<Resolution>,
    /// The last number given to a name's state: a name gets a new one where
    /// it is declared and wherever it may be assigned.
    versions: u64,
    /// See [`Output::keeps_checks`] and [`Output::unsafe_at`].
    unsafe_writes: bool,
    unsafe_at: Vec<usize>,
    /// Every place a function with guards is named: its name, the place, and
    /// whether whoever is there is not checked against its signature.
    fn_uses: Vec<(String, usize, usize, bool)>,
    /// The functions whose parameter guards can move to a door.
    open_fns: HashMap<String, OpenFn>,
    /// Functions that keep their guards: one is named where no edit can be
    /// made, or two share the name.
    blocked: HashSet<String>,
    /// Where the parameter guards of the open functions start.
    param_guards: HashSet<usize>,
    /// The file gives the name `type_of` to nothing: a plain type's check
    /// can be written out.
    quick: bool,
    /// The `roll`s with no written type that an earlier pass saw given a
    /// value it could not prove, by declaration; and what this pass saw.
    doubted: HashSet<Doubt>,
    doubts: HashSet<Doubt>,
    /// The writes into what nobody else has.
    alone: &'a alone::Alone,
    /// The function values, by where they start, that are handed to a call which
    /// keeps none of them.
    stays: HashSet<usize>,
    /// What was asked about and not in doubt then.
    believed: RefCell<HashSet<Doubt>>,
    /// What each `pack` written so far is proven to give, by where it starts.
    packs_give: HashMap<usize, Ty>,
    /// The functions with a door beside them.
    with_doors: HashSet<String>,
    /// The functions of other files that `use` named here: where the statement
    /// that binds each ends, and the name of its module.
    brought: HashMap<String, (usize, String)>,
    /// The ones that are called past their door.
    past_doors: BTreeSet<String>,
    /// Where a function of the file is named for a parameter that is only called
    /// with what is proven to be of the types it takes: it goes itself, and not
    /// its door.
    straight: HashSet<usize>,
    seen: HashSet<(&'static str, usize, usize)>,
    /// The types found, for a compiler ([`known`]).
    known: known::Known,
}

impl<'a> Ck<'a> {
    fn new(
        prog: &'a types::Program,
        original: &'a dyn Fn(usize) -> usize,
        alone: &'a alone::Alone,
    ) -> Self {
        let mut fns = HashMap::new();
        for s in prog.fns.values() {
            fns.insert(s.name.clone(), s.clone());
        }
        let mut impl_self = HashMap::new();
        let mut impl_open = HashSet::new();
        let mut impl_far = HashSet::new();
        for im in &prog.impls {
            for m in &im.methods {
                let n = types::impl_fn_name(&im.interface, &im.for_ty, &m.name);
                impl_self.insert(n.clone(), im.for_ty.clone());
                if im.generics.is_empty() && !im.builtin && m.generics.is_empty() {
                    impl_open.insert(n.clone());
                    if im.module.is_some() {
                        impl_far.insert(n.clone());
                    }
                }
                let mut s = m.clone();
                for p in s.params.iter_mut() {
                    if p.name == "self" && p.ty.is_none() {
                        p.ty = Some(im.for_ty.clone());
                    }
                }
                fns.entry(n).or_insert(s);
            }
        }
        Ck {
            prog,
            original,
            diags: vec![],
            warnings: vec![],
            resolutions: vec![],
            source: "",
            text: "",
            strength: None,
            layers: vec![],
            burn_depth: 0,
            guarded: None,
            stmt_end: None,
            alone_at: None,
            into: None,
            locals: 0,
            last_args: Vec::new(),
            last_binds: HashMap::new(),
            last_told: HashMap::new(),
            callee: None,
            bounds: Vec::new(),
            selecting: std::cell::Cell::new(0),
            scopes: vec![],
            blocks: vec![],
            own_from: 0,
            pull_from: 0,
            fns,
            impl_self,
            impl_open,
            impl_far,
            static_ret: HashSet::new(),
            whole: HashMap::new(),
            exits: HashSet::new(),
            results: HashMap::new(),
            deciding: HashSet::new(),
            ways: HashMap::new(),
            loose: HashSet::new(),
            given: HashMap::new(),
            dispatchers: Vec::new(),
            ctx: vec![],
            closure_assigned: HashSet::new(),
            top_assigned: HashSet::new(),
            seeds: HashMap::new(),
            widened: HashMap::new(),
            soft: None,
            pack_params: None,
            pack_proven: None,
            with_items: false,
            honest: Vec::new(),
            handed: HashSet::new(),
            effects: crate::effects::Table::default(),
            any_rolls: Vec::new(),
            parts: HashMap::new(),
            last_found: None,
            entered: HashMap::new(),
            elide: Vec::new(),
            audit: Vec::new(),
            kept: Vec::new(),
            versions: 0,
            unsafe_writes: false,
            unsafe_at: Vec::new(),
            fn_uses: Vec::new(),
            open_fns: HashMap::new(),
            blocked: HashSet::new(),
            param_guards: HashSet::new(),
            quick: true,
            doubted: HashSet::new(),
            doubts: HashSet::new(),
            alone,
            stays: HashSet::new(),
            believed: RefCell::new(HashSet::new()),
            packs_give: HashMap::new(),
            straight: HashSet::new(),
            with_doors: HashSet::new(),
            brought: HashMap::new(),
            past_doors: BTreeSet::new(),
            fn_assigned: Vec::new(),
            arm: None,
            seen: HashSet::new(),
            known: known::Known::default(),
        }
    }

    // ------------------------------------------------------ diagnostics

    fn push(
        &mut self,
        code: &'static str,
        msg: String,
        span: Option<Span>,
        at: Option<At>,
        hint: Option<String>,
    ) {
        let (s, e) = match (span, at) {
            (Some(sp), _) => ((self.original)(sp.start), (self.original)(sp.end)),
            (None, Some(a)) => (a.start, a.end),
            _ => (0, 0),
        };
        if !self.seen.insert((code, s, e)) {
            return;
        }
        let mut d = Diagnostic::new(Kind::Check, msg);
        d.code = code;
        d.hint = hint;
        let (line, col) = span.map(|sp| (sp.line, sp.col)).unwrap_or((0, 0));
        d.span = Some(Span::new(s, e.max(s), line, col));
        if line > 0 {
            d.line = Some(line);
            d.col = Some(col);
        }
        self.diags.push(d);
    }

    fn err(&mut self, code: &'static str, msg: String, span: Span, hint: Option<String>) {
        self.push(code, msg, Some(span), None, hint);
    }

    /// A helper declared at the end of the statement being checked, so what
    /// it coughs is reported on that statement's line. `pull` is its whole
    /// text, given its name.
    fn local(&mut self, pull: impl FnOnce(&str) -> String) -> Option<String> {
        let end = self.stmt_end?;
        self.locals += 1;
        let name = format!("__cg_l{}", self.locals);
        let text = format!("; {}", pull(&name));
        self.resolutions.push(Resolution::Insert { at: end, text });
        Some(name)
    }

    /// Check, when the program runs, that `e` fits `t`; a value that does not
    /// coughs on this statement's line.
    fn check_here(&mut self, e: &Expr, t: &Ty, what: &str) {
        self.check_at(e, t, what, false);
    }

    /// `check_here`. With `later`, the check is one that only stands in for
    /// a guard the function has when its guards stay: it goes with the edits
    /// that take those out. False when no check could be written.
    fn check_at(&mut self, e: &Expr, t: &Ty, what: &str, later: bool) -> bool {
        let Some(end) = self.stmt_end else {
            return false;
        };
        self.locals += 1;
        let f = format!("__cg_l{}", self.locals);
        let by = |guard: String| {
            [
                Resolution::Insert {
                    at: end,
                    text: format!("; pull {f}(v) {{ {guard}; snuff v }}"),
                },
                Resolution::Wrap {
                    start: e.span.start,
                    end: e.span.end,
                    pre: format!("{f}("),
                    post: ")".into(),
                },
            ]
        };
        let whole = by(self.whole_guard("v", t, what));
        self.audit.extend(whole.iter().cloned());
        self.elide.extend(whole);
        if !later {
            let named = crate::lower::guard_with("v", t, what, self.quick);
            self.kept.extend(by(named));
        }
        true
    }

    /// Did somebody write the type of what is at `e`, a list or a map that
    /// something goes into? A name's is written with it, a field's with its record,
    /// what a function gives with the function, and an item's is that of what it is
    /// in. Of any other the checker has only found the type, and nothing is asked of
    /// what goes in there that nobody asked for.
    fn said(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Ident(n) => !self.unsure(n) && self.find_var(n).is_some_and(|v| v.said),
            ExprKind::Index { object, .. } => self.said(object),
            ExprKind::Member { object, .. } => {
                matches!(self.path_ty(object), Some(Ty::Record(..))) || self.said(object)
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Ident(f) if self.find_var(f).is_none() && !self.unsure(f) => self
                    .fn_named(f)
                    .is_some_and(|s| s.ret.is_some() && s.generics.is_empty()),
                _ => false,
            },
            ExprKind::Method { .. } => {
                use fixed::Gives::*;
                self.fixed_of(e).is_some_and(|(row, on, _)| {
                    let its = matches!(
                        row.gives,
                        ItsItems | ItsValues | AnItem | AnItemOrNull | AValueOrNull
                    );
                    its && on.is_some_and(|on| self.said(on))
                })
            }
            _ => false,
        }
    }

    /// The text of `e`, where that says the same wherever it stands in its
    /// statement and nothing the types decide is written into it: a name, a field, an
    /// item or a key told by one of these, a number or a text.
    fn plain_text(&self, e: &Expr) -> Option<&'a str> {
        let text = self.text_at(e.span);
        (self.is_plain(e) && !text.is_empty() && !text.contains('\n')).then_some(text)
    }

    fn is_plain(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Ident(n) => self.find_var(n).is_some(),
            ExprKind::Int(_) => true,
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => matches!(expr.kind, ExprKind::Int(_)),
            ExprKind::Str(parts) => !parts.iter().any(|p| matches!(p, StrPiece::Expr(_))),
            ExprKind::Member {
                object,
                safe: false,
                ..
            } => {
                let of = self.path_ty(object);
                matches!(of, Some(Ty::Record(..) | Ty::Map(_))) && self.is_plain(object)
            }
            ExprKind::Index { object, index } => {
                let of = self.path_ty(object);
                matches!(of, Some(Ty::List(_) | Ty::Map(_)))
                    && self.is_plain(object)
                    && self.is_plain(index)
            }
            _ => false,
        }
    }

    /// Can working out `e` run a function of the file's, which could give a name
    /// another value?
    fn may_run_the_files(&self, e: &Expr) -> bool {
        let mut may = false;
        lint::walk_expr(e, &mut |_| {}, &mut |x| match &x.kind {
            ExprKind::Call { callee, .. } => {
                may |= !matches!(&callee.kind, ExprKind::Ident(f) if self.is_cigs(f));
            }
            ExprKind::Method { receiver, .. } => {
                may |= !matches!(&receiver.kind, ExprKind::Ident(m)
                    if self.is_cigs(m) && stdlib::is_module(m));
            }
            ExprKind::Pipe { .. } | ExprKind::Lambda { .. } => may = true,
            _ => {}
        });
        may
    }

    /// What goes into `e`, as a message names it.
    fn shown_into(&self, e: &Expr) -> String {
        match path(e) {
            Some(p) => format!("what goes into `{p}`"),
            None => "what goes in".to_string(),
        }
    }

    /// These edits go into a program that leaves its proven checks out, and into one
    /// that keeps every check, so that both stop at the same line. `by` makes them of
    /// the test as each of the two has it: of the whole value, or of a record by its
    /// name.
    fn tested(
        &mut self,
        (var, want, what): (&str, &Ty, &str),
        by: impl Fn(String) -> Vec<Resolution>,
    ) {
        let whole = by(self.whole_guard(var, want, what));
        self.audit.extend(whole.iter().cloned());
        self.elide.extend(whole);
        let named = crate::lower::guard_with(var, want, what, self.quick);
        self.kept.extend(by(named));
    }

    /// `value` goes into `to`, by the statement that starts at `at`, and is tested
    /// before it is there: `to = v` is `stick t = v; <test of t>; to = t`, and `to += v`
    /// tests the sum. The value is worked out first and then where it goes, as cig does
    /// it. An error leaves what was there, for whoever catches it and reads on.
    /// `false` where the statement is not one that can be written so.
    fn test_then_set(
        &mut self,
        (to, by): (&str, By),
        (want, what): (&Ty, &str),
        at: usize,
        value: &Expr,
        how: Test,
    ) -> bool {
        let sign = match by {
            By::Set => "=".to_string(),
            By::Result(op) | By::Operand(op) => format!("{}=", op.symbol()),
        };
        // Up to the sign. What stands behind it stays, a line break too.
        let head = self.text.get(at..value.span.start).unwrap_or("");
        let rest = head
            .strip_prefix(to)
            .and_then(|r| r.trim_start_matches(' ').strip_prefix(sign.as_str()));
        let Some(rest) = rest.filter(|r| r.trim().is_empty()) else {
            return false;
        };
        let signed = at + head.len() - rest.len();
        self.locals += 1;
        let (t, v) = (
            format!("__cg_t{}", self.locals),
            format!("__cg_a{}", self.locals),
        );
        let edits = |guard: String| {
            let (first, then) = match by {
                By::Set => (&t, format!("; {guard}; {to} = {t}")),
                By::Operand(_) => (&t, format!("; {guard}; {to} {sign} {t}")),
                By::Result(op) => {
                    let result = format!("stick {t} = {to} {} {v}", op.symbol());
                    (&v, format!("; {result}; {guard}; {to} = {t}"))
                }
            };
            vec![
                Resolution::Rename {
                    start: at,
                    end: signed,
                    text: format!("stick {first} ="),
                },
                Resolution::Insert {
                    at: value.span.end,
                    text: then,
                },
            ]
        };
        match how {
            Test::Real => self.tested((&t, want, what), edits),
            Test::Audit => {
                let guard = crate::lower::guard_with(&t, want, what, self.quick);
                let guard = guard.replace("_cg_why(", "_cg_left_out(");
                self.audit.extend(edits(guard));
            }
        }
        true
    }

    /// The same for the last argument of a method that puts it into what it is called
    /// on, where the call is a statement: `xs.push(v)` is `stick t = v; <test of t>;
    /// xs.push(t)`. What stands in front of it is worked out before it, as cig does.
    fn test_then_call(
        &mut self,
        into: &Into,
        args: &[Expr],
        call: Span,
        (want, what): (&Ty, &str),
    ) -> bool {
        let (Some(on), Some((value, before))) = (into.text.as_deref(), args.split_last()) else {
            return false;
        };
        let texts: Option<Vec<&str>> = before.iter().map(|a| self.plain_text(a)).collect();
        let Some(texts) = texts else {
            return false;
        };
        // Up to what opens in front of the value, or parts it from the one before. What
        // stands behind that stays, a line break too.
        let head = self.text.get(call.start..value.span.start).unwrap_or("");
        let head = head.trim_end();
        let name = head
            .strip_prefix(on)
            .and_then(|r| r.trim_start().strip_prefix('.'))
            .and_then(|r| r.split_once('('));
        let Some((name, rest)) = name else {
            return false;
        };
        let given: Vec<&str> = rest.split(',').map(str::trim).collect();
        let as_written = given
            .split_last()
            .is_some_and(|(last, given)| last.is_empty() && given.iter().eq(texts.iter()));
        if head.contains('\n') || !as_written {
            return false;
        }
        self.locals += 1;
        let k = self.locals;
        let t = format!("__cg_t{k}");
        // A name is the same list before and after the value is worked out, unless a
        // function of the file's runs meanwhile.
        let (mut first, mut on, mut each) = (String::new(), on.to_string(), Vec::new());
        if !into.name || self.may_run_the_files(value) {
            first = format!("stick __cg_o{k} = {on}; ");
            on = format!("__cg_o{k}");
        }
        for (i, (a, text)) in before.iter().zip(&texts).enumerate() {
            if matches!(a.kind, ExprKind::Int(_) | ExprKind::Str(_)) {
                each.push(text.to_string());
            } else {
                first.push_str(&format!("stick __cg_a{k}_{i} = {text}; "));
                each.push(format!("__cg_a{k}_{i}"));
            }
        }
        each.push(t.clone());
        let (name, open) = (name.trim().to_string(), call.start + head.len());
        let edits = |guard: String| {
            vec![
                Resolution::Rename {
                    start: call.start,
                    end: open,
                    text: format!("{first}stick {t} = "),
                },
                Resolution::Insert {
                    at: value.span.end,
                    text: format!("; {guard}; {on}.{name}({}", each.join(", ")),
                },
            ]
        };
        self.tested((&t, want, what), edits);
        true
    }

    /// A value that is proven goes into something typed: no test of it is written, and
    /// the audit holds the proof to that.
    fn proven_in(&mut self, e: &Expr, want: &Ty, what: &str) {
        let Some(end) = self.stmt_end.filter(|_| told(want)) else {
            return;
        };
        self.locals += 1;
        let f = format!("__cg_l{}", self.locals);
        let guard = crate::lower::guard_with("v", want, what, self.quick);
        let guard = guard.replace("_cg_why(", "_cg_left_out(");
        self.audit.push(Resolution::Insert {
            at: end,
            text: format!("; pull {f}(v) {{ {guard}; snuff v }}"),
        });
        self.audit.push(Resolution::Wrap {
            start: e.span.start,
            end: e.span.end,
            pre: format!("{f}("),
            post: ")".into(),
        });
    }

    /// Is what `op=` leaves in a place that holds a `held` proven to be one, by what
    /// cig's arithmetic makes of the two? A number with anything is a number, or an
    /// error of cig's, but for `*`: `2 * "ab"` is a text. A whole number stays one with a
    /// whole one, but for `/`, which gives a whole number only where it divides exactly. A
    /// text takes a text alone. (`tests/fixed.rs` asks cig.)
    fn stays_a(&self, held: &Ty, op: BinOp, value: &Expr, vt: &Ty) -> bool {
        match (strip_opt(held), op) {
            (Ty::Float, BinOp::Mul) => self.proven_value(value, vt, &Ty::Float),
            (Ty::Any | Ty::Float, _) => true,
            (Ty::Text | Ty::Path, BinOp::Add) => true,
            // What a `T` is, both are: two of one kind.
            (t @ (Ty::Int | Ty::Param(_)), BinOp::Add | BinOp::Sub | BinOp::Mul) => {
                self.proven_value(value, vt, &t)
            }
            (l @ Ty::List(_), BinOp::Add) => self.proven_value(value, vt, &l),
            _ => false,
        }
    }

    /// `_cg_show(v)`, which the lowering writes wherever a file with a record in it
    /// shows something, looks for one in `v`. A value that is proven to be a text, a
    /// number or a truth value has none: cig shows it by itself. The audit keeps the
    /// call, so both have to print the same.
    fn shown_plainly(&mut self, callee: &Expr, v: &Expr, found: &Ty, call: Span) {
        let plain = |t: &Ty| {
            matches!(
                strip_opt(t),
                Ty::Text | Ty::Path | Ty::Int | Ty::Float | Ty::Bool | Ty::Null | Ty::Sized(_)
            )
        };
        let known = plain(found)
            || self.num_kind(v).is_some()
            || self.known_ty(v).is_some_and(|t| plain(&t));
        let text = |from: usize, to: usize| self.text.get(from..to).unwrap_or("");
        let around = (
            text(callee.span.end, v.span.start).trim(),
            text(v.span.end, call.end).trim(),
        );
        let closes = text(call.end.saturating_sub(1), call.end) == ")";
        if !known || !closes || !self.trusted(v) || around != ("(", ")") {
            return;
        }
        if self.written_as(callee, "str") {
            // Said by the file: `str(v)`.
            self.elide.push(Resolution::Rename {
                start: callee.span.start,
                end: callee.span.end,
                text: "str".into(),
            });
            return;
        }
        // The spaces around `v` stay: an error in it is shown where it was written.
        let open = callee.span.end + text(callee.span.end, v.span.start).find('(').unwrap_or(0);
        for (start, end) in [(callee.span.start, open + 1), (call.end - 1, call.end)] {
            self.elide.push(Resolution::Rename {
                start,
                end,
                text: String::new(),
            });
        }
    }

    /// The guard `g` stays where the proven ones are left out. There the test of
    /// a record or an enum is of every part, which its type's own function does.
    fn stays(&mut self, g: &Guard) {
        let whole = crate::lower::shapes::whole_test(self.prog, &g.var, &g.want);
        if let (Some(at), Some(text)) = (g.test, whole) {
            let own = Resolution::Rename {
                start: at.start,
                end: at.end,
                text,
            };
            self.audit.push(own.clone());
            self.elide.push(own);
        }
    }

    /// A check that `var` is a `t`, for the text that leaves the proven ones
    /// out ([`Ck::stays`]).
    fn whole_guard(&self, var: &str, t: &Ty, what: &str) -> String {
        match crate::lower::shapes::whole_test(self.prog, var, t) {
            Some(test) => {
                let d = crate::lower::ty::descriptor(t);
                format!("if not {test} {{ cough _cg_why({var}, {d}, \"{what}\") }}")
            }
            None => crate::lower::guard_with(var, t, what, self.quick),
        }
    }

    /// The guard `g` cannot fail: `out` takes it out, and the audit keeps it
    /// as a check that says so if it ever does.
    fn left_out(&mut self, g: &Guard, out: Vec<Resolution>) {
        self.elide.extend(out);
        self.audit.push(g.kept());
    }

    /// Is the value of `e` what its static type says, by the checker's own
    /// rules over checked code? A name is as proven as what it was given; a
    /// call of a function with a declared result is (the result is checked
    /// where it is given back); a record written out is (its constructor
    /// checks the fields); a read of a proven list, map or record is (a
    /// missing key and an index past the end are errors in cig, never
    /// `null`). What a built-in gives back is not, beyond the few whose
    /// result cig fixes: the checker's table of them is a claim, and the
    /// guard that would have tested it is the one being left out.
    fn trusted(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Str(_)
            | ExprKind::Lambda { .. } => true,
            ExprKind::List(items) => items.iter().all(|i| self.trusted(i)),
            ExprKind::Map(entries) => entries.iter().all(|(_, v)| self.trusted(v)),
            ExprKind::Ident(n) => self.find_var(n).is_none_or(|v| v.proven) && !self.unsure(n),
            ExprKind::Unary { expr, .. } => self.trusted(expr),
            ExprKind::Binary { op, lhs, rhs } => {
                matches!(op, BinOp::Range)
                    || (self.trusted(lhs) && self.trusted(rhs) && !self.parts_a_t(*op, e))
            }
            // An item of a list written out right there. One past its end is an
            // error, as it is of any list.
            ExprKind::Index { object, .. } if matches!(object.kind, ExprKind::List(_)) => {
                self.trusted(object)
            }
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                self.path_ty(e).is_some() && self.trusted(object)
            }
            ExprKind::Call { callee, args } => match &callee.kind {
                ExprKind::Ident(f) if self.find_var(f).is_none() => {
                    if f == "_cg_check" {
                        args.first().is_some_and(|a| self.trusted(a))
                    } else if f.starts_with("_cg_new_") {
                        !self.loose.contains(&(e.span.start, e.span.end))
                    } else if f == "_cg_show" {
                        true
                    } else if self.whole.contains_key(&(e.span.start, e.span.end))
                        || self.result_of(e).is_some()
                    {
                        // A variant made here, with what it carries; what a
                        // function with no written result is proven to give.
                        true
                    } else if self.unsure(f) {
                        false
                    } else if let Some(s) = self.fn_named(f) {
                        // Nothing in a function can test that a value is a
                        // `T`: a result whose type names a type parameter is
                        // the caller's to check.
                        // What it is proven to give is this call's own.
                        let gens: Vec<String> = s.generics.iter().map(|g| g.0.clone()).collect();
                        s.ret.as_ref().is_some_and(|r| !mentions(r, &gens))
                            || self.given.contains_key(&(e.span.start, e.span.end))
                    } else {
                        self.fixed_trusted(e)
                    }
                }
                // What a parameter gives, whoever hands one over has seen to;
                // what another file's function gives, that file.
                ExprKind::Ident(f) => {
                    let of = self.find_var(f).and_then(|v| v.param_of);
                    self.given.contains_key(&(e.span.start, e.span.end))
                        || of.is_some_and(|(at, i)| !self.in_doubt(Doubt::Gives(at, i)))
                            && !self.unsure(f)
                }
                _ => false,
            },
            ExprKind::Method { receiver, name, .. } => {
                (name == "copy" && self.trusted(receiver) && !self.may_hold(receiver, name))
                    || self.fixed_trusted(e)
                    // What one `impl`'s function declares and checks.
                    || self.static_ret.contains(&(e.span.start, e.span.end))
                    || self.given.contains_key(&(e.span.start, e.span.end))
            }
            _ => false,
        }
    }

    /// Is `e` one value of a type parameter divided by another? By its type it's one as
    /// well, and where `T` is an `Int`, 5 / 2 is none.
    fn parts_a_t(&self, op: BinOp, e: &Expr) -> bool {
        let found = self.known.of(e.span.start, e.span.end);
        op == BinOp::Div
            && self.num_kind(e).is_none()
            && found.is_none_or(|t| matches!(strip_opt(t), Ty::Param(_)))
    }

    /// Can the value of `receiver` hold a function of its own called `name`?
    /// cig calls that before a map's method.
    fn may_hold(&self, receiver: &Expr, name: &str) -> bool {
        let Some(t) = self.known_ty(receiver) else {
            return true;
        };
        match t {
            Ty::Map(v) => may_be_a_function(&v),
            Ty::Record(r, _) => {
                let fields = self.prog.records.get(&r).map(|r| &r.fields);
                fields.is_none_or(|f| f.iter().any(|(n, _)| n == name))
            }
            Ty::Text | Ty::Path | Ty::List(_) | Ty::ListView(_) | Ty::Enum(..) => false,
            _ => true,
        }
    }

    /// The row of the table of what cig fixes (`fixed.rs`) for the
    /// built-in `e` calls, with what it is called on and its arguments.
    fn fixed_of<'e>(
        &self,
        e: &'e Expr,
    ) -> Option<(&'static fixed::Row, Option<&'e Expr>, &'e [Expr])> {
        use fixed::On;
        match &e.kind {
            ExprKind::Call { callee, args } => {
                let ExprKind::Ident(f) = &callee.kind else {
                    return None;
                };
                if !self.is_cigs(f) {
                    return None;
                }
                fixed::find(On::Global, f, args.len()).map(|r| (r, None, args.as_slice()))
            }
            ExprKind::Method {
                receiver,
                name,
                args,
                safe: false,
            } => {
                if let ExprKind::Ident(m) = &receiver.kind {
                    if self.is_cigs(m) && stdlib::is_module(m) {
                        let module = fixed::MODULES.iter().copied().find(|x| x == m)?;
                        return fixed::find(On::Module(module), name, args.len())
                            .map(|r| (r, None, args.as_slice()));
                    }
                }
                let on = match self.known_ty(receiver)? {
                    Ty::Text | Ty::Path => On::Text,
                    Ty::List(_) | Ty::ListView(_) => On::List,
                    Ty::Map(v) if !may_be_a_function(&v) => On::Map,
                    _ => return None,
                };
                fixed::find(on, name, args.len()).map(|r| (r, Some(&**receiver), args.as_slice()))
            }
            _ => None,
        }
    }

    /// Is what the built-in `e` calls gives proven: cig fixes it, or it is
    /// handed on from what is proven?
    fn fixed_trusted(&self, e: &Expr) -> bool {
        use fixed::Gives::*;
        let Some((row, on, args)) = self.fixed_of(e) else {
            return false;
        };
        // A method is the one its row speaks of when what it is called on is
        // what its type says.
        if on.is_some_and(|r| !self.trusted(r)) {
            return false;
        }
        match row.gives {
            Int | Number | Text | Bool | Null | Texts | Ints | TextOrNull => true,
            ItsItems | AnItemOrNull | AnItem | ItsValues | AValueOrNull => on.is_some(),
            HeldOrDefault => on.is_some() && args.last().is_some_and(|a| self.trusted(a)),
            AnArgument => args
                .iter()
                .all(|a| self.trusted(a) && self.num_kind(a).is_some()),
        }
    }

    /// The type cig fixes for what the built-in `e` calls gives.
    fn fixed_ty(&self, e: &Expr) -> Option<Ty> {
        use fixed::Gives::*;
        let (row, on, args) = self.fixed_of(e)?;
        let held = |this: &Self| match on.and_then(|r| this.known_ty(r))? {
            Ty::List(t) | Ty::ListView(t) | Ty::Map(t) => Some(*t),
            _ => None,
        };
        Some(match row.gives {
            Int => Ty::Int,
            Number => Ty::Float,
            Text => Ty::Text,
            Bool => Ty::Bool,
            Null => Ty::Null,
            Texts => Ty::List(Box::new(Ty::Text)),
            Ints => Ty::List(Box::new(Ty::Int)),
            TextOrNull => opt(Ty::Text),
            ItsItems | ItsValues => Ty::List(Box::new(held(self)?)),
            AnItemOrNull | AValueOrNull => opt(held(self)?),
            AnItem => held(self)?,
            // What it holds, when the default is one of those too.
            HeldOrDefault => {
                let (h, d) = (held(self)?, self.known_ty(args.last()?)?);
                if !proves(&d, &h) {
                    return None;
                }
                h
            }
            // One of its arguments: whole when each is, a number when each
            // is one.
            AnArgument => {
                let kinds: Option<Vec<Num>> = args.iter().map(|a| self.num_kind(a)).collect();
                let kinds = kinds.filter(|k| !k.is_empty())?;
                if kinds.iter().all(|k| *k == Num::Whole) {
                    Ty::Int
                } else {
                    Ty::Float
                }
            }
        })
    }

    /// The result type of the function `e` calls by its name: the declared one,
    /// or what this call is proven to give where that names a type parameter.
    fn declared_result(&self, e: &Expr) -> Option<Ty> {
        if let Some(t) = self.given.get(&(e.span.start, e.span.end)) {
            return Some(t.clone());
        }
        let ExprKind::Call { callee, .. } = &e.kind else {
            return None;
        };
        let ExprKind::Ident(f) = &callee.kind else {
            return None;
        };
        if let Some(v) = self.find_var(f) {
            return match (&v.ty, v.param_of) {
                (Ty::Fn(_, gives), Some(_)) => Some((**gives).clone()),
                _ => None,
            };
        }
        self.fn_named(f)
            .filter(|s| s.generics.is_empty())
            .and_then(|s| s.ret.clone())
    }

    /// The type of a value read from its shape: a path, something written
    /// out, or what a built-in in the table gives.
    fn known_ty(&self, e: &Expr) -> Option<Ty> {
        match &e.kind {
            ExprKind::Str(_) => Some(Ty::Text),
            ExprKind::Int(_) => Some(Ty::Int),
            ExprKind::Float(_) => Some(Ty::Float),
            ExprKind::Bool(_) => Some(Ty::Bool),
            ExprKind::Null => Some(Ty::Null),
            ExprKind::List(_) => Some(Ty::List(Box::new(Ty::Any))),
            ExprKind::Map(_) => Some(Ty::Map(Box::new(Ty::Any))),
            // `str(v)`, as the lowering writes it in a file with a record in it.
            ExprKind::Call { callee, .. } if matches!(&callee.kind, ExprKind::Ident(f) if f == "_cg_show") => {
                Some(Ty::Text)
            }
            ExprKind::Call { .. } | ExprKind::Method { .. } => {
                self.declared_result(e).or_else(|| self.fixed_ty(e))
            }
            _ => self.path_ty(e),
        }
    }

    /// What cig's arithmetic makes of `e`, read from its shape: a whole
    /// number, or a number (a whole one or a float). Two `Int`s give an
    /// `Int` under `+`, `-`, `*` and `%`, and a number under `/`: an `Int`
    /// where it divides exactly, a float where it does not. A float with any
    /// number gives a float, and anything typed `Float` may hold a whole
    /// number, so `Float` is a number too. `None`: not known to be one.
    fn num_kind(&self, e: &Expr) -> Option<Num> {
        match &e.kind {
            ExprKind::Int(_) => Some(Num::Whole),
            ExprKind::Float(_) => Some(Num::Number),
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => self.num_kind(expr),
            ExprKind::Binary { op, lhs, rhs } => {
                let (a, b) = (self.num_kind(lhs)?, self.num_kind(rhs)?);
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Rem => {
                        Some(if a == Num::Whole && b == Num::Whole {
                            Num::Whole
                        } else {
                            Num::Number
                        })
                    }
                    BinOp::Div if a == Num::Whole && b == Num::Whole && self.divides(lhs, rhs) => {
                        Some(Num::Whole)
                    }
                    BinOp::Div => Some(Num::Number),
                    _ => None,
                }
            }
            ExprKind::Ident(_) | ExprKind::Member { .. } | ExprKind::Index { .. } => {
                match self.path_ty(e)? {
                    Ty::Int => Some(Num::Whole),
                    Ty::Float => Some(Num::Number),
                    _ => None,
                }
            }
            ExprKind::Call { .. } => match self.declared_result(e).or_else(|| self.fixed_ty(e))? {
                Ty::Int => Some(Num::Whole),
                Ty::Float => Some(Num::Number),
                _ => None,
            },
            ExprKind::Method { .. } => match self.fixed_ty(e)? {
                Ty::Int => Some(Num::Whole),
                Ty::Float => Some(Num::Number),
                _ => None,
            },
            _ => None,
        }
    }

    /// `proves`, for a value: its static type proves the type wanted, or
    /// its arithmetic does (`a / b` of two `Int`s is typed `Any`, and is a
    /// number all the same, which is what a `Float` asks).
    fn proves_value(&self, e: &Expr, found: &Ty, want: &Ty) -> bool {
        proves(found, want)
            || self
                .whole
                .get(&(e.span.start, e.span.end))
                .is_some_and(|made| proves(made, want))
            || self.shown(e).is_some_and(|t| proves(t, want))
            || matches!(
                (strip_opt(want), self.num_kind(e)),
                (Ty::Float, Some(_)) | (Ty::Int, Some(Num::Whole))
            )
            || self.fixed_ty(e).is_some_and(|t| proves(&t, want))
            || self.built_as(e, want)
    }

    /// Is a list or a map that `e` makes a `want`, part by part? Nobody has
    /// it yet under another type, so what it is made of says what it is:
    /// `[null, null]` is a `List<T?>`, and so is `[null].repeat(n)`.
    fn built_as(&self, e: &Expr, want: &Ty) -> bool {
        let part = |x: &Expr, t: &Ty| {
            let found = self.known_ty(x).unwrap_or(Ty::Any);
            self.proves_value(x, &found, t)
        };
        match (&e.kind, &strip_opt(want)) {
            (ExprKind::List(items), Ty::List(t) | Ty::ListView(t)) => {
                items.iter().all(|i| part(i, t))
            }
            (ExprKind::Map(entries), Ty::Map(t)) => entries.iter().all(|(_, v)| part(v, t)),
            (
                ExprKind::Binary {
                    op: BinOp::Add,
                    lhs,
                    rhs,
                },
                Ty::List(_),
            ) => part(lhs, want) && part(rhs, want),
            (ExprKind::Method { receiver, .. }, Ty::List(_)) => {
                self.fixed_of(e)
                    .is_some_and(|(row, ..)| row.gives == fixed::Gives::ItsItems)
                    && part(receiver, want)
            }
            _ => false,
        }
    }

    /// The type of a name or of what a function of the file gives, of a field of
    /// a record, or of an element of a list or a map reached from one, read
    /// without checking anything.
    fn path_ty(&self, e: &Expr) -> Option<Ty> {
        match &e.kind {
            ExprKind::Ident(n) => self.find_var(n).map(|v| strip_opt(&v.ty)),
            ExprKind::Index { object, .. } => match self.path_ty(object)? {
                Ty::List(t) | Ty::ListView(t) | Ty::Map(t) => Some(strip_opt(&t)),
                Ty::Text | Ty::Path => Some(Ty::Text),
                _ => None,
            },
            ExprKind::Member { object, name, .. } => match self.path_ty(object)? {
                Ty::Map(t) => Some(strip_opt(&t)),
                Ty::Record(r, args) => {
                    let rd = self.prog.records.get(&r)?;
                    let (_, t) = rd.fields.iter().find(|(f, _)| f == name)?;
                    Some(strip_opt(&subst(
                        t,
                        &rd.generics,
                        &given(&rd.generics, &args),
                    )))
                }
                _ => None,
            },
            ExprKind::Call { .. } | ExprKind::Method { .. } => {
                self.declared_result(e).map(|t| strip_opt(&t))
            }
            _ => None,
        }
    }

    /// The declared type of a part of a value, read from the value's own
    /// declared type with its arguments put in: `m.value` of a `Maybe<Int>`
    /// is an `Int`. A field of an enum is told by its name when every
    /// variant that has one of that name gives it one type.
    fn part_ty(&self, e: &Expr) -> Option<Ty> {
        match &e.kind {
            ExprKind::Ident(n) => self.find_var(n).map(|v| strip_opt(&v.declared)),
            ExprKind::Member { object, name, .. } => match self.part_ty(object)? {
                Ty::Record(r, args) => {
                    let rd = self.prog.records.get(&r)?;
                    let (_, t) = rd.fields.iter().find(|(f, _)| f == name)?;
                    Some(strip_opt(&subst(
                        t,
                        &rd.generics,
                        &given(&rd.generics, &args),
                    )))
                }
                Ty::Enum(en, args) => {
                    let ed = self.prog.enums.get(&en)?;
                    let mut found = ed
                        .variants
                        .iter()
                        .filter_map(|v| v.fields.iter().find(|(f, _)| f == name))
                        .map(|(_, t)| subst(t, &ed.generics, &given(&ed.generics, &args)));
                    let first = found.next()?;
                    found.all(|t| t == first).then(|| strip_opt(&first))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The type the lowering wrote for what a pattern takes out of a value
    /// is the field's as declared, type parameters and all (`T`). Here the
    /// arguments of the value's own type go in: the `v` of `Some(v)` over a
    /// `Maybe<Int>` is an `Int`. Over a value whose type is not known the
    /// parameters stand for anything.
    fn arm_ty(&self, written: Ty, value: &Expr) -> Ty {
        let ExprKind::Member { object, .. } = &value.kind else {
            return written;
        };
        if self.pattern_part(value).is_none() {
            return written;
        }
        let of = match self.part_ty(object) {
            Some(Ty::Record(n, args)) => self
                .prog
                .records
                .get(&n)
                .map(|rd| (rd.generics.clone(), args)),
            Some(Ty::Enum(n, args)) => self
                .prog
                .enums
                .get(&n)
                .map(|ed| (ed.generics.clone(), args)),
            _ => None,
        };
        match of {
            Some((gens, args)) => subst(&written, &gens, &given(&gens, &args)),
            None => {
                // Whatever type declares the field, its parameters are not
                // those of the function this stands in.
                let here = |g: &String| self.bounds.iter().any(|m| m.contains_key(g));
                let gens: Vec<String> = self
                    .prog
                    .records
                    .values()
                    .flat_map(|r| r.generics.iter())
                    .chain(self.prog.enums.values().flat_map(|e| e.generics.iter()))
                    .filter(|g| !here(g))
                    .cloned()
                    .collect();
                subst(&written, &gens, &HashMap::new())
            }
        }
    }

    /// Is `e` a part of the value a `match` holds (`__cg_m1.a`,
    /// `__cg_m1._0.b`), and is that value proven to be the record or enum
    /// it was declared as? `None`: not such a part.
    fn pattern_part(&self, e: &Expr) -> Option<bool> {
        let mut root = e;
        while let ExprKind::Member { object, .. } = &root.kind {
            root = object;
        }
        let ExprKind::Ident(n) = &root.kind else {
            return None;
        };
        if std::ptr::eq(root, e) || !n.starts_with("__cg_m") {
            return None;
        }
        Some(self.find_var(n).is_some_and(|v| {
            let held = v.made.as_ref().unwrap_or(&v.declared);
            v.proven && matches!(strip_opt(held), Ty::Record(..) | Ty::Enum(..))
        }))
    }

    /// Every check of a declared type asks cig's `type_of`, from helpers
    /// that stand outside every function: a file's own `type_of` at its top
    /// level is the one they would ask, and a check would say what the file
    /// makes it say. So the name is not the file's to give there, at the
    /// strengths that check types (`E1105`). Inside a function it is free.
    fn own_type_of(&mut self, name: &str, span: Span) {
        if name != "type_of" || !self.ctx.is_empty() || self.scopes.len() != 1 {
            return;
        }
        if !self.d2_applies() {
            return;
        }
        self.err(
            "E1105",
            "`type_of` is the built-in every check of a declared type asks: a file cannot give the name to something of its own at its top level".into(),
            span,
            Some("rename it (`kind_of`), or declare it inside the function that uses it".into()),
        );
    }

    /// The `pull` a call by name reaches, where the name means a function of
    /// the file's and can mean nothing else when the line runs.
    fn called(&self, e: &Expr) -> Option<usize> {
        let ExprKind::Call { callee, .. } = &e.kind else {
            return None;
        };
        let ExprKind::Ident(f) = &callee.kind else {
            return None;
        };
        if self.find_var(f).is_some() || self.unsure(f) {
            return None;
        }
        self.blocks
            .iter()
            .rev()
            .find_map(|b| b.pulls.get(f))
            .copied()
    }

    /// What a call of a function that writes no result is proven to give.
    /// The call's type stays `Any`: this only tells which checks cannot
    /// fail, and no message says it.
    fn result_of(&self, e: &Expr) -> Option<&Ty> {
        self.results.get(&self.called(e)?)
    }

    /// What a value typed `Any` is proven to be all the same: such a call,
    /// or a `stick` that holds one.
    fn shown(&self, e: &Expr) -> Option<&Ty> {
        match &e.kind {
            ExprKind::Ident(n) if !self.unsure(n) => self.find_var(n).and_then(|v| v.made.as_ref()),
            _ => self
                .result_of(e)
                .or_else(|| self.given.get(&(e.span.start, e.span.end))),
        }
    }

    /// What the `pack` that starts at `at` is proven to give, from its ways out
    /// and whether its body always `ends` in one.
    fn pack_gives(&mut self, at: usize, outs: Vec<Out>, ends: bool) {
        let mut all = (!ends).then_some(Ty::Null);
        for out in outs {
            let t = match out {
                Out::Proven(t) => Some(t),
                Out::Calls(f) => self.results.get(&f).cloned(),
                Out::Unproven => None,
            };
            all = t.and_then(|t| together(all.as_ref(), &t));
            if all.is_none() {
                break;
            }
        }
        match all {
            Some(t) => self.packs_give.insert(at, t),
            None => self.packs_give.remove(&at),
        };
    }

    /// The way out a `snuff` of `e`, of static type `found`, is.
    fn way_out(&self, e: &Expr, found: &Ty) -> Out {
        if let Some(g) = self.called(e).filter(|g| self.deciding.contains(g)) {
            return Out::Calls(g);
        }
        if !self.trusted(e) {
            return Out::Unproven;
        }
        let t = self.shown(e).unwrap_or(found);
        if told(t) {
            Out::Proven(t.clone())
        } else {
            Out::Unproven
        }
    }

    /// An `Any` meets a declared type: checked where it does. One the
    /// checker has proven all the same (by its shape, or as the result of a
    /// function that writes none) keeps that check only in a program that
    /// keeps every check, and in the audit as one that must not fail.
    fn check_any(&mut self, e: &Expr, found: &Ty, t: &Ty, what: &str) -> bool {
        if !self.proven_value(e, found, t) {
            return self.check_at(e, t, what, false);
        }
        let Some(end) = self.stmt_end else {
            return true;
        };
        self.locals += 1;
        let f = format!("__cg_l{}", self.locals);
        let guard = crate::lower::guard_with("v", t, what, self.quick);
        let wrap = Resolution::Wrap {
            start: e.span.start,
            end: e.span.end,
            pre: format!("{f}("),
            post: ")".into(),
        };
        let text = format!("; pull {f}(v) {{ {guard}; snuff v }}");
        self.audit.push(Resolution::Insert {
            at: end,
            text: text.replace("_cg_why(", "_cg_left_out("),
        });
        self.audit.push(wrap.clone());
        self.kept.push(Resolution::Insert { at: end, text });
        self.kept.push(wrap);
        true
    }

    /// Is the name at `e` written `word` in the file, whatever the lowering
    /// made of it?
    fn written_as(&self, e: &Expr, word: &str) -> bool {
        let at = (self.original)(e.span.start);
        // What the lowering wrote in place of the word ends where the word
        // ends; what it wrote in front of something (`exhale str[k]` shows
        // `str[k]`) does not.
        if (self.original)(e.span.end) != at + word.len() {
            return false;
        }
        let rest = self.source.get(at..).unwrap_or("");
        rest.strip_prefix(word)
            .is_some_and(|after| !after.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    }

    /// Did anything speak against it, in this pass or one before?
    fn in_doubt(&self, d: Doubt) -> bool {
        let doubt = self.doubted.contains(&d) || self.doubts.contains(&d);
        if !doubt {
            self.believed.borrow_mut().insert(d);
        }
        doubt
    }

    /// What the function `f` names or writes out is proven to give whoever calls
    /// it, if anything.
    fn proven_to_give(&self, f: &Expr) -> Option<Ty> {
        let n = match &f.kind {
            ExprKind::Lambda { .. } => return self.packs_give.get(&f.span.start).cloned(),
            ExprKind::Ident(n) if !self.unsure(n) => n,
            _ => return None,
        };
        if let Some(v) = self.find_var(n) {
            let (Ty::Fn(_, gives), Some((at, i))) = (&v.ty, v.param_of) else {
                // Another file's function checks what it gives back.
                let theirs = self.imported(n).filter(|s| s.generics.is_empty());
                return theirs.and_then(|s| s.ret.clone());
            };
            return (!self.in_doubt(Doubt::Gives(at, i))).then(|| (**gives).clone());
        }
        // And so does one of this file where it writes a result.
        let s = self.fn_named(n).filter(|s| s.generics.is_empty())?;
        s.ret
            .clone()
            .or_else(|| self.results.get(&self.fn_at(n)?).cloned())
    }

    /// The functions handed over that aren't proven to give what the parameters
    /// they are for say, with `told` for the type parameters `gens`.
    fn functions_that_may_not(
        &self,
        params: &[Ty],
        gens: &[String],
        told: &HashMap<String, Ty>,
        args: &[Expr],
    ) -> Vec<usize> {
        let may_not = |(i, p): (usize, &Ty)| {
            let Ty::Fn(_, wanted) = p else { return None };
            let free = unread(wanted, gens).is_some_and(|g| {
                // Of whatever type it is, no other argument said which.
                told.get(g).is_none_or(|t| *t == Ty::Any)
            });
            let known = !mentions(wanted, gens) || !told.is_empty();
            let given = args.get(i).and_then(|a| self.proven_to_give(a));
            let given = given.is_some_and(|t| proves(&t, &subst(wanted, gens, told)));
            (!free && !(known && given)).then_some(i)
        };
        params.iter().enumerate().filter_map(may_not).collect()
    }

    /// The innermost name `n` holds a value the checker cannot prove.
    fn doubt(&mut self, n: &str) {
        self.set_all(n, |v| v.proven = false);
    }

    /// Is what is written into where the name at `at` stands a list or a map
    /// that nobody else has? Then no other name says what it holds.
    fn only_here(&self, at: usize) -> bool {
        let within = self.alone.get(&at);
        within.is_some_and(|fs| fs.iter().all(|f| self.stays.contains(f)))
    }

    /// A value is written into a list, a map or a record of type `holder`,
    /// where what it holds is `want` (`None`: the checker does not know). One that is
    /// not proven to be a `want` is tested before it is there. Where no test tells, or
    /// nobody wrote the holder's type, or it is an `Any`, what that type says can stop
    /// being true: the program then keeps every check.
    fn written_into(&mut self, holder: &Ty, want: Option<&Ty>, value: &Expr, vt: &Ty, to: To) {
        let fits = |w: &Ty| match to.by {
            None => self.proven_value(value, vt, w),
            Some(by) => self.stays_a(w, by, value, vt),
        };
        let fine = match any_within(holder) {
            false => want.is_some_and(fits),
            true => self.only_here(to.at) && want.is_some_and(|w| *w == Ty::Any || fits(w)),
        };
        let want = want.filter(|w| told(w));
        let by = want.map_or(By::Set, |w| By::of(to.by, w));
        let set = |ck: &mut Self, w: &Ty, how: Test| {
            let what = (w, to.shown.as_str());
            let text = to.text.as_deref();
            text.is_some_and(|text| ck.test_then_set((text, by), what, to.at, value, how))
        };
        if fine {
            if let Some(w) = want {
                if !set(self, w, Test::Audit) && to.by.is_none() {
                    self.proven_in(value, w, &to.shown);
                }
            }
            return;
        }
        let tested = match want.filter(|_| to.said && !any_within(holder)) {
            Some(w) => {
                // What `op=` works out can only be tested in a statement of its own. But
                // a whole number stays one if what is added is one.
                let held = strip_opt(w);
                let by_operand = match (by, &held) {
                    (By::Set, _) => Some(w),
                    (By::Operand(_), _) | (By::Result(BinOp::Mul), Ty::Float) => Some(&held),
                    (By::Result(op), Ty::Int) if op != BinOp::Div => Some(&held),
                    _ => None,
                };
                set(self, w, Test::Real)
                    || by_operand.is_some_and(|w| self.check_at(value, w, &to.shown, false))
            }
            None => false,
        };
        if !tested {
            self.unsafe_at.push(to.at);
        }
    }

    /// A call the checker resolved to `func`, one `impl`'s function, with
    /// `receiver` as its `self` and `args` after it (`tys`: their types).
    /// The function tests none of them once its guards are out, and takes
    /// `self` to be what the `impl` is for: a receiver or an argument that
    /// is not proven is tested here, where the call is written. `call` is
    /// a method call and its type: its value is what the function declares.
    #[allow(clippy::too_many_arguments)]
    fn impl_call(
        &mut self,
        func: &str,
        method: &str,
        receiver: &Expr,
        rt: &Ty,
        safe: bool,
        args: &[Expr],
        tys: &[Ty],
        call: Option<(Span, &Ty)>,
    ) {
        if !self.impl_open.contains(func) {
            return;
        }
        let (Some(sig), Some(for_ty)) = (
            self.fn_named(func).cloned(),
            self.impl_self.get(func).cloned(),
        ) else {
            return;
        };
        // `recv?.m()` calls nothing on null.
        let want = if safe { opt(for_ty) } else { for_ty };
        if !self.proven_value(receiver, rt, &want) {
            let checked = crate::lower::ty::checks(&want)
                && self.check_at(receiver, &want, &format!("{method}: self"), true);
            if !checked {
                // No test can be written here, and the function has none
                // of `self`: the program keeps every check.
                self.unsafe_writes = true;
            }
        }
        let params: Vec<&types::Param> = sig.params.iter().filter(|p| p.name != "self").collect();
        // A module's function is reached by its door, which tests what it
        // is handed (#68): nothing more to test here, and nothing of the
        // function's own text for this file to keep.
        let far = self.impl_far.contains(func);
        if !far && (params.len() != args.len() || tys.len() != args.len()) {
            self.blocked.insert(func.to_string());
            return;
        }
        for (i, a) in args.iter().enumerate().filter(|_| !far) {
            let Some(want) = params[i].ty.as_ref() else {
                continue;
            };
            if !crate::lower::ty::checks(want) || self.proven_value(a, &tys[i], want) {
                continue;
            }
            let what = format!("{method}: {}", params[i].name);
            if !self.check_at(a, want, &what, true) {
                // No test can be written here: the function keeps its
                // guards.
                self.blocked.insert(func.to_string());
            }
        }
        if let Some((span, t)) = call {
            if sig.ret.as_ref().is_some_and(|r| proves(r, &strip_opt(t))) {
                self.static_ret.insert((span.start, span.end));
            }
        }
    }

    /// `v`, of type `t`, is what the function here gives back. Where its
    /// declared result names a type parameter, no check tells whether it is
    /// one: the function is proven to give it, or its callers can't rely on it.
    fn gives(&mut self, v: &Expr, t: &Ty) {
        let Some((at, ret)) = self
            .ctx
            .last()
            .and_then(|c| Some((c.at?, c.ret.clone()?)))
            .filter(|(_, ret)| names_a_parameter(ret))
        else {
            return;
        };
        if !self.proven_value(v, t, &ret) {
            self.doubts.insert(Doubt::Of(at));
        }
    }

    /// Some that call the `pull` declared at `at` are not seen: they may hand it
    /// any function.
    fn handed_anything(&mut self, at: usize, s: &types::FnSig) {
        let gens: Vec<String> = s.generics.iter().map(|g| g.0.clone()).collect();
        for (i, p) in s.params.iter().enumerate() {
            if matches!(&p.ty, Some(Ty::Fn(_, gives)) if unread(gives, &gens).is_none()) {
                self.doubts.insert(Doubt::Gives(at, i));
            }
        }
    }

    /// `stick plan = _cg_mod_plan()`, and `stick f = plan.f` after it, as the
    /// lowering writes a `use`. Where checks are left out a module gives two
    /// tables: its functions behind their doors, which is the module, and the
    /// functions themselves, for the calls that are proven.
    fn binds_a_module(&mut self, name: &str, value: &Expr, span: Span) {
        match &value.kind {
            ExprKind::Call { callee, .. } => {
                let ExprKind::Ident(made) = &callee.kind else {
                    return;
                };
                if !made.starts_with("_cg_mod_") {
                    return;
                }
                let first = format!(
                    "stick __cg_b_{name} = {made}(); stick __cg_o_{name} = __cg_b_{name}.itself; "
                );
                let edits = [
                    Resolution::Insert {
                        at: span.start,
                        text: first,
                    },
                    Resolution::Rename {
                        start: value.span.start,
                        end: value.span.end,
                        text: format!("__cg_b_{name}.doors"),
                    },
                ];
                self.audit.extend(edits.iter().cloned());
                self.elide.extend(edits);
            }
            ExprKind::Member {
                object, name: of, ..
            } if of == name => {
                if let ExprKind::Ident(module) = &object.kind {
                    if self.prog.module_fns.contains_key(&format!("{module}.{of}")) {
                        self.brought
                            .insert(name.to_string(), (value.span.end, module.clone()));
                    }
                }
            }
            _ => {}
        }
    }

    /// A call of another file's function, `what`: `plan.f(x)`, or `f(x)` where
    /// `use` named it. That file has checked what the function does. A call with
    /// every argument proven goes past the door: `at` is what names the function
    /// or its module here, and `itself` what names the one without a door.
    fn module_call(
        &mut self,
        what: &str,
        sig: &types::FnSig,
        args: &[Expr],
        span: Span,
        (at, itself): (Span, String),
    ) -> Ty {
        let gens: Vec<String> = sig.generics.iter().map(|g| g.0.clone()).collect();
        let params = Self::sig_params(sig);
        let ret = sig.ret.clone().unwrap_or(Ty::Any);
        self.honest = sig.proven.calls.clone();
        let t = self.apply(
            what,
            &gens,
            &params,
            0,
            None,
            &ret,
            args,
            span,
            HashMap::new(),
        );
        self.check_bounds(what, sig, span, false);
        let sound = self.sound_call(sig, &gens, &params, args, at.start);
        let told = std::mem::take(&mut self.last_told);
        let found = std::mem::take(&mut self.last_args);
        // Its own file tests what a function gives it, but for a type parameter,
        // which it can't read: that has to be what the other arguments say.
        let may_not = self.functions_that_may_not(&params, &gens, &told, args);
        let unread = |i: &usize| matches!(&params[*i], Ty::Fn(_, r) if unread(r, &gens).is_some());
        let sound = sound && !may_not.iter().any(unread);
        if may_not.iter().any(unread) {
            self.unsafe_at.push(at.start);
        }
        // What it gives back its own file has checked, or proven.
        let gives = subst(&ret, &gens, &told);
        let checked = sig.ret.is_some() && !mentions(&ret, &gens);
        if (checked || sound && sig.proven.gives) && !any_within(&gives) {
            self.given.insert((span.start, span.end), gives);
        }
        let mut each = args.iter().zip(&found).zip(&params);
        let proven = sound
            && args.len() == params.len()
            && each.all(|((a, t), p)| {
                let p = subst(p, &gens, &told);
                !crate::lower::ty::checks(&p) || self.proven_value(a, t, &p)
            });
        if proven && sig.proven.door && !self.unsure(self.text_at(at)) {
            if !what.contains('.') {
                self.past_doors.insert(what.to_string());
            }
            let past = Resolution::Rename {
                start: at.start,
                end: at.end,
                text: itself,
            };
            self.audit.push(past.clone());
            self.elide.push(past);
        } else if sig.proven.endless {
            self.unsafe_at.push(at.start);
        }
        t
    }

    fn text_at(&self, at: Span) -> &'a str {
        self.text.get(at.start..at.end).unwrap_or("")
    }

    /// A function with guards is named here.
    fn fn_use(&mut self, name: &str, at: &Expr, unchecked: bool) {
        if unchecked && self.unsure(name) {
            // What is named here may be another thing's name when this runs:
            // the function keeps its guards.
            self.blocked.insert(name.to_string());
        }
        if let Some((at, s)) = self.fn_at(name).zip(self.fn_named(name).cloned()) {
            if unchecked {
                self.handed_anything(at, &s);
            }
        }
        self.fn_uses
            .push((name.to_string(), at.span.start, at.span.end, unchecked));
    }

    /// The guards at the head of `f`, one a typed parameter: they can move
    /// to a door (`__cg_door_f`), leaving `f` itself with none.
    fn open_fn(&mut self, f: &FnDecl, sig: Option<&types::FnSig>) {
        if f.name.starts_with("_cg_") && !self.impl_open.contains(&f.name) {
            // What the lowering wrote, and an `impl` over a type parameter.
            return;
        }
        let Some(sig) = sig else {
            return;
        };
        if f.params.contains(&f.name) {
            // A parameter with the function's own name: a door could not
            // call the function by it.
            return;
        }
        let (mut drops, mut audits, mut guards) = (Vec::new(), Vec::new(), Vec::new());
        let mut wants = Vec::new();
        for s in f.body.stmts.iter() {
            let Some(g) = guard_of(s) else { break };
            if !f.params.contains(&g.var) {
                break;
            }
            drops.push(Resolution::Drop {
                start: g.span.start,
                end: g.span.end,
            });
            audits.push(g.kept());
            guards.push(self.whole_guard(&g.var, &g.want, &g.what));
            wants.push((g.var.clone(), g.want.clone()));
            self.param_guards.insert(g.span.start);
        }
        if drops.is_empty() {
            return;
        }
        if self.open_fns.contains_key(&f.name) {
            self.blocked.insert(f.name.clone());
        }
        self.open_fns.insert(
            f.name.clone(),
            OpenFn {
                at: f.span.start,
                drops,
                audits,
                guards,
                wants,
                params: f.params.iter().cloned().collect(),
                top: self.scopes.len() == 1,
                public: sig.public,
            },
        );
    }

    /// The guard at `ss[i]`, written right after the binding it checks: left
    /// out when the value bound is proven to be of the type. A result's
    /// (`stick __cg_v = e; <guard>; snuff __cg_v`) becomes `snuff e`.
    fn guard_decision(&mut self, ss: &[Stmt], i: usize, g: &Guard) {
        if self.param_guards.contains(&g.span.start) || i == 0 {
            return;
        }
        let Stmt::Declare {
            name, value, span, ..
        } = &ss[i - 1]
        else {
            return;
        };
        if *name != g.var {
            return;
        }
        let Some((found, trusted)) = self.entered.get(name).cloned() else {
            return;
        };
        // A list or a map written out empty holds nothing that could be wrong.
        let empty = match &value.kind {
            ExprKind::List(items) => items.is_empty(),
            ExprKind::Map(entries) => entries.is_empty(),
            _ => false,
        } && matches!(strip_opt(&g.want), Ty::List(_) | Ty::Map(_));
        let given = self.unwrap_check(value).map(|(i, _)| i).unwrap_or(value);
        if !empty && (!trusted || !self.proves_value(given, &found, &g.want)) {
            return;
        }
        let snuff = match ss.get(i + 1) {
            Some(Stmt::Snuff {
                value: Some(v),
                span,
            }) if name.starts_with("__cg_v")
                && matches!(&v.kind, ExprKind::Ident(n) if n == name) =>
            {
                Some(*span)
            }
            _ => None,
        };
        match snuff {
            Some(last) if value.span.start >= span.start + 5 => {
                let width = value.span.start - span.start;
                let out = vec![
                    Resolution::Rename {
                        start: span.start,
                        end: value.span.start,
                        text: format!("{:<width$}", "snuff"),
                    },
                    Resolution::Drop {
                        start: g.span.start,
                        end: last.end,
                    },
                ];
                self.left_out(g, out);
            }
            _ => {
                let out = vec![Resolution::Drop {
                    start: g.span.start,
                    end: g.span.end,
                }];
                self.left_out(g, out);
            }
        }
    }

    /// What each open function needs once its guards are out: every place
    /// that names it without being checked against its signature names its
    /// door, and the door is written beside it.
    fn doors(&mut self, ast: &Program) {
        // The helpers the lowering writes name functions too, and the
        // checker does not read them.
        let mut generated: Vec<(String, usize, usize)> = Vec::new();
        for s in &ast.body {
            let Stmt::Pull(f) = s else { continue };
            if !f.name.starts_with("_cg_")
                || f.name.starts_with("_cg_impl_")
                || f.name.starts_with("_cg_mod_")
            {
                continue;
            }
            // A helper's own names are its own, whatever a file calls its
            // functions (`_cg_why` has a local `at`).
            let mut own: HashSet<String> = f.params.iter().cloned().collect();
            lint::walk_stmts(
                &f.body.stmts,
                &mut |s| match s {
                    Stmt::Declare { name, .. } => {
                        own.insert(name.clone());
                    }
                    Stmt::For { var, .. } => {
                        own.insert(var.clone());
                    }
                    Stmt::Try {
                        catch_var: Some(v), ..
                    } => {
                        own.insert(v.clone());
                    }
                    _ => {}
                },
                &mut |_| {},
            );
            lint::walk_stmts(&f.body.stmts, &mut |_| {}, &mut |e| {
                if let ExprKind::Lambda { params, .. } = &e.kind {
                    own.extend(params.iter().cloned());
                }
            });
            lint::walk_stmts(&f.body.stmts, &mut |_| {}, &mut |e| {
                if let ExprKind::Ident(n) = &e.kind {
                    if !own.contains(n) {
                        generated.push((n.clone(), e.span.start, e.span.end));
                    }
                }
            });
        }
        // Where an `impl`'s function is called, what its signature says is
        // tested: the guards taken out of it have to be those and no more.
        let odd: Vec<String> = self
            .open_fns
            .iter()
            .filter(|(n, f)| {
                self.impl_open.contains(*n)
                    && !self.fn_named(n).is_some_and(|s| {
                        f.wants.iter().all(|(v, w)| {
                            s.params.iter().any(|p| {
                                p.name == *v && p.ty.as_ref().is_some_and(|t| proves(t, w))
                            })
                        })
                    })
            })
            .map(|(n, _)| n.clone())
            .collect();
        self.blocked.extend(odd);
        // A program that leaves checks out believes what the ones that stay
        // let through: there the test of a record or an enum by its name is
        // the test of every part (`src/lower/shapes.rs`).
        for (n, start, end) in &generated {
            let text = match n.as_str() {
                "_cg_named_record" => "_cg_whole_record",
                "_cg_named_enum" => "_cg_whole_enum",
                _ => continue,
            };
            let whole = Resolution::Rename {
                start: *start,
                end: *end,
                text: text.into(),
            };
            self.audit.push(whole.clone());
            self.elide.push(whole);
        }
        for (n, ..) in &generated {
            if let Some((at, s)) = self.fn_at(n).zip(self.fn_named(n).cloned()) {
                self.handed_anything(at, &s);
            }
        }
        let mut uses = std::mem::take(&mut self.fn_uses);
        // A helper stands outside every function: a name in it is a
        // built-in's where the file's function of that name is inside one.
        uses.extend(
            generated
                .into_iter()
                .filter(|(n, ..)| self.open_fns.get(n).is_some_and(|f| f.top))
                .map(|(n, s, e)| (n, s, e, true)),
        );
        let mut needs: HashSet<String> = HashSet::new();
        // A dispatcher beside a statement hands on what it was given: it
        // calls the doors. Its text with the functions themselves stays for
        // a program that keeps every check.
        for d in std::mem::take(&mut self.dispatchers) {
            let arms = crate::lower::dispatch_arms(self.prog, &d.iface, &d.method);
            let opened = |f: &String| self.open_fns.contains_key(f) && !self.blocked.contains(f);
            // An `impl`'s function takes `self` to be what the `impl` is
            // for, so the test that picks it looks at the whole value too.
            let whole = |test: &str| {
                test.replace("_cg_named_record(", "_cg_whole_record(")
                    .replace("_cg_named_enum(", "_cg_whole_enum(")
            };
            if !arms
                .iter()
                .any(|(test, f)| opened(f) || whole(test) != *test)
            {
                continue;
            }
            let mut lines = String::new();
            for (test, f) in &arms {
                let test = whole(test);
                let call = if opened(f) {
                    needs.insert(f.clone());
                    format!("__cg_door_{f}")
                } else {
                    f.clone()
                };
                lines.push_str(&format!("if {test} {{ snuff {call}(self{}) }}; ", d.list));
            }
            let Some(Resolution::Insert { at, .. }) = self.resolutions.get(d.slot) else {
                continue;
            };
            let tail = self.dispatch_tail(&d.iface, &d.method, &d.list, &d.plain);
            let through = Resolution::Insert {
                at: *at,
                text: format!(
                    "; pull {}(self{}) {{ {lines}snuff {tail} }}",
                    d.name, d.list
                ),
            };
            let nothing = Resolution::Insert {
                at: *at,
                text: String::new(),
            };
            let kept = std::mem::replace(&mut self.resolutions[d.slot], nothing);
            self.kept.push(kept);
            self.audit.push(through.clone());
            self.elide.push(through);
        }
        for (name, start, end, unchecked) in uses {
            let itself = !unchecked || self.straight.contains(&start);
            if itself || !self.open_fns.contains_key(&name) || self.blocked.contains(&name) {
                continue;
            }
            let door = Resolution::Rename {
                start,
                end,
                text: format!("__cg_door_{name}"),
            };
            self.audit.push(door.clone());
            self.elide.push(door);
            needs.insert(name);
        }
        for f in std::mem::take(&mut self.past_doors) {
            if let Some((end, module)) = self.brought.get(&f) {
                let itself = Resolution::Insert {
                    at: *end,
                    text: format!("; stick __cg_o_{f} = __cg_o_{module}.{f}"),
                };
                self.audit.push(itself.clone());
                self.elide.push(itself);
            }
        }
        let mut open: Vec<(String, OpenFn)> =
            std::mem::take(&mut self.open_fns).into_iter().collect();
        open.sort_by_key(|(_, f)| f.at);
        for (name, f) in open {
            if self.blocked.contains(&name) {
                continue;
            }
            self.elide.extend(f.drops);
            self.audit.extend(f.audits);
            if needs.contains(&name) || f.public {
                self.with_doors.insert(name.clone());
                let params = f.params.join(", ");
                let guards: String = f.guards.iter().map(|g| format!("{g}; ")).collect();
                let door = Resolution::Insert {
                    at: f.at,
                    text: format!(
                        "pull __cg_door_{name}({params}) {{ {guards}snuff {name}({params}) }}; "
                    ),
                };
                self.audit.push(door.clone());
                self.elide.push(door);
            }
        }
    }

    fn warn(&mut self, code: &'static str, msg: String, span: Span, hint: Option<String>) {
        let before = self.diags.len();
        self.push(code, msg, Some(span), None, hint);
        if self.diags.len() > before {
            let d = self.diags.pop().expect("just pushed");
            self.warnings.push(d);
        }
    }

    /// `v`, which `e` works out to, against the range of `sz`: E1510 when it
    /// is outside, said where `e` is written.
    fn out_of_range(&mut self, e: &Expr, sz: SizedInt, v: i64, hint: &str) -> bool {
        let (lo, hi) = sz.range();
        if v >= lo && v <= hi {
            return false;
        }
        let msg = if int_literal(e).is_some() {
            format!("`{v}` is outside `{}` ({lo} to {hi})", sz.name())
        } else {
            // Worked out before the program runs: say how.
            format!(
                "`{}` is {v}, outside `{}` ({lo} to {hi})",
                self.text_of(e.span),
                sz.name()
            )
        };
        self.err("E1510", msg, e.span, Some(hint.to_string()));
        true
    }

    /// Every number the checker can work out inside a list or map written
    /// out (however deep) against the sized type it is going into. Each one
    /// outside its range is reported at the number.
    fn container_range(&mut self, e: &Expr, want: &Ty, hint: &str) -> bool {
        let el = match strip_opt(want) {
            Ty::List(a) | Ty::ListView(a) | Ty::Map(a) => *a,
            _ => return false,
        };
        let items: Vec<&Expr> = match &e.kind {
            ExprKind::List(items) => items.iter().collect(),
            ExprKind::Map(entries) => entries.iter().map(|(_, v)| v).collect(),
            _ => return false,
        };
        let mut reported = false;
        for x in items {
            if let (Ty::Sized(sz), Some(v)) = (strip_opt(&el), self.fold(x)) {
                reported |= self.out_of_range(x, sz, v, hint);
            } else {
                reported |= self.container_range(x, &el, hint);
            }
        }
        reported
    }

    /// Report `found` not fitting `want` (E1209 for null into a non-optional).
    /// A generic function named where a function is wanted is the function
    /// for the types wanted: `id` as an `(Int) -> Int`. Its type parameters
    /// are read from the parameters wanted, and the result has to follow.
    fn instantiate(&self, e: &Expr, found: &Ty, want: &Ty) -> Ty {
        let ExprKind::Ident(n) = &e.kind else {
            return found.clone();
        };
        if self.find_var(n).is_some() {
            return found.clone();
        }
        let Some(sig) = self.fn_named(n) else {
            return found.clone();
        };
        let gens: Vec<String> = sig.generics.iter().map(|g| g.0.clone()).collect();
        if gens.is_empty() {
            return found.clone();
        }
        let fp = Self::sig_params(sig);
        let fr = sig.ret.clone().unwrap_or(Ty::Any);
        let mut b = HashMap::new();
        if let Ty::Fn(wp, _) = strip_opt(want) {
            if wp.len() == fp.len() {
                for (p, w) in fp.iter().zip(&wp) {
                    unify(p, w, &gens, &mut b);
                }
            }
        }
        Ty::Fn(
            fp.iter().map(|p| subst(p, &gens, &b)).collect(),
            Box::new(subst(&fr, &gens, &b)),
        )
    }

    /// The `roll` with no written type that `holder` (`xs`, `xs[0]`, `r.items`)
    /// starts at: where it is declared, and its type when `holder` is the
    /// name itself.
    fn soft_target(&self, holder: &Expr) -> Option<(usize, Option<Ty>)> {
        let var = self.find_var(path_root_name(holder)?)?;
        if var.decl == 0 || var.annotated || !var.mutable {
            return None;
        }
        let direct = matches!(holder.kind, ExprKind::Ident(_));
        Some((var.decl, direct.then(|| var.declared.clone())))
    }

    /// A list or map in a `roll` with no written type is given something it
    /// was not first written with: its type widens from the declaration, as
    /// `x = "a"` widens an `Int` (the next pass has it). A write deeper in
    /// it, or one no wider element type makes room for, makes the name `Any`.
    /// Turning a file's strength up never makes this an error: the written
    /// types are the ones held to.
    fn widen_soft(&mut self, target: &Option<(usize, Option<Ty>)>, t: &Ty) -> bool {
        let Some((decl, declared)) = target else {
            return false;
        };
        let w = match declared {
            Some(Ty::List(el)) => Ty::List(Box::new(join(el, t))),
            Some(Ty::Map(el)) => Ty::Map(Box::new(join(el, t))),
            _ => Ty::Any,
        };
        let w = if Some(&w) == declared.as_ref() {
            Ty::Any
        } else {
            w
        };
        let w = match self.widened.get(decl) {
            Some(old) => wider(old, &w),
            None => w,
        };
        self.widened.insert(*decl, w);
        true
    }

    /// What is written into a list or a map has to be what it holds.
    fn element_fits(&mut self, holder: &Expr, value: &Expr, vt: &Ty, el: &Ty, held: &Ty) {
        if fits_d(vt, el, fresh_depth(value)) {
            return;
        }
        let soft = self.soft_target(holder);
        if self.widen_soft(&soft, vt) {
            return;
        }
        let hint = format!("expected `{el}` here, because it goes into a `{held}`");
        self.expect(value, vt, el, "E1201", hint);
    }

    /// A `pack` written where a function type is wanted takes the types of
    /// the parameters it leaves untyped from there.
    fn hint_pack(&mut self, e: &Expr, want: &Ty) {
        if let ExprKind::Lambda { .. } = &e.kind {
            if let Ty::Fn(ps, _) = strip_opt(want) {
                self.pack_params = Some(
                    ps.into_iter()
                        .map(|p| (!matches!(p, Ty::Any)).then_some(p))
                        .collect(),
                );
            }
        }
    }

    /// "expected `X`, found `Y`". Two types that are written alike (#70: a
    /// type parameter named like a record) are never said that way: the
    /// message says where each comes from.
    fn expected_found(&self, want: &Ty, found: &Ty) -> String {
        if want.to_string() != found.to_string() {
            return format!("expected `{want}`, found `{found}`");
        }
        let whence = |t: &Ty| match t {
            Ty::Param(p) => format!("the type parameter `{p}`"),
            Ty::Record(n, _) | Ty::Enum(n, _) => {
                let kind = if matches!(t, Ty::Record(..)) {
                    "record"
                } else {
                    "enum"
                };
                match self.prog.origins.get(n) {
                    Some(m) => format!("the {kind} `{n}` of module `{m}`"),
                    None => format!("the {kind} `{n}` this file declares"),
                }
            }
            other => format!("the built-in `{other}`"),
        };
        match first_apart(want, found) {
            Some((w, f)) => format!(
                "expected {}, found {}: two types share the name",
                whence(w),
                whence(f)
            ),
            None => {
                format!("`{found}` here is not the `{want}` expected: two types share the name")
            }
        }
    }

    fn expect(
        &mut self,
        e: &Expr,
        found: &Ty,
        want: &Ty,
        code: &'static str,
        hint: String,
    ) -> bool {
        // A number written out that a sized type cannot hold.
        if let (Ty::Sized(sz), Some(v)) = (strip_opt(want), self.fold(e)) {
            if self.out_of_range(e, sz, v, &hint) {
                return false;
            }
        }
        // The same for the numbers inside a list or map written out (#22 L7).
        if self.container_range(e, want, &hint) {
            return false;
        }
        let found = &self.instantiate(e, found, want);
        if fits_d(found, want, fresh_depth(e)) {
            return true;
        }
        // A list or map written out: point at the element that does not fit.
        let elements: Vec<&Expr> = match (&e.kind, strip_opt(want)) {
            (ExprKind::List(items), Ty::List(_)) => items.iter().collect(),
            (ExprKind::Map(entries), Ty::Map(_)) => entries.iter().map(|(_, v)| v).collect(),
            _ => vec![],
        };
        if let Ty::List(el) | Ty::Map(el) = strip_opt(want) {
            let mut reported = false;
            for x in elements {
                if let Some(t) = literal_ty(x) {
                    if !assignable(&t, &el) {
                        self.expect(x, &t, &el, code, hint.clone());
                        reported = true;
                    }
                }
            }
            if reported {
                return false;
            }
        }
        let (code, msg) = if matches!(found, Ty::Null) {
            ("E1209", format!("`null` where `{want}` is not optional"))
        } else {
            (code, self.expected_found(want, found))
        };
        let mut hint = hint;
        if let (Ty::List(a), Ty::List(b)) | (Ty::Map(a), Ty::Map(b)) =
            (strip_opt(found), strip_opt(want))
        {
            if !matches!(*a, Ty::Any) && fits(&a, &b, true) {
                let (fs, ws) = (strip_opt(found), strip_opt(want));
                hint.push_str(&format!(
                    "; `{fs}` doesn't fit `{ws}`: a {} you can write to has to be exactly its type, \
                     or what is written through the wider name could break the narrower one; \
                     use `.copy()` to make a `{ws}`{}",
                    if matches!(fs, Ty::Map(_)) { "map" } else { "list" },
                    if matches!(fs, Ty::List(_)) {
                        ", or take a `ListView<T>` where the function only reads"
                    } else {
                        ""
                    }
                ));
            }
        }
        if let Ty::Opt(inner) = found {
            if assignable(inner, want) {
                hint.push_str("; the value may be null, so check it with `!= null` first");
            }
        }
        self.err(code, msg, e.span, Some(hint));
        false
    }

    // ------------------------------------------------------ declarations

    fn validate_ty(&mut self, t: &Ty, at: At, span: Option<Span>, generics: &[String]) {
        let prog = self.prog;
        match t {
            Ty::List(a) | Ty::ListView(a) | Ty::Map(a) | Ty::Opt(a) | Ty::Channel(a) => {
                self.validate_ty(a, at, span, generics)
            }
            Ty::KeyMap(k, v) => {
                self.validate_ty(k, at, span, generics);
                self.validate_ty(v, at, span, generics);
                self.key_type_ok(k, "a `Map` key", at, span);
            }
            Ty::Set(a) => {
                self.validate_ty(a, at, span, generics);
                self.key_type_ok(a, "a `Set` element", at, span);
            }
            Ty::Fn(ps, r) => {
                for p in ps {
                    self.validate_ty(p, at, span, generics);
                }
                self.validate_ty(r, at, span, generics);
            }
            Ty::Record(n, a) | Ty::Enum(n, a) => {
                let want = prog
                    .records
                    .get(n)
                    .map(|r| r.generics.len())
                    .or_else(|| prog.enums.get(n).map(|e| e.generics.len()));
                match want {
                    None if generics.contains(n) => {}
                    None => self.push(
                        "E1202",
                        format!("unknown type `{n}`"),
                        span,
                        Some(at),
                        Some("declare it with `record` or `enum`, or check the spelling".into()),
                    ),
                    Some(w) if w != a.len() && !a.is_empty() => self.push(
                        "E1203",
                        format!("`{n}` takes {w} type argument(s), given {}", a.len()),
                        span,
                        Some(at),
                        None,
                    ),
                    _ => {}
                }
                for x in a {
                    self.validate_ty(x, at, span, generics);
                }
            }
            _ => {}
        }
    }

    fn validate_decls(&mut self) {
        let prog = self.prog;
        for r in prog.records.values() {
            for (_, t) in &r.fields {
                self.validate_ty(t, r.at, None, &r.generics);
            }
        }
        for e in prog.enums.values() {
            for v in &e.variants {
                for (_, t) in &v.fields {
                    self.validate_ty(t, v.at, None, &e.generics);
                }
            }
        }
        for s in prog.fns.values() {
            let g: Vec<String> = s.generics.iter().map(|g| g.0.clone()).collect();
            for p in &s.params {
                if let Some(t) = &p.ty {
                    self.validate_ty(t, s.at, None, &g);
                }
            }
            if let Some(t) = &s.ret {
                self.validate_ty(t, s.at, None, &g);
            }
            for t in &s.coughs {
                self.validate_ty(t, s.at, None, &g);
            }
        }
    }

    fn sig_text(s: &types::FnSig) -> String {
        let ps: Vec<String> = s
            .params
            .iter()
            .map(|p| match &p.ty {
                Some(t) => t.to_string(),
                None if p.name == "self" => "self".into(),
                None => "Any".into(),
            })
            .collect();
        format!(
            "({}) -> {}",
            ps.join(", "),
            s.ret
                .as_ref()
                .map(|t| t.to_string())
                .unwrap_or_else(|| "Any".into())
        )
    }

    /// E1311 (a method missing from an `impl`) and E1312 (its signature differs).
    fn check_impls(&mut self) {
        let prog = self.prog;
        // A module's `impl` is said in the module (#68).
        for im in prog.impls.iter().filter(|im| im.module.is_none()) {
            let Some(iface) = prog.interfaces.get(&im.interface) else {
                continue;
            };
            for want in &iface.methods {
                let Some(have) = im.methods.iter().find(|m| m.name == want.name) else {
                    self.push(
                        "E1311",
                        format!(
                            "`impl {} for {}` is missing the method `{}`",
                            im.interface, im.for_ty, want.name
                        ),
                        None,
                        Some(im.at),
                        Some(format!(
                            "`{}` declares `{}{}`",
                            im.interface,
                            want.name,
                            Self::sig_text(want)
                        )),
                    );
                    continue;
                };
                // `Self` in the interface's signature is the impl's type.
                let selfs = vec![crate::lower::SELF.to_string()];
                let sb: HashMap<String, Ty> = [(selfs[0].clone(), im.for_ty.clone())]
                    .into_iter()
                    .collect();
                let ty_ok = |a: &Option<Ty>, b: &Option<Ty>| match (a, b) {
                    (Some(a), Some(b)) => {
                        let a = subst(a, &selfs, &sb);
                        assignable(&a, b) && assignable(b, &a)
                    }
                    _ => true,
                };
                let same = want.params.len() == have.params.len()
                    && want
                        .params
                        .iter()
                        .zip(&have.params)
                        .all(|(a, b)| ty_ok(&a.ty, &b.ty))
                    && ty_ok(&want.ret, &have.ret);
                if !same {
                    self.push(
                        "E1312",
                        format!(
                            "`{}` in `impl {} for {}` is {}, the interface says {}",
                            want.name,
                            im.interface,
                            im.for_ty,
                            Self::sig_text(have),
                            Self::sig_text(want)
                        ),
                        None,
                        Some(have.at),
                        Some(format!(
                            "expected `{}` here, because of the signature in `{}`",
                            Self::sig_text(want),
                            im.interface
                        )),
                    );
                }
            }
        }
    }

    // ------------------------------------------------------ scopes

    /// The variable a name means here: the nearest one around, unless a
    /// function of the name is written nearer.
    fn find_var(&self, n: &str) -> Option<&Var> {
        self.scope_of(n).and_then(|at| self.scopes[at].get(n))
    }

    /// The scope that holds the variable a name means here.
    fn scope_of(&self, n: &str) -> Option<usize> {
        let mut blocks = self.blocks.iter().rev().peekable();
        for at in (0..self.scopes.len()).rev() {
            if self.scopes[at].contains_key(n) {
                return Some(at);
            }
            while let Some(b) = blocks.next_if(|b| b.scope >= at) {
                if b.scope == at && b.pulls.contains_key(n) {
                    return None;
                }
            }
        }
        None
    }

    /// The signature of the function a name means here, where it means no
    /// variable: the function written in the nearest block around, whatever
    /// else in the file is called so.
    fn fn_named(&self, n: &str) -> Option<&types::FnSig> {
        let at = self.blocks.iter().rev().find_map(|b| b.pulls.get(n));
        // By the name alone only what the lowering wrote is found (an
        // `impl`'s function): a function of the file's that no block around
        // holds is not what the name means here, and a built-in of that
        // name is cig's.
        at.and_then(|at| self.prog.fns.get(at))
            .or_else(|| self.fns.get(n).filter(|_| n.starts_with("_cg_")))
    }

    /// What the function a name means here writes and gives back. A name
    /// that can mean something else when the line runs has what every
    /// function of that name does; a variable has what the function values
    /// bound to it do, and a parameter that holds a function is not
    /// followed (the reference says so).
    fn effects_of(&self, n: &str) -> Option<&crate::effects::Effects> {
        if self.unsure(n) {
            return self.effects.get(n);
        }
        if self.find_var(n).is_some() {
            return self.effects.pack(n);
        }
        match self.blocks.iter().rev().find_map(|b| b.pulls.get(n)) {
            Some(at) => self.effects.pull(*at),
            None => self.effects.get(n),
        }
    }

    /// Can a name mean something else when this line runs? What a function
    /// reads from the blocks around it is what they hold when it is called.
    /// One of them can bring the name further down than the function is
    /// written, and a `pull` can be called before a line above it has run.
    /// Until then the name is what it was outside: the static type is that
    /// of the one the checker sees, and nothing is proven by it.
    fn unsure(&self, n: &str) -> bool {
        let at = self.scope_of(n);
        if at.is_some_and(|at| at >= self.own_from) {
            return false;
        }
        let function = self
            .blocks
            .iter()
            .rev()
            .find(|b| b.pulls.contains_key(n))
            .map(|b| b.scope);
        let nearest = at.max(function);
        let further_down = |b: &Names| {
            b.scope < self.own_from
                && b.coming.contains(n)
                && nearest.is_none_or(|at| b.scope >= at)
        };
        let early = at.is_some_and(|at| at < self.pull_from && self.scopes[at][n].hides);
        early || self.blocks.iter().any(further_down)
    }

    /// Is a name one of cig's own here, a built-in's or a module's, and
    /// nothing of the file's?
    fn is_cigs(&self, n: &str) -> bool {
        self.find_var(n).is_none() && self.fn_named(n).is_none() && !self.unsure(n)
    }

    /// What a function reads around it: `own_from` and, for a `pull`,
    /// `pull_from` start at the scope pushed next.
    fn enter_function(&mut self, is_pull: bool) -> (usize, usize) {
        let before = (self.own_from, self.pull_from);
        self.own_from = self.scopes.len();
        if is_pull {
            self.pull_from = self.scopes.len();
        }
        before
    }

    fn leave_function(&mut self, before: (usize, usize)) {
        (self.own_from, self.pull_from) = before;
    }

    fn define(&mut self, n: &str, ty: Ty, mutable: bool, annotated: bool) {
        let hides = self.find_var(n).is_some()
            || self.fn_named(n).is_some()
            || stdlib::is_module(n)
            || stdlib::function(None, n).is_some();
        self.versions += 1;
        if let Some(s) = self.scopes.last_mut() {
            s.insert(
                n.to_string(),
                Var {
                    declared: ty.clone(),
                    ty,
                    mutable,
                    annotated,
                    said: annotated,
                    konst: None,
                    decl: 0,
                    narrowed: false,
                    stick_of: None,
                    proven: true,
                    hides,
                    version: self.versions,
                    rem: None,
                    made: None,
                    param_of: None,
                },
            );
        }
    }

    /// A `roll` with no written type has, from the line that declares it,
    /// the widest type any assignment gives it: an earlier pass over the
    /// file found it. What it is first set to still narrows it.
    fn seed(&mut self, n: &str, at: Span) {
        let decl = at.start;
        let wide = self.seeds.get(&decl).cloned();
        let mut made_any = None;
        if let Some(v) = self.scopes.last_mut().and_then(|s| s.get_mut(n)) {
            v.decl = decl;
            if let Some(w) = wide {
                let first = v.declared.clone();
                let w = wider(&w, &first);
                if has_any(&w) && !has_any(&first) {
                    made_any = Some((first.clone(), w.clone()));
                }
                v.ty = match &w {
                    Ty::Opt(i)
                        if !matches!(first, Ty::Any | Ty::Null | Ty::Opt(_))
                            && assignable(&first, i) =>
                    {
                        first
                    }
                    _ => w.clone(),
                };
                v.declared = w;
            }
        }
        // An `Any` nobody wrote, as an untyped parameter is (#22 L1): said
        // at medium, and an error at full, for a name the file declares.
        if let Some((first, w)) = made_any {
            let msg = format!("`{n}` is `{w}`: it starts as a `{first}` and is given another type later; write its type");
            let hint = format!(
                "write `roll {n}: {first} = ...` to hold it to that, or `roll {n}: {w} = ...` to say the other is meant"
            );
            // Whether it is said depends on who wrote the declaration: the
            // caller knows which text is the file's own.
            let before = self.diags.len();
            self.push("W1230", msg, Some(at), None, Some(hint));
            if self.diags.len() > before {
                let d = self.diags.pop().expect("just pushed");
                self.any_rolls.push((at.start, d));
            }
        }
    }

    /// Is a value of this type held by reference, so that a second name for
    /// it reaches the same value?
    fn shared_ty(&self, t: &Ty) -> bool {
        match t {
            Ty::Record(n, _) | Ty::Enum(n, _) => !self.prog.is_copy(n),
            Ty::List(_) | Ty::Map(_) | Ty::KeyMap(..) | Ty::Set(_) | Ty::Any => true,
            Ty::Opt(i) => self.shared_ty(i),
            _ => false,
        }
    }

    /// The `stick` a write through `e` would change, and the other name the
    /// write goes through, if it is not the `stick`'s own: `g`, `g[0].x`,
    /// a `roll` or a loop's name bound to a part of one, or a part a
    /// function gives back of one.
    fn stick_reached(&self, e: &Expr) -> Option<(String, Option<String>)> {
        let mut base = e;
        while let ExprKind::Member { object, .. } | ExprKind::Index { object, .. } = &base.kind {
            base = object;
        }
        match &base.kind {
            ExprKind::Ident(n) => {
                let var = self.find_var(n)?;
                if !var.mutable {
                    return Some((n.clone(), None));
                }
                var.stick_of.clone().map(|s| (s, Some(n.clone())))
            }
            ExprKind::Call { callee, args } => {
                let ExprKind::Ident(f) = &callee.kind else {
                    return None;
                };
                let fx = self.effects_of(f)?;
                args.iter().enumerate().find_map(|(i, a)| {
                    if fx.returns.get(i) != Some(&true) {
                        return None;
                    }
                    self.stick_reached(a)
                        .map(|(s, _)| (s, Some(format!("{f}(...)"))))
                })
            }
            _ => None,
        }
    }

    /// The name `e` is a part of: `grid` for `grid[0]` and `grid.rows`, and
    /// for `first(grid)` when `first` gives back a part of what it is handed.
    /// A name by itself is not a part of anything.
    fn part_root(&self, e: &Expr) -> Option<String> {
        let mut base = e;
        let mut steps = 0;
        while let ExprKind::Member { object, .. } | ExprKind::Index { object, .. } = &base.kind {
            base = object;
            steps += 1;
        }
        match &base.kind {
            ExprKind::Ident(n) if steps > 0 => Some(n.clone()),
            ExprKind::Call { callee, args } => {
                let ExprKind::Ident(f) = &callee.kind else {
                    return None;
                };
                let fx = self.effects_of(f)?;
                args.iter().enumerate().find_map(|(i, a)| {
                    if fx.returns.get(i) != Some(&true) {
                        return None;
                    }
                    match &a.kind {
                        ExprKind::Ident(n) => Some(n.clone()),
                        _ => self.part_root(a),
                    }
                })
            }
            _ => None,
        }
    }

    /// Does a binding move a value of this type at full: a list, a map, a
    /// set, a channel, or a record without `derive(Copy)`? As the ownership
    /// check has it.
    fn moves_ty(&self, t: &Ty) -> bool {
        match t {
            Ty::Record(n, _) => !self.prog.is_copy(n),
            Ty::List(_) | Ty::Map(_) | Ty::KeyMap(..) | Ty::Set(_) | Ty::Channel(_) => true,
            Ty::Opt(i) => self.moves_ty(i),
            _ => false,
        }
    }

    /// Note, for the ownership check, that the statement at `at` gives a name
    /// a part of a named value.
    fn note_part(&mut self, at: usize, value: &Expr, t: &Ty) {
        if self.moves_ty(t) {
            if let Some(r) = self.part_root(value) {
                self.parts.insert(at, r);
            }
        }
    }

    /// E1215 for a write that reaches a `stick` (#22 D2). `how` finishes the
    /// sentence "`a` is a `stick` and ...". With `only_other`, a write
    /// through the `stick`'s own name is left to the check that names it.
    fn stick_write(&mut self, target: &Expr, how: &str, span: Span, only_other: bool) {
        if !self.d2_applies() {
            return;
        }
        let Some((stick, via)) = self.stick_reached(target) else {
            return;
        };
        let (msg, hint) = match via {
            None if only_other => return,
            None => (
                format!("`{stick}` is a `stick` and {how}"),
                format!("declare it with `roll {stick} = ...` if it has to change, or hand over `{stick}.copy()`"),
            ),
            Some(v) => (
                format!("`{stick}` is a `stick` and {how}: `{v}` is another name for what it holds"),
                format!("give `{v}` a copy of its own with `.copy()`, or declare `{stick}` with `roll`"),
            ),
        };
        self.err("E1215", msg, span, Some(hint));
    }

    /// `name`, a `roll` or a loop's name, now stands for what `value`
    /// reaches: a part of a `stick`, or a value of its own.
    fn point_at_stick(&mut self, name: &str, value: &Expr, t: &Ty) {
        let of = if self.shared_ty(t) {
            self.stick_reached(value).map(|(s, _)| s)
        } else {
            None
        };
        self.set_all(name, move |v| v.stick_of = of.clone());
    }

    /// A call of a function that writes through a parameter writes through
    /// the argument: `add(a)` changes `a` when `add` pushes to what it is
    /// given.
    fn writes_through_call(&mut self, callee: &Expr, args: &[Expr]) {
        if !self.d2_applies() {
            return;
        }
        let ExprKind::Ident(f) = &callee.kind else {
            return;
        };
        if f == "_cg_layer_into" && args.len() == 2 {
            // `x into xs` adds to a list. Into a path it writes a file, and
            // into a channel it sends, which changes neither name.
            let holds = path_root_name(&args[1])
                .and_then(|r| self.find_var(r))
                .is_some_and(|v| {
                    matches!(
                        strip_opt(&v.declared),
                        Ty::List(_) | Ty::Map(_) | Ty::KeyMap(..) | Ty::Set(_)
                    )
                });
            if holds {
                self.stick_write(&args[1], "`into` would add to it", args[1].span, false);
            }
            return;
        }
        let Some(fx) = self.effects_of(f).cloned() else {
            return;
        };
        for (i, a) in args.iter().enumerate() {
            if fx.params.get(i) == Some(&true) {
                let how = format!("`{f}` writes through what it is given");
                self.stick_write(a, &how, a.span, false);
            }
        }
    }

    /// Remember that the `stick` just defined is always `v`.
    fn set_const(&mut self, n: &str, v: i64) {
        if let Some(var) = self.scopes.last_mut().and_then(|s| s.get_mut(n)) {
            if !var.mutable {
                var.konst = Some(v);
            }
        }
    }

    /// The whole number an expression always is, when the checker can see it
    /// without running anything: written out, or a `stick` of such, through
    /// `+ - * / %` (#22, L5 and L6). A quotient that is not whole is a float
    /// and is not folded.
    fn fold(&self, e: &Expr) -> Option<i64> {
        match &e.kind {
            ExprKind::Int(v) => Some(*v),
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => self.fold(expr)?.checked_neg(),
            ExprKind::Ident(n) => self
                .find_var(n)
                .filter(|v| !v.mutable)
                .and_then(|v| v.konst),
            ExprKind::Binary { op, lhs, rhs } => {
                let (a, b) = (self.fold(lhs)?, self.fold(rhs)?);
                match op {
                    BinOp::Add => a.checked_add(b),
                    BinOp::Sub => a.checked_sub(b),
                    BinOp::Mul => a.checked_mul(b),
                    BinOp::Div if b != 0 && a.checked_rem(b) == Some(0) => a.checked_div(b),
                    BinOp::Rem if b != 0 => a.checked_rem(b),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Is this divisor certainly zero (`0`, `0.0`, or a `stick` of `0`)?
    fn zero(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Float(f) => *f == 0.0,
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => matches!(&expr.kind, ExprKind::Float(f) if *f == 0.0) || self.fold(e) == Some(0),
            _ => self.fold(e) == Some(0),
        }
    }

    /// The root of a path (`a`, `a.b`, `a[i]`, `a.b[i].c`), when it
    /// resolves to a `stick`. A `roll`, a parameter, a loop variable or a
    /// name the checker does not know returns `None`: the rule is strict
    /// but never false.
    fn stick_root(&self, e: &Expr) -> Option<String> {
        let root = path_root_name(e)?;
        let var = self.find_var(root)?;
        if var.mutable {
            return None;
        }
        Some(root.to_string())
    }

    /// At medium and above, a `stick` is deeply immutable through that
    /// name (#22, D2, rule (a)): no field write, no index write, and
    /// none of the methods in `STICK_MUTATORS` through the path rooted
    /// at it. At mild the rule is CigScript's, which accepts them.
    fn d2_applies(&self) -> bool {
        matches!(self.strength, Some(Strength::Medium) | Some(Strength::Full))
    }

    /// Emit E1215 for a write through a `stick`-bound path (#22, D2).
    /// `what_writes` is a short phrase that names the write, in the shape
    /// of the sentence "a `stick` and its {what_writes} cannot be
    /// assigned through it" or similar. The hint names `roll`.
    fn stick_mutation(&mut self, root: &str, what_writes: &str, span: Span) {
        self.err(
            "E1215",
            format!(
                "`{root}` is a `stick` and its {what_writes} cannot be assigned through it"
            ),
            span,
            Some(format!(
                "declare it with `roll {root} = ...` if it has to change; a `stick` is deeply immutable at medium and above"
            )),
        );
    }

    /// `x / 0` and `x % 0`, found before the program runs (E502).
    fn check_divisor(&mut self, lhs: &Ty, divisor: &Expr, op: &str) {
        let numeric = matches!(strip_opt(lhs), Ty::Int | Ty::Float | Ty::Sized(_));
        if numeric && self.zero(divisor) {
            let (what, text) = (
                if op == "%" { "modulo" } else { "division" },
                self.text_of(divisor.span),
            );
            let note = if matches!(divisor.kind, ExprKind::Int(_) | ExprKind::Float(_)) {
                String::new()
            } else {
                format!("`{text}` is always 0 here; ")
            };
            self.err(
                "E502",
                format!("{what} by zero"),
                divisor.span,
                Some(format!(
                    "{note}the program would stop here when it runs; check the divisor first"
                )),
            );
        }
    }

    fn narrow(&mut self, n: &str, ty: Ty) {
        if let Some(v) = self.find_var(n).cloned() {
            if let Some(s) = self.scopes.last_mut() {
                // The name's own scope: its entry is the one to change.
                if let Some(own) = s.get_mut(n) {
                    own.ty = ty;
                    return;
                }
                s.insert(
                    n.to_string(),
                    Var {
                        ty,
                        narrowed: true,
                        ..v
                    },
                );
            }
        }
    }

    /// Changes a name's entry and the narrowed copies of it in the scopes
    /// inside. A name of an outer scope that it shadows is another name.
    fn set_all(&mut self, n: &str, f: impl Fn(&mut Var)) {
        for s in self.scopes.iter_mut().rev() {
            if let Some(v) = s.get_mut(n) {
                f(v);
                if !v.narrowed {
                    break;
                }
            }
        }
    }

    /// A `stick` is never assigned, so what a check found about one stays.
    fn reset_narrowing(&mut self, names: &HashSet<String>) {
        for n in names {
            // It may hold another value from here on.
            self.versions += 1;
            let version = self.versions;
            self.set_all(n, |v| {
                if v.mutable {
                    v.ty = v.declared.clone();
                    v.version = version;
                }
            });
        }
    }

    /// The name `n` is assigned: it holds another value from here on.
    fn bump(&mut self, n: &str) {
        self.versions += 1;
        let version = self.versions;
        self.set_all(n, |v| v.version = version);
    }

    /// `(a - a % d) / d`, with the remainder written there or taken into a
    /// `stick` while `a` and `d` held what they hold now: the difference is
    /// a multiple of `d`, so the division is exact and gives an `Int`.
    fn divides(&self, l: &Expr, r: &Expr) -> bool {
        let (
            ExprKind::Binary {
                op: BinOp::Sub,
                lhs,
                rhs: rest,
            },
            ExprKind::Ident(d),
        ) = (&l.kind, &r.kind)
        else {
            return false;
        };
        let ExprKind::Ident(a) = &lhs.kind else {
            return false;
        };
        match &rest.kind {
            ExprKind::Binary {
                op: BinOp::Rem,
                lhs: x,
                rhs: y,
            } => matches!((&x.kind, &y.kind),
                (ExprKind::Ident(x), ExprKind::Ident(y)) if x == a && y == d),
            ExprKind::Ident(low) => {
                let (Some(lv), Some(av), Some(dv)) =
                    (self.find_var(low), self.find_var(a), self.find_var(d))
                else {
                    return false;
                };
                lv.rem.as_ref().is_some_and(|(x, xv, y, yv)| {
                    x == a && y == d && *xv == av.version && *yv == dv.version
                })
            }
            _ => false,
        }
    }

    /// Is the value of `e` proven to be a `want`: an empty list or map
    /// written out, or a proven value whose type or shape proves it?
    fn proven_value(&self, e: &Expr, found: &Ty, want: &Ty) -> bool {
        let empty = match &e.kind {
            ExprKind::List(items) => items.is_empty(),
            ExprKind::Map(entries) => entries.is_empty(),
            _ => false,
        } && matches!(strip_opt(want), Ty::List(_) | Ty::Map(_));
        empty || (self.trusted(e) && self.proves_value(e, found, want))
    }

    /// The type each name that can be assigned has at this point, scope by
    /// scope, with the type it was declared.
    fn flow(&self) -> Flow {
        self.scopes
            .iter()
            .map(|s| {
                s.iter()
                    .filter(|(_, v)| v.mutable)
                    .map(|(n, v)| (n.clone(), (v.ty.clone(), v.declared.clone())))
                    .collect()
            })
            .collect()
    }

    /// Goes back to what `flow` read, to start another path from the same
    /// point. A name an assignment widened since keeps the wider type.
    fn set_flow(&mut self, f: &Flow) {
        for (s, saved) in self.scopes.iter_mut().zip(f) {
            for (n, (ty, declared)) in saved {
                if let Some(v) = s.get_mut(n) {
                    v.ty = if v.declared == *declared {
                        ty.clone()
                    } else {
                        v.declared.clone()
                    };
                }
            }
        }
    }

    /// Where paths meet: a name keeps what a null check or an assignment
    /// found only when every path that gets here found the same.
    fn join_flow(&mut self, paths: &[Flow]) {
        let Some((first, rest)) = paths.split_first() else {
            return;
        };
        for (i, s) in self.scopes.iter_mut().enumerate() {
            let Some(saved) = first.get(i) else { continue };
            for (n, (ty, declared)) in saved {
                let Some(v) = s.get_mut(n) else { continue };
                let same = v.declared == *declared
                    && rest.iter().all(|p| {
                        p.get(i)
                            .and_then(|q| q.get(n))
                            .is_some_and(|(t, d)| t == ty && d == declared)
                    });
                v.ty = if same { ty.clone() } else { v.declared.clone() };
            }
        }
    }

    /// What running `ss` may assign: the names it assigns itself and, when
    /// it calls anything, the names a function or a function value assigns.
    fn writes(&self, ss: &[Stmt]) -> HashSet<String> {
        let mut names = assigned(ss);
        if calls(ss) {
            names.extend(self.closure_assigned.iter().cloned());
        }
        names
    }

    /// The names a function body or a function value cannot take a null
    /// check on from where it is written: it runs later, and each of these
    /// may have been assigned by then.
    fn late_writes(&self) -> HashSet<String> {
        let mut names = self.closure_assigned.clone();
        names.extend(self.top_assigned.iter().cloned());
        for f in &self.fn_assigned {
            names.extend(f.iter().cloned());
        }
        names
    }

    /// Facts a condition makes known: `x != null` narrows `x: T?` to `T`.
    fn facts(&self, c: &Expr, positive: bool) -> Vec<(String, Ty)> {
        match &c.kind {
            ExprKind::Unary {
                op: UnOp::Not,
                expr,
            } => self.facts(expr, !positive),
            ExprKind::Binary {
                op: BinOp::And,
                lhs,
                rhs,
            } if positive => {
                let mut f = self.facts(lhs, true);
                f.extend(self.facts(rhs, true));
                f
            }
            ExprKind::Binary {
                op: BinOp::Or,
                lhs,
                rhs,
            } if !positive => {
                let mut f = self.facts(lhs, false);
                f.extend(self.facts(rhs, false));
                f
            }
            ExprKind::Binary {
                op: op @ (BinOp::Ne | BinOp::Eq),
                lhs,
                rhs,
            } => {
                let non_null = (*op == BinOp::Ne) == positive;
                if !non_null {
                    return vec![];
                }
                let name = match (&lhs.kind, &rhs.kind) {
                    (ExprKind::Ident(n), ExprKind::Null) | (ExprKind::Null, ExprKind::Ident(n)) => {
                        n
                    }
                    _ => return vec![],
                };
                match self.find_var(name).map(|v| &v.ty) {
                    Some(Ty::Opt(inner)) => vec![(name.clone(), (**inner).clone())],
                    _ => vec![],
                }
            }
            _ => vec![],
        }
    }

    fn apply_facts(&mut self, f: Vec<(String, Ty)>) {
        for (n, t) in f {
            self.narrow(&n, t);
        }
    }

    // ------------------------------------------------------ statements

    fn block(&mut self, b: &Block) {
        self.scopes.push(HashMap::new());
        self.stmts(&b.stmts);
        self.scopes.pop();
    }

    fn stmts(&mut self, ss: &[Stmt]) {
        let mut names = Names {
            scope: self.scopes.len().saturating_sub(1),
            coming: HashSet::new(),
            pulls: HashMap::new(),
        };
        for s in ss {
            match s {
                Stmt::Declare { name, .. } => {
                    names.coming.insert(name.clone());
                }
                Stmt::Chain(c) => {
                    names.coming.insert(c.name.clone());
                }
                Stmt::Pull(f) => {
                    names.pulls.insert(f.name.clone(), f.span.start);
                }
                _ => {}
            }
        }
        self.blocks.push(names);
        self.stmts_in_order(ss);
        self.blocks.pop();
    }

    fn stmts_in_order(&mut self, ss: &[Stmt]) {
        let mut i = 0;
        while i < ss.len() {
            let arms = ss[i..].iter().take_while(|s| is_match_arm(s)).count();
            if arms > 0 {
                self.match_arms(&ss[i..i + arms]);
                i += arms;
            } else {
                let guard = guard_of(&ss[i]);
                self.stmt(&ss[i]);
                let brought = match &ss[i] {
                    Stmt::Declare { name, .. } => Some(name),
                    Stmt::Chain(c) => Some(&c.name),
                    _ => None,
                };
                if let (Some(name), Some(b)) = (brought, self.blocks.last_mut()) {
                    b.coming.remove(name);
                }
                if let Some(g) = guard {
                    let left_out = self.audit.len();
                    self.guard_decision(ss, i, &g);
                    if self.audit.len() == left_out && !self.param_guards.contains(&g.span.start) {
                        self.stays(&g);
                    }
                }
                i += 1;
            }
        }
    }

    /// The arms of one lowered `match`. One of them runs, so what is known
    /// after the match is what every arm that reaches its end agrees on.
    fn match_arms(&mut self, arms: &[Stmt]) {
        let mut paths: Vec<Flow> = Vec::new();
        for a in arms {
            let before = self.flow();
            self.arm = Some(false);
            self.stmt(a);
            let ended = self.arm.take().unwrap_or(false);
            let after = self.flow();
            if arm_is_guarded(a) {
                // A guard that fails goes on to the next arm, with whatever
                // the guard did.
                self.join_flow(&[before, after.clone()]);
            } else {
                self.set_flow(&before);
            }
            if !ended {
                paths.push(after);
            }
        }
        self.join_flow(&paths);
    }

    fn unwrap_check<'e>(&self, e: &'e Expr) -> Option<(&'e Expr, Option<Ty>)> {
        if let ExprKind::Call { callee, args } = &e.kind {
            if let ExprKind::Ident(n) = &callee.kind {
                if n == "_cg_check" && args.len() == 3 && self.find_var(n).is_none() {
                    return Some((&args[0], decode(&args[1])));
                }
            }
        }
        None
    }

    fn diverges(b: &Block) -> bool {
        matches!(
            b.stmts.last(),
            Some(Stmt::Snuff { .. } | Stmt::Cough { .. } | Stmt::Break(_) | Stmt::Continue(_))
        )
    }

    fn stmt(&mut self, s: &Stmt) {
        // Where a check that coughs can be declared for this statement.
        let outer = if matches!(s, Stmt::Pull(_)) {
            self.stmt_end
        } else {
            std::mem::replace(&mut self.stmt_end, stmt_tail(s))
        };
        self.stmt_inner(s);
        self.stmt_end = outer;
    }

    fn stmt_inner(&mut self, s: &Stmt) {
        match s {
            Stmt::Declare {
                name,
                mutable,
                value,
                span,
            } => {
                self.own_type_of(name, *span);
                self.binds_a_module(name, value, *span);
                let bind = self.prog.bindings.get(&span.start).cloned();
                let bind = bind.map(|b| self.arm_ty(b, value));
                if let Some(b) = &bind {
                    self.validate_ty(b, At::default(), Some(*span), &[]);
                }
                // What the value always is, when it can be worked out here.
                let folded = {
                    let seen = self.unwrap_check(value).map(|(i, _)| i).unwrap_or(value);
                    self.fold(seen)
                };
                let (ty, annotated) = if let Some((inner, d)) = self.unwrap_check(value) {
                    match bind.or(d) {
                        Some(dt) => {
                            self.hint_pack(inner, &dt);
                            let it = self.infer(inner);
                            self.last_found = Some(it.clone());
                            let hint = format!(
                                "expected `{dt}` here, because `{name}` is declared as `{dt}`"
                            );
                            self.expect(inner, &it, &dt, "E1201", hint);
                            (dt, true)
                        }
                        None => (self.infer(inner), false),
                    }
                } else if let Some(b) = bind {
                    // `stick x: T = e`, its check a statement after it.
                    self.guarded = Some((value.span.start, value.span.end));
                    self.hint_pack(value, &b);
                    let it = self.infer(value);
                    self.last_found = Some(it.clone());
                    self.guarded = None;
                    let hint =
                        format!("expected `{b}` here, because `{name}` is declared as `{b}`");
                    self.expect(value, &it, &b, "E1201", hint);
                    (b, true)
                } else if name.starts_with("__cg_v") {
                    // `snuff e` in a function with a result type: checked here,
                    // where the value is.
                    let t = self.infer(value);
                    self.last_found = Some(t.clone());
                    let ret = self
                        .ctx
                        .last()
                        .and_then(|c| c.ret.clone().map(|r| (r, c.name.clone())));
                    if let Some((rt, f)) = ret {
                        let hint =
                            format!("expected `{rt}` here, because of the result type of `{f}`");
                        self.expect(value, &t, &rt, "E1217", hint);
                    }
                    (t, false)
                } else {
                    self.guarded = Some((value.span.start, value.span.end));
                    let t = self.infer(value);
                    self.guarded = None;
                    if let (Ty::Sized(sz), Some(v)) = (&t, folded) {
                        // Out of range, and the checker can see it (L5).
                        let (lo, hi) = sz.range();
                        if v < lo || v > hi {
                            let shown = self.text_of(value.span);
                            self.err(
                                "E1510",
                                format!("`{shown}` is {v}, outside `{}` ({lo} to {hi})", sz.name()),
                                value.span,
                                Some(format!(
                                    "the numbers are known before the program runs; make `{name}` a wider type, or change the numbers"
                                )),
                            );
                        }
                    }
                    if let Ty::Sized(_) = &t {
                        // Sized arithmetic, range-checked where it is bound.
                        let text = format!("; {}", crate::lower::guard(name, &t, name));
                        self.resolutions.push(Resolution::Insert {
                            at: value.span.end,
                            text,
                        });
                    }
                    (
                        if *mutable && matches!(t, Ty::Null) {
                            Ty::Any
                        } else {
                            t
                        },
                        false,
                    )
                };
                // A `Map<K, V>` starts empty: its entries go in through
                // `m[k] = v`, which hashes the key (#38).
                if let (Ty::KeyMap(..), ExprKind::Map(entries)) = (&ty, &value.kind) {
                    if !entries.is_empty() {
                        self.err(
                            "E1201",
                            format!("a `{ty}` written out starts empty: `{{}}`"),
                            value.span,
                            Some(
                                "add each entry with `m[k] = v`; a map written out has text keys"
                                    .into(),
                            ),
                        );
                    }
                }
                // A copy record bound from a place is a copy (#22 D3 (i)).
                let given = self.unwrap_check(value).map(|(i, _)| i).unwrap_or(value);
                self.copy_out(given, &ty);
                let said = annotated || !*mutable && self.said(given);
                self.define(name, ty, *mutable, annotated);
                self.set_all(name, |v| v.said = said);
                if *mutable && !annotated {
                    self.seed(name, *span);
                }
                if *mutable && self.d2_applies() {
                    let t = self.lookup(name);
                    self.point_at_stick(name, given, &t);
                }
                let held = self.lookup(name);
                self.note_part(span.start, given, &held);
                // A name with a written type is checked as it is bound, or
                // proven; another is as proven as what it was given.
                let trusted = self.trusted(given);
                match self.last_found.take() {
                    Some(found) => {
                        self.entered.insert(name.clone(), (found, trusted));
                    }
                    None => {
                        self.entered.remove(name);
                    }
                }
                if !annotated && (!trusted || self.in_doubt(Doubt::Of(span.start))) {
                    self.doubt(name);
                }
                // A `stick` given what a function with no written result
                // gives holds that from here on.
                if !*mutable {
                    if let Some(t) = self.shown(given).cloned() {
                        self.set_all(name, move |v| v.made = Some(t.clone()));
                    }
                }
                // What a pattern takes out of a value (`stick a = __cg_m1.a`)
                // has its type from the lowering and no check written after
                // it: it is as proven as the value matched.
                if annotated && self.pattern_part(given) == Some(false) {
                    self.doubt(name);
                }
                // The check of a declared type says nothing of a type
                // parameter in it: such a name is as proven as its value.
                let of = self.lookup(name);
                if annotated && names_a_parameter(&of) {
                    let found = self.entered.get(name).map(|(t, _)| t.clone());
                    let found = found.unwrap_or(Ty::Any);
                    if !(trusted && self.proves_value(given, &found, &of)) {
                        self.doubt(name);
                    }
                }
                self.know_name(
                    if *mutable {
                        known::Name::Roll { at: span.start }
                    } else {
                        known::Name::Stick { at: span.start }
                    },
                    name,
                );
                if !*mutable {
                    // `stick low = v % BASE`: what `(v - low) / BASE` needs.
                    if let ExprKind::Binary {
                        op: BinOp::Rem,
                        lhs,
                        rhs,
                    } = &given.kind
                    {
                        if let (ExprKind::Ident(a), ExprKind::Ident(d)) = (&lhs.kind, &rhs.kind) {
                            let of = self
                                .find_var(a)
                                .zip(self.find_var(d))
                                .map(|(x, y)| (a.clone(), x.version, d.clone(), y.version));
                            self.set_all(name, move |v| v.rem = of.clone());
                        }
                    }
                }
                if let (false, Some(v)) = (*mutable, folded) {
                    self.set_const(name, v);
                }
            }
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => self.assign(target, *op, value, *span),
            Stmt::Pull(f) => self.pull(f),
            Stmt::Chain(c) => {
                for e in &c.steps {
                    self.infer(e);
                }
                self.define(&c.name, Ty::Any, false, false);
            }
            Stmt::Pack(p) => {
                for e in &p.roots {
                    self.infer(e);
                }
            }
            Stmt::Snuff { value, span } => {
                let ret = self
                    .ctx
                    .last()
                    .and_then(|c| c.ret.clone().map(|r| (r, c.name.clone())));
                if let Some(v) = value {
                    if matches!(&v.kind, ExprKind::Ident(n) if n.starts_with("__cg_v")) {
                        // checked where the value was bound
                        let t = self.infer(v);
                        self.gives(v, &t);
                        return;
                    }
                    let target = self.unwrap_check(v).map(|(i, _)| i).unwrap_or(v);
                    let t = self.infer(target);
                    self.copy_out(target, &t);
                    if self.ctx.last().is_some_and(|c| c.outs.is_some()) {
                        let out = self.way_out(target, &t);
                        if let Some(outs) = self.ctx.last_mut().and_then(|c| c.outs.as_mut()) {
                            outs.push(out);
                        }
                    }
                    if let Some((rt, f)) = ret {
                        let hint =
                            format!("expected `{rt}` here, because of the result type of `{f}`");
                        self.expect(target, &t, &rt, "E1217", hint);
                        self.gives(target, &t);
                    }
                } else if let Some(outs) = self.ctx.last_mut().and_then(|c| c.outs.as_mut()) {
                    // A `snuff` with nothing after it gives `null`.
                    outs.push(Out::Proven(Ty::Null));
                } else if let Some((rt, f)) = ret {
                    // A `snuff` with nothing after it gives `null`.
                    if !matches!(rt, Ty::Any | Ty::Null | Ty::Opt(_) | Ty::Never) {
                        self.err(
                            "E1217",
                            format!("`{f}` is declared `-> {rt}` and this `snuff` gives nothing"),
                            *span,
                            Some(format!(
                                "write a `{rt}` after `snuff`, or `cough`; a function that may give nothing is declared `-> {rt}?`"
                            )),
                        );
                    }
                }
            }
            Stmt::Exhale { values, .. } => {
                for v in values {
                    let t = self.infer(v);
                    self.keyed_show(v, &t);
                }
            }
            Stmt::Cough { value, .. } => {
                let t = self.infer(value);
                if let (Ty::Record(n, _) | Ty::Enum(n, _), Some(c)) = (&t, self.ctx.last()) {
                    if c.try_depth == 0
                        && !c.coughs.is_empty()
                        && !c
                            .coughs
                            .iter()
                            .any(|x| matches!(x, Ty::Record(m, _) | Ty::Enum(m, _) if m == n))
                    {
                        let list: Vec<String> = c.coughs.iter().map(|x| x.to_string()).collect();
                        let (f, list) = (c.name.clone(), list.join(", "));
                        self.err(
                            "E1218",
                            format!("`{f}` coughs `{n}`, which is not in its `coughs` list"),
                            value.span,
                            Some(format!("the list is `coughs {list}`; add `{n}` to it or handle it with ashtray")),
                        );
                    }
                }
            }
            Stmt::If {
                branches,
                otherwise,
                ..
            } => {
                // An arm of a lowered `match` is joined with the other arms,
                // by `match_arms`.
                let arm = self.arm.take().is_some();
                // What each path that reaches the end of the `if` knows.
                let mut paths: Vec<Flow> = Vec::new();
                let mut all_ended = true;
                let mut neg: Vec<(String, Ty)> = vec![];
                for (cond, blk) in branches {
                    self.scopes.push(HashMap::new());
                    self.apply_facts(neg.clone());
                    self.infer(cond);
                    let tested = self.flow();
                    let pos = self.facts(cond, true);
                    // Read before the block, which may assign the name.
                    let nf = self.facts(cond, false);
                    self.apply_facts(pos);
                    self.block(blk);
                    let ended = ends(&blk.stmts, Some(&self.exits)) || Self::diverges(blk);
                    if arm {
                        self.scopes.pop();
                        self.arm = Some(ended);
                        // After `null => ...` with no guard, the arms that
                        // follow see a value that is not null.
                        if let ExprKind::Binary {
                            op: BinOp::And,
                            rhs,
                            ..
                        } = &cond.kind
                        {
                            if !arm_is_guarded(s) {
                                let f = self.facts(rhs, false);
                                self.apply_facts(f);
                            }
                        }
                        return;
                    }
                    all_ended &= ended;
                    if !ended {
                        paths.push(self.flow());
                    }
                    self.scopes.pop();
                    self.set_flow(&tested);
                    neg.extend(nf);
                }
                if let Some(b) = otherwise {
                    self.scopes.push(HashMap::new());
                    self.apply_facts(neg.clone());
                    self.block(b);
                    if !(ends(&b.stmts, Some(&self.exits)) || Self::diverges(b)) {
                        paths.push(self.flow());
                    }
                    self.scopes.pop();
                    self.join_flow(&paths);
                } else {
                    // `if x == null { snuff ... }`: x is not null from
                    // here on, because every branch left. `if x == null
                    // { x = "d" }`: the branch that stays set it.
                    let held: Vec<(String, Ty)> = neg
                        .into_iter()
                        .filter(|(n, t)| {
                            all_ended
                                || paths.iter().all(|p| {
                                    p.iter()
                                        .rev()
                                        .find_map(|s| s.get(n))
                                        .is_some_and(|(ty, _)| ty == t)
                                })
                        })
                        .collect();
                    paths.push(self.flow());
                    self.join_flow(&paths);
                    self.apply_facts(held);
                }
            }
            Stmt::While { cond, body, .. } => {
                // A turn starts after any earlier turn, and the loop ends
                // after any number of them: what a turn may assign is not
                // known at either point.
                let writes = self.writes(&body.stmts);
                self.reset_narrowing(&writes);
                self.infer(cond);
                let pos = self.facts(cond, true);
                self.scopes.push(HashMap::new());
                self.apply_facts(pos);
                self.block(body);
                self.scopes.pop();
                self.reset_narrowing(&writes);
                if !has_break(&body.stmts) {
                    // `while x == null { ... }` ends only once x is not null.
                    let neg = self.facts(cond, false);
                    self.apply_facts(neg);
                }
            }
            Stmt::For {
                var,
                iter,
                body,
                span,
            } => {
                let writes = self.writes(&body.stmts);
                self.reset_narrowing(&writes);
                let it = self.infer(iter);
                self.must_be_value(iter, &it, "it is looped over", iter.span);
                let keyed = self.keyed_iter(iter, &strip_opt(&it));
                // No check at run time sees into a set or a keyed map.
                let unseen = keyed.is_some();
                let el = match strip_opt(&it) {
                    _ if keyed.is_some() => keyed.unwrap_or(Ty::Any),
                    Ty::List(t) | Ty::ListView(t) => *t,
                    Ty::Map(_) => Ty::Text,
                    Ty::Text | Ty::Path => Ty::Text,
                    _ => Ty::Any,
                };
                let said = self.said(iter) && !writes.contains(var);
                self.scopes.push(HashMap::new());
                self.define(var, el.clone(), true, false);
                self.set_all(var, |v| v.said = said);
                if unseen || !self.trusted(iter) {
                    self.doubt(var);
                }
                if self.d2_applies() {
                    // Each item is a part of what is looped over.
                    self.point_at_stick(var, iter, &el);
                }
                if self.moves_ty(&el) {
                    let of = match &iter.kind {
                        ExprKind::Ident(n) => Some(n.clone()),
                        _ => self.part_root(iter),
                    };
                    if let Some(r) = of {
                        self.parts.insert(span.start, r);
                    }
                }
                self.know_name(known::Name::Loop { at: s.span().start }, var);
                self.block(body);
                self.scopes.pop();
                self.reset_narrowing(&writes);
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Try {
                body,
                catch_var,
                handler,
                finally,
                ..
            } => {
                let entry = self.flow();
                let mut writes = self.writes(&body.stmts);
                if let Some(c) = self.ctx.last_mut() {
                    c.try_depth += 1;
                }
                self.block(body);
                if let Some(c) = self.ctx.last_mut() {
                    c.try_depth -= 1;
                }
                if let Some(h) = handler {
                    let mut paths: Vec<Flow> = Vec::new();
                    if !(ends(&body.stmts, Some(&self.exits)) || Self::diverges(body)) {
                        paths.push(self.flow());
                    }
                    // The handler starts wherever the body stopped: what the
                    // body may have assigned by then is not known in it.
                    self.set_flow(&entry);
                    self.reset_narrowing(&writes);
                    self.scopes.push(HashMap::new());
                    if let Some(v) = catch_var {
                        self.define(v, Ty::Any, true, false);
                    }
                    self.block(h);
                    if !(ends(&h.stmts, Some(&self.exits)) || Self::diverges(h)) {
                        paths.push(self.flow());
                    }
                    self.scopes.pop();
                    self.join_flow(&paths);
                    writes.extend(self.writes(&h.stmts));
                }
                if let Some(f) = finally {
                    // `finally` runs however the body and the handler ended.
                    self.reset_narrowing(&writes);
                    self.block(f);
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
                    self.infer(l);
                }
                self.scopes.push(HashMap::new());
                if let Some(s) = state {
                    self.define(s, Ty::Any, true, false);
                }
                self.burn_depth += 1;
                self.block(body);
                if let Some(u) = unburn {
                    self.block(u);
                }
                self.burn_depth -= 1;
                self.scopes.pop();
            }
            Stmt::Expr(e) => {
                self.alone_at = Some((e.span.start, e.span.end));
                self.infer(e);
                self.alone_at = None;
            }
        }
    }

    fn pull(&mut self, f: &FnDecl) {
        if f.name.starts_with("_cg_") && !f.name.starts_with("_cg_impl_") {
            return; // the runtime prelude and lowered constructors
        }
        let sig = self
            .prog
            .fns
            .get(&f.span.start)
            .cloned()
            .or_else(|| self.fns.get(&f.name).cloned());
        // The body runs when the function is called, which may be after any
        // assignment to a name it reads: a null check made where the function
        // is written says nothing inside it, and nothing the body finds out
        // is known where it is written.
        self.own_type_of(&f.name, f.span);
        let outside = self.flow();
        let late = self.late_writes();
        self.reset_narrowing(&late);
        self.fn_assigned.push(assigned_deep(&f.body.stmts));
        self.open_fn(f, sig.as_ref());
        if let Some(s) = sig.as_ref().filter(|s| s.public) {
            self.handed_anything(f.span.start, s);
        }
        let around = self.enter_function(true);
        self.scopes.push(HashMap::new());
        self.enter_bounds(sig.as_ref());
        for (i, pn) in f.params.iter().enumerate() {
            let declared = sig
                .as_ref()
                .and_then(|s| s.params.get(i))
                .and_then(|p| p.ty.clone());
            let self_ty = if pn == "self" {
                self.impl_self.get(&f.name).cloned()
            } else {
                None
            };
            let annotated = declared.is_some();
            let sized = matches!(self_ty, Some(Ty::Sized(_)));
            let ty = declared.or(self_ty).unwrap_or(Ty::Any);
            // What the lowering wrote is called where nobody looks.
            let of = (matches!(ty, Ty::Fn(..)) && !f.name.starts_with("_cg_"))
                .then_some((f.span.start, i));
            self.define(pn, ty, true, annotated);
            self.set_all(pn, |v| v.param_of = of);
            self.know_name(
                known::Name::Param {
                    function: f.span.start,
                    index: i,
                },
                pn,
            );
            if sized {
                // A dispatcher picks the `impl` for any whole number.
                self.doubt(pn);
            }
        }
        let shown = sig
            .as_ref()
            .map(|s| shown_name(&s.name))
            .unwrap_or_else(|| f.name.clone());
        self.ctx.push(FnCtx {
            name: shown,
            at: Some(f.span.start),
            ret: sig.as_ref().and_then(|s| s.ret.clone()),
            coughs: sig.as_ref().map(|s| s.coughs.clone()).unwrap_or_default(),
            try_depth: 0,
            outs: self.deciding.contains(&f.span.start).then(Vec::new),
        });
        // A function is not inside the burn it is written in: it runs where
        // it is called.
        let burns = std::mem::take(&mut self.burn_depth);
        self.stmts(&f.body.stmts);
        self.burn_depth = burns;
        if let Some((rt, shown_fn)) = self
            .ctx
            .last()
            .and_then(|c| c.ret.clone().map(|r| (r, c.name.clone())))
        {
            self.every_path_returns(&f.body, &rt, &shown_fn);
        }
        if let Some(outs) = self.ctx.pop().and_then(|c| c.outs) {
            self.ways
                .insert(f.span.start, (outs, ends(&f.body.stmts, Some(&self.exits))));
        }
        self.bounds.pop();
        self.scopes.pop();
        self.leave_function(around);
        self.fn_assigned.pop();
        self.set_flow(&outside);
    }

    /// A function with a result that is not `T?` or `Null` has to `snuff`
    /// (or `cough`) on every path (E1217, at the closing brace).
    fn every_path_returns(&mut self, body: &Block, ret: &Ty, name: &str) {
        if matches!(ret, Ty::Any | Ty::Null | Ty::Opt(_) | Ty::Never) {
            return;
        }
        if ends(&body.stmts, Some(&self.exits)) {
            return;
        }
        let end = body.span.end;
        let close = Span::new(end.saturating_sub(1), end, body.span.line, body.span.col);
        let note = match body.stmts.last() {
            Some(Stmt::If {
                otherwise: None,
                span,
                ..
            }) => format!(
                "the `if` on line {} has no `else`, so a path falls out of `{name}` without a `snuff`",
                span.line
            ),
            Some(Stmt::If { span, .. }) => format!(
                "a branch of the `if` on line {} ends without a `snuff`",
                span.line
            ),
            Some(Stmt::While { span, .. } | Stmt::For { span, .. }) => format!(
                "the loop on line {} can end without a `snuff`",
                span.line
            ),
            Some(_) => "the last statement does not `snuff` or `cough`".to_string(),
            None => "the body is empty".to_string(),
        };
        self.err(
            "E1217",
            format!("`{name}` is declared `-> {ret}` and a path ends without giving one"),
            close,
            Some(format!(
                "{note}; end every path with `snuff` a `{ret}`, or `cough`"
            )),
        );
    }

    fn assign(&mut self, target: &AssignTarget, op: AssignOp, value: &Expr, span: Span) {
        // `_ = f()`: the result is meant to be dropped (#22, L4). It is a
        // `stick` of a name nothing can read.
        if matches!(target, AssignTarget::Var(n, _) if n == "_")
            && op == AssignOp::Set
            && self.find_var("_").is_none()
        {
            self.infer(value);
            self.locals += 1;
            self.resolutions.push(Resolution::Rename {
                start: span.start,
                end: span.start + 1,
                text: format!("stick __cg_u{}", self.locals),
            });
            return;
        }
        let sized_target = match target {
            AssignTarget::Var(n, _) => self
                .find_var(n)
                .is_some_and(|v| matches!(v.declared, Ty::Sized(_))),
            _ => false,
        };
        if sized_target {
            self.guarded = Some((value.span.start, value.span.end));
        }
        let vt = self.infer(value);
        self.guarded = None;
        self.copy_out(value, &vt);
        match target {
            AssignTarget::Var(n, _) => {
                if self.unsure(n) {
                    // Which of the two names of `n` this sets is not known.
                    self.unsafe_at.push(span.start);
                }
                let Some(var) = self.find_var(n).cloned() else {
                    return;
                };
                if let Some((at, i)) = var.param_of {
                    // From here on it is another function.
                    self.doubts.insert(Doubt::Gives(at, i));
                }
                if !var.mutable {
                    self.err(
                        "E1215",
                        format!("`{n}` is a `stick` and cannot be assigned to"),
                        span,
                        Some(format!(
                            "declare it with `roll {n} = ...` if it has to change"
                        )),
                    );
                    return;
                }
                if op == AssignOp::Div {
                    self.check_divisor(&var.declared, value, "/");
                }
                if op != AssignOp::Set {
                    // `x += 1` reads x first.
                    if let Ty::Opt(inner) = &var.ty {
                        self.err(
                            "E1209",
                            format!("`{n}` is `{inner}?` and may be null, but it is changed in place as a `{inner}`"),
                            span,
                            Some(format!(
                                "check it first (`if {n} != null {{ ... }}`), or set it with `{n} = ...`"
                            )),
                        );
                    }
                }
                let by = op.computes();
                if let Some(by) = by {
                    self.operator_fits(by, &strip_opt(&var.ty), &vt, span);
                }
                let new = match by {
                    None => vt.clone(),
                    Some(by) => arith(by, &var.declared, &vt),
                };
                if var.annotated {
                    let d = var.declared.clone();
                    if op == AssignOp::Set {
                        let hint =
                            format!("expected `{d}` here, because `{n}` is declared as `{d}`");
                        self.expect(value, &vt, &d, "E1201", hint);
                    }
                    // A typed `roll` is a boundary each time it is set: a value
                    // the checker cannot see, or a sized number's arithmetic, is
                    // checked before the name has it. (Behind that was too late: in
                    // a `try` the error is caught, and the name was read on.)
                    let unseen = by.is_some() || matches!(vt, Ty::Any);
                    let proven = match by {
                        None => self.proven_value(value, &vt, &d),
                        Some(by) => self.stays_a(&d, by, value, &vt),
                    };
                    let checked = crate::lower::ty::checks(&d);
                    if names_a_parameter(&d) && !proven {
                        // No check of it says what the type parameter is.
                        self.doubt(n);
                        self.unsafe_at.push(value.span.start);
                    }
                    let to = (n.as_str(), By::of(by, &d));
                    let shown = match to.1 {
                        By::Operand(_) => format!("what goes into `{n}`"),
                        _ => n.clone(),
                    };
                    if matches!(d, Ty::Sized(_)) || checked && !proven {
                        if !self.test_then_set(to, (&d, &shown), span.start, value, Test::Real) {
                            // It can't be written in front: nothing is believed.
                            self.unsafe_at.push(value.span.start);
                            let text =
                                format!("; {}", crate::lower::guard_with(n, &d, n, self.quick));
                            self.kept.push(Resolution::Insert {
                                at: value.span.end,
                                text,
                            });
                        }
                    } else if checked {
                        // Proven: by its shape (`(v - low) / BASE`), if its type is
                        // an `Any`. Then the check is written where every check
                        // stays. The audit keeps it.
                        self.test_then_set(to, (&d, &shown), span.start, value, Test::Audit);
                        if unseen && by.is_none() {
                            let text =
                                format!("; {}", crate::lower::guard_with(n, &d, n, self.quick));
                            self.kept.push(Resolution::Insert {
                                at: value.span.end,
                                text,
                            });
                        }
                    }
                    // a value that is certainly not null narrows a `T?`
                    // (`x += 1` on an x that was not null leaves it so.)
                    let sure = !matches!(vt, Ty::Opt(_) | Ty::Null | Ty::Any)
                        && if op == AssignOp::Set {
                            matches!(&d, Ty::Opt(i) if assignable(&vt, i))
                        } else {
                            !matches!(var.ty, Ty::Opt(_) | Ty::Null | Ty::Any)
                        };
                    self.set_all(n, |v| {
                        v.ty = match (&v.declared, sure) {
                            (Ty::Opt(i), true) => (**i).clone(),
                            _ => v.declared.clone(),
                        }
                    });
                } else {
                    if var.proven && !self.trusted(value) {
                        // Not proven from here on, and from its declaration
                        // for what reads it earlier in the text.
                        self.doubt(n);
                        if var.decl != 0 {
                            self.doubts.insert(Doubt::Of(var.decl));
                        } else {
                            self.unsafe_at.push(value.span.start);
                        }
                    }
                    let w = join(&var.declared, &new);
                    if w != var.declared && var.decl != 0 {
                        let all = match self.widened.get(&var.decl) {
                            Some(old) => wider(old, &w),
                            None => w.clone(),
                        };
                        self.widened.insert(var.decl, all);
                    }
                    self.set_all(n, move |v| {
                        v.ty = w.clone();
                        v.declared = w.clone();
                    });
                }
                if op == AssignOp::Set && self.d2_applies() {
                    // The name now stands for what it was just given.
                    self.point_at_stick(n, value, &vt);
                }
                if op == AssignOp::Set {
                    self.note_part(span.start, value, &vt);
                }
                self.bump(n);
            }
            AssignTarget::Index { object, index } => {
                let ot = self.infer(object);
                // `m[k] = v` on a `Map<K, V>` (#38).
                if self.keyed_assign(object, index, value, op, span, &strip_opt(&ot), &vt) {
                    return;
                }
                let it = self.infer(index);
                self.must_be_value(object, &ot, "it is indexed", span);
                if let Ty::List(_) = strip_opt(&ot) {
                    self.must_be_int(
                        index,
                        &it,
                        "it indexes a list",
                        "a list is indexed by an `Int`",
                    );
                }
                if op != AssignOp::Set {
                    if let Ty::List(el) | Ty::Map(el) = strip_opt(&ot) {
                        self.must_be_value(object, &el, "an element is changed in place", span);
                    }
                }
                self.stick_write(object, "an element would be assigned", span, true);
                {
                    let holder = strip_opt(&ot);
                    let want = match &holder {
                        Ty::List(el) | Ty::Map(el) => Some((**el).clone()),
                        _ => None,
                    };
                    let to = self.plain_text(object).zip(self.plain_text(index));
                    let to = To {
                        text: to.map(|(object, index)| format!("{object}[{index}]")),
                        said: self.said(object),
                        shown: self.shown_into(object),
                        at: object.span.start,
                        by: op.computes(),
                    };
                    self.written_into(&holder, want.as_ref(), value, &vt, to);
                }
                if op == AssignOp::Set {
                    if let Ty::List(el) | Ty::Map(el) = strip_opt(&ot) {
                        self.element_fits(object, value, &vt, &el, &strip_opt(&ot));
                    }
                }
                if let Ty::ListView(_) = strip_opt(&ot) {
                    self.err(
                        "E1215",
                        format!("`{}` is read-only: an element cannot be assigned through it", strip_opt(&ot)),
                        span,
                        Some("a `ListView<T>` is for reading; ask for a `List<T>` to write, or `.copy()` it first".into()),
                    );
                } else if self.d2_applies() {
                    if let Some(root) = self.stick_root(object) {
                        self.stick_mutation(&root, "elements", span);
                    }
                }
            }
            AssignTarget::Member { object, name, .. } => {
                let ot = self.infer(object);
                self.must_be_value(object, &ot, "it is written through", span);
                if let Ty::Record(..) = strip_opt(&ot) {
                    if let Some(ft) =
                        self.field_ty(&strip_opt(&ot), name, object, value.span, false)
                    {
                        if op != AssignOp::Set {
                            if let Ty::Opt(inner) = &ft {
                                self.err(
                                    "E1209",
                                    format!("field `{name}` is `{inner}?` and may be null, but it is changed in place as a `{inner}`"),
                                    span,
                                    Some(format!("check it for null first, or set it with `.{name} = ...`")),
                                );
                            }
                        }
                        let hint = format!(
                            "expected `{ft}` here, because of the declared type of field `{name}`"
                        );
                        self.expect(value, &vt, &ft, "E1201", hint);
                    }
                }
                self.stick_write(object, "a field would be assigned", span, true);
                {
                    let holder = strip_opt(&ot);
                    let want = match &holder {
                        Ty::Map(el) => Some((**el).clone()),
                        Ty::Record(r, args) => self.prog.records.get(r).and_then(|rd| {
                            let (_, t) = rd.fields.iter().find(|(f, _)| f == name)?;
                            Some(subst(t, &rd.generics, &given(&rd.generics, args)))
                        }),
                        _ => None,
                    };
                    let whole =
                        path(object).map(|object| format!("what goes into `{object}.{name}`"));
                    let to = To {
                        text: self
                            .plain_text(object)
                            .map(|object| format!("{object}.{name}")),
                        said: matches!(holder, Ty::Record(..)) || self.said(object),
                        shown: whole.unwrap_or_else(|| self.shown_into(object)),
                        at: object.span.start,
                        by: op.computes(),
                    };
                    self.written_into(&holder, want.as_ref(), value, &vt, to);
                }
                if let (Ty::Map(el), AssignOp::Set) = (strip_opt(&ot), op) {
                    // `m.k = v` sets a key of a map.
                    self.element_fits(object, value, &vt, &el, &strip_opt(&ot));
                }
                if self.d2_applies() {
                    if let Some(root) = self.stick_root(object) {
                        self.stick_mutation(&root, "fields", span);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------ expressions

    fn field_ty(
        &mut self,
        rec: &Ty,
        name: &str,
        _obj: &Expr,
        span: Span,
        report: bool,
    ) -> Option<Ty> {
        let Ty::Record(rn, args) = rec else {
            return None;
        };
        let r = self.prog.records.get(rn)?;
        match r.fields.iter().find(|(f, _)| f == name) {
            Some((_, t)) => {
                let b: HashMap<String, Ty> = r
                    .generics
                    .iter()
                    .cloned()
                    .zip(args.iter().cloned())
                    .collect();
                Some(subst(t, &r.generics, &b))
            }
            None => {
                let have: Vec<&str> = r.fields.iter().map(|(f, _)| f.as_str()).collect();
                let _ = report;
                self.err(
                    "E1204",
                    format!("`{rn}` has no field `{name}`"),
                    span,
                    Some(format!("its fields are: {}", have.join(", "))),
                );
                None
            }
        }
    }

    fn lookup(&self, n: &str) -> Ty {
        if let Some(v) = self.find_var(n) {
            return v.ty.clone();
        }
        match self.fn_named(n) {
            Some(s) if s.generics.is_empty() => Ty::Fn(
                s.params
                    .iter()
                    .map(|p| p.ty.clone().unwrap_or(Ty::Any))
                    .collect(),
                Box::new(s.ret.clone().unwrap_or(Ty::Any)),
            ),
            _ => Ty::Any,
        }
    }

    /// The type of `e`, kept for a compiler where it is returned
    /// ([`known`]).
    fn infer(&mut self, e: &Expr) -> Ty {
        let t = self.infer_expr(e);
        self.know_expr(e.span.start, e.span.end, &t);
        t
    }

    fn infer_expr(&mut self, e: &Expr) -> Ty {
        match &e.kind {
            ExprKind::Null => Ty::Null,
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Int(_) => Ty::Int,
            ExprKind::Float(_) => Ty::Float,
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPiece::Expr(x) = p {
                        self.infer(x);
                    }
                }
                Ty::Text
            }
            ExprKind::Ident(n) => {
                let of = self.find_var(n).and_then(|v| v.param_of);
                if let Some((at, i)) = of {
                    // Whoever has it now may call it with anything.
                    let called = self.callee == Some(e.span.start);
                    if !called && !self.handed.contains(&e.span.start) {
                        self.doubts.insert(Doubt::Called(at, i));
                    }
                }
                if let Some(s) = self.fn_named(n).filter(|_| self.find_var(n).is_none()) {
                    // A function named as a value: whoever calls it may hand
                    // it anything, so what is named is its door. A door can't
                    // tell whether a list and what goes into it are of one
                    // type.
                    if Self::writes_what_it_cannot_tell(s) {
                        self.unsafe_at.push(e.span.start);
                    }
                    self.fn_use(n, e, true);
                } else if self.callee != Some(e.span.start) {
                    // Another file's, or that file itself.
                    let of = self.scope_of(n) == Some(0);
                    let risky =
                        |s: &types::FnSig| s.proven.endless || Self::writes_what_it_cannot_tell(s);
                    let within = |(f, s): (&String, &types::FnSig)| {
                        let of_it = f
                            .strip_prefix(n.as_str())
                            .is_some_and(|f| f.starts_with('.'));
                        (f == n || of_it) && risky(s)
                    };
                    if of && self.prog.module_fns.iter().any(within) {
                        self.unsafe_at.push(e.span.start);
                    }
                }
                self.lookup(n)
            }
            ExprKind::List(items) => {
                let mut el: Option<Ty> = None;
                for i in items {
                    let t = self.infer(i);
                    self.copy_out(i, &t);
                    el = Some(match el {
                        Some(o) => join(&o, &t),
                        None => t,
                    });
                }
                Ty::List(Box::new(
                    el.filter(|t| !matches!(t, Ty::Null)).unwrap_or(Ty::Any),
                ))
            }
            ExprKind::Map(entries) => {
                let mut el: Option<Ty> = None;
                for (k, v) in entries {
                    if let MapKey::Dynamic(x) = k {
                        self.infer(x);
                    }
                    let t = self.infer(v);
                    self.copy_out(v, &t);
                    el = Some(match el {
                        Some(o) => join(&o, &t),
                        None => t,
                    });
                }
                Ty::Map(Box::new(el.unwrap_or(Ty::Any)))
            }
            ExprKind::Unary { op, expr } => {
                let t = self.infer(expr);
                if *op == UnOp::Neg {
                    self.must_be_value(expr, &t, "it is negated", e.span);
                    if matches!(shape(&t), Shape::Text | Shape::List | Shape::Other) {
                        self.err(
                            "E1201",
                            format!("`-` negates a number, found `{t}`"),
                            e.span,
                            Some("only an `Int` or a `Float` has a negative".into()),
                        );
                    }
                    // `-p` on a record: `Neg` (#38).
                    if let Some(r) = self.user_negation(e, expr, &t) {
                        return r;
                    }
                }
                match op {
                    UnOp::Not => Ty::Bool,
                    UnOp::Neg => match t {
                        Ty::Int | Ty::Float | Ty::Sized(_) => t,
                        _ => Ty::Any,
                    },
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let t = self.binary(*op, lhs, rhs);
                if let Ty::Sized(sz) = &t {
                    // A sized number's arithmetic is range-checked, unless
                    // the statement that binds it checks it already.
                    if self.guarded != Some((e.span.start, e.span.end)) {
                        let (lo, hi) = sz.range();
                        match self.stmt_end {
                            // A check declared at the end of the statement,
                            // so an overflow coughs on the statement's line.
                            Some(end) => {
                                self.locals += 1;
                                let f = format!("__cg_sz{}", self.locals);
                                let d = crate::lower::ty::descriptor(&t);
                                self.resolutions.push(Resolution::Wrap {
                                    start: e.span.start,
                                    end: e.span.end,
                                    pre: format!("{f}("),
                                    post: ")".into(),
                                });
                                self.resolutions.push(Resolution::Insert {
                                    at: end,
                                    text: format!(
                                        "; pull {f}(v) {{ if type_of(v) == \"int\" and v >= {lo} and v <= {hi} {{ snuff v }}; cough _cg_why(v, {d}, \"the result\") }}"
                                    ),
                                });
                            }
                            None => self.resolutions.push(Resolution::Wrap {
                                start: e.span.start,
                                end: e.span.end,
                                pre: "_cg_sized(".into(),
                                post: format!(", {lo}, {hi}, \"{}\")", sz.name()),
                            }),
                        }
                    }
                }
                t
            }
            ExprKind::Call { callee, args } => {
                if matches!(&callee.kind, ExprKind::Ident(f) if f == "_cg_layer_into")
                    && args.len() == 2
                    && !matches!(args[1].kind, ExprKind::Str(_))
                    && !matches!(
                        self.path_ty(&args[1]),
                        Some(Ty::Text | Ty::Path | Ty::Channel(_))
                    )
                {
                    // `x into xs` adds to a list without a check of `x`.
                    self.unsafe_at.push(args[1].span.start);
                }
                let t = self.call(callee, args, e.span);
                // After the call's own check, so a value of the wrong type
                // is said before what the function would do with it.
                self.writes_through_call(callee, args);
                self.after_call();
                t
            }
            ExprKind::Method {
                receiver,
                name,
                args,
                safe,
            } => {
                let t = self.method(receiver, name, args, *safe, e.span);
                self.after_call();
                t
            }
            ExprKind::Member {
                object, name, safe, ..
            } => {
                let of_a_module = match &object.kind {
                    ExprKind::Ident(m) => self.prog.module_fns.get(&format!("{m}.{name}")),
                    _ => None,
                };
                if let Some(s) = of_a_module {
                    // Named, and not all of the file it is in. A `use` that
                    // names it calls nothing.
                    let bound = self.brought.values().any(|(end, _)| *end == e.span.end);
                    if !bound && (s.proven.endless || Self::writes_what_it_cannot_tell(s)) {
                        self.unsafe_at.push(e.span.start);
                    }
                    self.callee = Some(object.span.start);
                }
                let ot = self.infer(object);
                self.callee = None;
                if !*safe {
                    self.must_be_value(object, &ot, "its field is read", e.span);
                }
                let inner = strip_opt(&ot);
                let t = match &inner {
                    Ty::Record(..) => self
                        .field_ty(&inner, name, object, e.span, true)
                        .unwrap_or(Ty::Any),
                    // `m.k` on a missing key is an error, not null (`m?.k` is null).
                    Ty::Map(v) => (**v).clone(),
                    _ => Ty::Any,
                };
                if *safe {
                    opt(t)
                } else {
                    t
                }
            }
            ExprKind::Index { object, index } => {
                let ot = self.infer(object);
                let it = self.infer(index);
                self.must_be_value(object, &ot, "it is indexed", e.span);
                // `m[k]` on a `Map<K, V>` (#38).
                if let Some(t) = self.keyed_index(e, object, index, &strip_opt(&ot)) {
                    return t;
                }
                // `x[k]` on a record: `Index` (#38).
                if let Some(t) = self.user_index(e, object, index, &ot) {
                    return t;
                }
                if let Ty::List(_) | Ty::ListView(_) = strip_opt(&ot) {
                    self.must_be_int(
                        index,
                        &it,
                        "it indexes a list",
                        "a list is indexed by an `Int`",
                    );
                }
                match strip_opt(&ot) {
                    Ty::List(t) | Ty::ListView(t) | Ty::Map(t) => *t,
                    Ty::Text | Ty::Path => Ty::Text,
                    _ => Ty::Any,
                }
            }
            ExprKind::Lambda { params, body } => {
                let declared = self.prog.lambdas.get(&e.span.start);
                let wanted = self.pack_params.take();
                let proven = self.pack_proven.take();
                // A function value runs when it is called: a name it reads
                // that is assigned anywhere may be null again by then.
                let outside = self.flow();
                let late = self.late_writes();
                self.reset_narrowing(&late);
                let around = self.enter_function(false);
                self.scopes.push(HashMap::new());
                let mut ptys = vec![];
                for (i, p) in params.iter().enumerate() {
                    let t = declared
                        .and_then(|d| d.get(i).cloned().flatten())
                        .or_else(|| wanted.as_ref().and_then(|w| w.get(i).cloned().flatten()));
                    let annotated = t.is_some();
                    let said = declared.is_some_and(|d| matches!(d.get(i), Some(Some(_))));
                    let t = t.unwrap_or(Ty::Any);
                    ptys.push(t.clone());
                    self.define(p, t, true, annotated);
                    self.set_all(p, |v| v.said = said);
                    // Whoever calls the function value hands it this: a value
                    // proven to be of the type, or anything.
                    let handed = proven.as_ref().and_then(|ps| ps.get(i));
                    if !handed.is_some_and(|h| proves(h, &self.lookup(p))) {
                        self.doubt(p);
                    }
                    self.know_name(
                        known::Name::Param {
                            function: e.span.start,
                            index: i,
                        },
                        p,
                    );
                }
                let ret = match body {
                    LambdaBody::Expr(x) => {
                        self.ctx.push(FnCtx {
                            name: "pack".into(),
                            at: None,
                            ret: None,
                            coughs: vec![],
                            try_depth: 1,
                            outs: None,
                        });
                        let r = self.infer(x);
                        self.ctx.pop();
                        let out = self.way_out(x, &r);
                        self.pack_gives(e.span.start, vec![out], true);
                        r
                    }
                    LambdaBody::Block(b) => {
                        let names = assigned(&b.stmts);
                        self.closure_assigned.extend(names);
                        self.ctx.push(FnCtx {
                            name: "pack".into(),
                            at: None,
                            ret: None,
                            coughs: vec![],
                            try_depth: 1,
                            outs: Some(Vec::new()),
                        });
                        self.stmts(&b.stmts);
                        let outs = self.ctx.pop().and_then(|c| c.outs).unwrap_or_default();
                        let ends = ends(&b.stmts, Some(&self.exits));
                        self.pack_gives(e.span.start, outs, ends);
                        Ty::Any
                    }
                };
                self.scopes.pop();
                self.leave_function(around);
                self.set_flow(&outside);
                Ty::Fn(ptys, Box::new(ret))
            }
            ExprKind::Pipe { lhs, rhs } => {
                self.infer(lhs);
                // `a >> f(b)` calls `f(a, b)`: neither the arguments nor how
                // many there are is checked here, so `f` is its door, and a
                // method of a value may put anything into it.
                match &rhs.kind {
                    ExprKind::Call { callee, args } => {
                        self.infer(callee);
                        for a in args {
                            self.infer(a);
                        }
                    }
                    ExprKind::Method { receiver, args, .. } => {
                        self.infer(receiver);
                        for a in args {
                            self.infer(a);
                        }
                        let of_a_module = matches!(&receiver.kind, ExprKind::Ident(m)
                            if self.is_cigs(m) && stdlib::is_module(m));
                        if !of_a_module {
                            self.unsafe_at.push(rhs.span.start);
                        }
                    }
                    _ => {
                        self.infer(rhs);
                    }
                }
                Ty::Any
            }
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Ty {
        let l = self.infer(lhs);
        if op == BinOp::And || op == BinOp::Or {
            // the right side of `x != null and ...` sees x narrowed
            let f = if op == BinOp::And {
                self.facts(lhs, true)
            } else {
                self.facts(lhs, false)
            };
            self.scopes.push(HashMap::new());
            self.apply_facts(f);
            let r = self.infer(rhs);
            self.scopes.pop();
            return if l == Ty::Bool && r == Ty::Bool {
                Ty::Bool
            } else {
                Ty::Any
            };
        }
        let r = self.infer(rhs);
        // An operator on a record, an enum or a bounded `T`: its interface's
        // method (#38).
        if let Some(t) = self.user_operator(op, lhs, rhs, &l, &r) {
            return t;
        }
        match op {
            BinOp::Eq | BinOp::Ne => Ty::Bool,
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                // `null < 1` is an error when the program runs.
                self.must_be_value(lhs, &l, "it is compared", lhs.span);
                self.must_be_value(rhs, &r, "it is compared", rhs.span);
                self.operator_fits(op, &l, &r, Self::across(lhs, rhs));
                Ty::Bool
            }
            BinOp::Range => {
                self.must_be_int(
                    lhs,
                    &l,
                    "it starts a range",
                    "a range runs between two numbers",
                );
                self.must_be_int(
                    rhs,
                    &r,
                    "it ends a range",
                    "a range runs between two numbers",
                );
                Ty::List(Box::new(Ty::Int))
            }
            BinOp::Coalesce => match l {
                Ty::Opt(inner) => join(&inner, &r),
                Ty::Null => r,
                Ty::Any => Ty::Any,
                other => other,
            },
            _ => {
                self.must_be_value(lhs, &l, "it is used in arithmetic", lhs.span);
                self.must_be_value(rhs, &r, "it is used in arithmetic", rhs.span);
                self.operator_fits(op, &l, &r, Self::across(lhs, rhs));
                // A `Float` with a number is a `Float`, also where the
                // number is what `/` gave two `Int`s, which no type says.
                let number = |t: &Ty, k: Option<Num>| match (t, k) {
                    (Ty::Any, Some(_)) => Ty::Float,
                    _ => t.clone(),
                };
                let (l, r) = match (&l, &r) {
                    (Ty::Float, Ty::Any) => (l.clone(), number(&r, self.num_kind(rhs))),
                    (Ty::Any, Ty::Float) => (number(&l, self.num_kind(lhs)), r.clone()),
                    _ => (l, r),
                };
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    self.check_divisor(&l, rhs, op.symbol());
                }
                arith(op, &l, &r)
            }
        }
    }

    /// From the start of `a` to the end of `b`.
    fn across(a: &Expr, b: &Expr) -> Span {
        Span::new(a.span.start, b.span.end, a.span.line, a.span.col)
    }

    /// An operator between two built-in types cig has no operation for
    /// stops the program at that line (cig's E403), so it is said here. cig
    /// adds two numbers, two texts or two lists; subtracts and divides
    /// numbers; repeats a text an `Int` of times; orders two numbers or two
    /// texts. A record's operator is its `impl`, and what the checker cannot
    /// tell the type of is not judged.
    fn operator_fits(&mut self, op: BinOp, l: &Ty, r: &Ty, span: Span) {
        use Shape::*;
        let (a, b) = (shape(l), shape(r));
        let whole = |t: &Ty| matches!(t, Ty::Int | Ty::Sized(_));
        let ok = if a == Other || b == Other {
            false
        } else if a == Unknown || b == Unknown {
            true
        } else {
            match op {
                BinOp::Add => a == b,
                BinOp::Mul => {
                    (a == Num && b == Num) || (a == Text && whole(r)) || (whole(l) && b == Text)
                }
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => a == b && a != List,
                _ => a == Num && b == Num,
            }
        };
        if ok {
            return;
        }
        let takes = match op {
            BinOp::Add => "`+` adds two numbers, or joins two texts or two lists; put a value into a text with `\"${n}\"`",
            BinOp::Mul => "`*` multiplies two numbers, or repeats a text an `Int` of times",
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => "two numbers or two texts can be ordered",
            _ => "this operator takes two numbers",
        };
        self.err(
            "E1201",
            format!("`{}` between a `{l}` and a `{r}`", op.symbol()),
            span,
            Some(takes.to_string()),
        );
    }

    /// A place that takes a whole number, an index or an end of a range: a
    /// `T?` there may be null (E1209), and a text, a truth value or a list
    /// is not a number (E1201). Each stops the program when it runs.
    fn must_be_int(&mut self, e: &Expr, t: &Ty, what: &str, why: &str) {
        match t {
            Ty::Opt(_) => self.must_be_value(e, t, what, e.span),
            Ty::Null | Ty::Bool | Ty::Text | Ty::Path | Ty::List(_) | Ty::Map(_) => self.err(
                "E1201",
                format!("expected `Int`, found `{t}`"),
                e.span,
                Some(why.to_string()),
            ),
            _ => {}
        }
    }

    /// A `T?` used as a `T` without a check that it is not null (E1209):
    /// `x != null` first, `x ?? d`, or `x?.f`.
    /// What `x?.f` gives is a `T?` too: `x?.f.g` reads `.g` on a null when x
    /// is null, so each step after a `?.` needs its own.
    fn must_be_value(&mut self, obj: &Expr, t: &Ty, what: &str, span: Span) {
        let Ty::Opt(inner) = t else { return };
        let name = match &obj.kind {
            ExprKind::Ident(n) => format!("`{n}`"),
            _ => "this value".to_string(),
        };
        let hint = match &obj.kind {
            ExprKind::Ident(n) => format!(
                "check it first (`if {n} != null {{ ... }}`), give it a default (`{n} ?? d`), or use `{n}?.`"
            ),
            _ => "check it for null first, give it a default with `??`, or use `?.`".to_string(),
        };
        self.err(
            "E1209",
            format!("{name} is `{inner}?` and may be null, but {what} as a `{inner}`"),
            span,
            Some(hint),
        );
    }

    /// A call may run a closure that assigns a name a null check narrowed.
    fn after_call(&mut self) {
        if !self.closure_assigned.is_empty() {
            let names = self.closure_assigned.clone();
            self.reset_narrowing(&names);
        }
    }

    // ------------------------------------------------------ calls

    fn sig_params(s: &types::FnSig) -> Vec<Ty> {
        s.params
            .iter()
            .map(|p| p.ty.clone().unwrap_or(Ty::Any))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn apply(
        &mut self,
        what: &str,
        gens: &[String],
        params: &[Ty],
        optional: usize,
        rest: Option<&Ty>,
        ret: &Ty,
        args: &[Expr],
        span: Span,
        mut binds: HashMap<String, Ty>,
    ) -> Ty {
        let soft = self.soft.take();
        let into = self.into.take();
        let honest = std::mem::take(&mut self.honest);
        let with_items = std::mem::take(&mut self.with_items);
        let honest = |i: usize| with_items || honest.get(i).copied().unwrap_or(false);
        // Names handed on to an honest parameter, for as long as they are read.
        let handed = args.iter().enumerate().filter(|(i, _)| honest(*i));
        let handed: Vec<usize> = handed.map(|(_, a)| a.span.start).collect();
        self.handed.extend(&handed);
        // What the receiver fixed (`T` of a `List<T>`) is not widened by an
        // argument: `xs.push("x")` does not make a `List<Int>` hold a text.
        let preset = binds.clone();
        // A `pack` written as an argument takes its parameters' types from
        // the parameter it is handed to, so the other arguments are read
        // first.
        let mut read: Vec<Option<Ty>> = args
            .iter()
            .map(|a| (!matches!(a.kind, ExprKind::Lambda { .. })).then(|| self.infer(a)))
            .collect();
        for (i, t) in read.iter().enumerate() {
            if let (Some(t), Some(p)) = (t, params.get(i).or(rest)) {
                unify(p, t, gens, &mut binds);
            }
        }
        binds.extend(preset.clone());
        let items = with_items.then_some(&preset);
        for i in 0..args.len() {
            if read[i].is_none() {
                if honest(i) {
                    // Whoever only calls it doesn't keep it.
                    self.stays.insert(args[i].span.start);
                }
                // What it is called with, if the arguments read so far tell.
                self.pack_proven = self.called_with(i, params, gens, args, &read, honest(i), items);
                if let Some(Ty::Fn(ps, _)) = params.get(i).or(rest).map(|p| subst(p, gens, &binds))
                {
                    self.pack_params = Some(
                        ps.into_iter()
                            .map(|p| (!matches!(p, Ty::Any) && !mentions(&p, gens)).then_some(p))
                            .collect(),
                    );
                }
                read[i] = Some(self.infer(&args[i]));
            }
        }
        self.handed.retain(|at| !handed.contains(at));
        for (i, a) in args.iter().enumerate() {
            let ExprKind::Ident(n) = &a.kind else {
                continue;
            };
            // Is it only called with what its own parameters take?
            let with = self.called_with(i, params, gens, args, &read, honest(i), items);
            let fits = |own: &[Option<&Ty>]| {
                with.as_ref().is_some_and(|with| {
                    let mut each = with.iter().zip(own);
                    with.len() == own.len()
                        && each.all(|(t, own)| own.is_none_or(|own| proves(t, own)))
                })
            };
            if let Some(v) = self.find_var(n) {
                // A parameter handed on, to somebody who calls it.
                if let (Ty::Fn(own, _), Some((at, of))) = (&v.ty, v.param_of) {
                    if !fits(&own.iter().map(Some).collect::<Vec<_>>()) {
                        self.doubts.insert(Doubt::Called(at, of));
                    }
                }
                continue;
            }
            // A function of the file then goes itself, and not its door.
            let own = self.fn_named(n).filter(|s| s.generics.is_empty());
            let straight = own.is_some_and(|s| {
                let own: Vec<_> = s.params.iter().map(|p| p.ty.as_ref()).collect();
                fits(&own)
            });
            match straight {
                true => self.straight.insert(a.span.start),
                false => self.straight.remove(&a.span.start),
            };
        }
        let arg_tys: Vec<Ty> = read.into_iter().flatten().collect();
        for (a, t) in args.iter().zip(&arg_tys) {
            self.copy_out(a, t);
        }
        self.last_args = arg_tys.clone();
        let min = params.len().saturating_sub(optional);
        let bad = args.len() < min || (rest.is_none() && args.len() > params.len());
        if bad {
            let want = if rest.is_some() {
                format!("at least {min}")
            } else if optional > 0 {
                format!("{min} to {}", params.len())
            } else {
                params.len().to_string()
            };
            self.err(
                "E1216",
                format!("`{what}` takes {want} argument(s), given {}", args.len()),
                span,
                Some(format!(
                    "expected {want} here, because of the signature of `{what}`"
                )),
            );
            return subst(ret, gens, &binds);
        }
        for (i, t) in arg_tys.iter().enumerate() {
            if let Some(p) = params.get(i).or(rest) {
                unify(p, t, gens, &mut binds);
            }
        }
        binds.extend(preset.clone());
        self.last_binds = binds.clone();
        for (i, t) in arg_tys.iter().enumerate() {
            if let Some(p) = params.get(i).or(rest) {
                // What goes into what it is called on: one, or a list of them.
                let many = what == ".extend";
                let held = match p {
                    Ty::ListView(of) if many => &**of,
                    p => p,
                };
                let held = matches!(held, Ty::Param(g) if preset.contains_key(g));
                let p = subst(p, gens, &binds);
                let anything = match &p {
                    Ty::ListView(of) if many => **of == Ty::Any,
                    p => *p == Ty::Any,
                };
                if held && !anything {
                    let shown = into.as_ref().map_or("what goes in", |to| to.shown.as_str());
                    if self.proven_value(&args[i], t, &p) {
                        self.proven_in(&args[i], &p, shown);
                    } else {
                        // `xs.push(v)` with a `v` that is not proven to be what the
                        // list holds: tested before it is in, if somebody said what
                        // that is and a test can tell.
                        let said = into.as_ref().filter(|to| to.said && told(&p));
                        let tested = said.is_some_and(|to| {
                            i + 1 == args.len() && self.test_then_call(to, args, span, (&p, shown))
                                || self.check_at(&args[i], &p, shown, false)
                        });
                        if !tested {
                            self.unsafe_at.push(args[i].span.start);
                        }
                    }
                }
                if held && !fits_d(t, &p, fresh_depth(&args[i])) && self.widen_soft(&soft, t) {
                    continue;
                }
                let hint = format!("expected `{p}` here, because of this signature of `{what}`");
                self.expect(&args[i], t, &p, "E1201", hint);
            }
        }
        subst(ret, gens, &binds)
    }

    /// The types of what the function handed for the `i`th parameter is called
    /// with, where that parameter is `honest` ([`Doubt::Called`]) and the
    /// arguments `read` so far prove what the type parameters are, or the
    /// `items` do that a method of cig's calls it with.
    #[allow(clippy::too_many_arguments)]
    fn called_with(
        &self,
        i: usize,
        params: &[Ty],
        gens: &[String],
        args: &[Expr],
        read: &[Option<Ty>],
        honest: bool,
        items: Option<&HashMap<String, Ty>>,
    ) -> Option<Vec<Ty>> {
        let p = params.get(i).filter(|_| honest)?;
        let each = params.iter().zip(args).zip(read);
        let told = match items {
            // What isn't the list's is an `Any`.
            Some(items) => items.clone(),
            None => self.told(gens, each.map(|((p, a), t)| (p, t.as_ref(), a)))?,
        };
        match subst(p, gens, &told) {
            Ty::Fn(ps, _) => Some(ps),
            _ => None,
        }
    }

    /// A call of a function whose arguments were just read: is each that names a
    /// type parameter proven, for one type of the caller's? Then the function
    /// does with them what the caller's types allow, for it knows nothing of a
    /// `T` but that it is one (docs/decisions/0004, point 1). A call that is
    /// not proven can have a value put into a list, a map or a record of the
    /// caller's whose type does not say so: the program keeps every check.
    fn sound_call(
        &mut self,
        sig: &types::FnSig,
        gens: &[String],
        params: &[Ty],
        args: &[Expr],
        at: usize,
    ) -> bool {
        if gens.is_empty() {
            return true;
        }
        let whole = (args.len() == params.len() && self.last_args.len() == args.len())
            .then(|| {
                let each = params.iter().zip(&self.last_args).zip(args);
                self.told(gens, each.map(|((p, t), a)| (p, Some(t), a)))
            })
            .flatten();
        let sound = whole.is_some();
        self.last_told = whole.unwrap_or_default();
        let into = |(p, a): (&types::Param, &Expr)| {
            p.mode != types::Mode::Borrow
                && p.ty
                    .as_ref()
                    .is_some_and(|t| can_be_written(t) && mentions(t, gens))
                && !is_fresh(a)
        };
        if !sound && sig.params.iter().zip(args).any(into) {
            self.unsafe_at.push(at);
        }
        sound
    }

    /// What the type parameters `gens` are, where every value given for a type
    /// that names one is proven to be of it: each value with the type it is for
    /// and its own (`None`: a `pack` that is not read yet). The ones that say
    /// what a parameter is go first; an empty list, or one of `null`s, says
    /// nothing and fits any. Then what functions are proven to give. A parameter
    /// nothing told is a [`Ty::Never`], and one that some function gives, not
    /// proven to be of a type, is an `Any`.
    fn told<'e>(
        &self,
        gens: &[String],
        each: impl Iterator<Item = (&'e Ty, Option<&'e Ty>, &'e Expr)>,
    ) -> Option<HashMap<String, Ty>> {
        let (functions, values): (Vec<_>, Vec<_>) = each
            .filter(|(p, ..)| mentions(p, gens))
            .partition(|(p, ..)| matches!(p, Ty::Fn(..)));
        let mut by_values = HashMap::new();
        for (p, t, _) in &values {
            if let Some(t) = t.filter(|t| !any_within(t)) {
                unify(p, t, gens, &mut by_values);
            }
        }
        if by_values.values().any(any_within) {
            return None;
        }
        let mut binds = HashMap::new();
        let mut free = Vec::new();
        for (p, t, e) in &functions {
            let Ty::Fn(_, wanted) = p else { continue };
            let given = t.and_then(|_| self.proven_to_give(e));
            match given.filter(|t| !any_within(t)) {
                Some(t) => unify(wanted, &t, gens, &mut binds),
                None => free.extend(gens.iter().filter(|g| {
                    let one = std::slice::from_ref(*g);
                    mentions(wanted, one)
                })),
            }
        }
        for t in binds.values_mut().filter(|t| any_within(t)) {
            *t = Ty::Any;
        }
        binds.extend(free.into_iter().map(|g| (g.clone(), Ty::Any)));
        // What a value says is so, and a function has to keep to it
        // ([`Ck::functions_handed`]).
        binds.extend(by_values);
        for g in gens {
            binds.entry(g.clone()).or_insert(Ty::Never);
        }
        let fits = |(p, t, e): &(&Ty, Option<&Ty>, &Expr)| {
            t.is_none_or(|t| self.proven_value(e, t, &subst(p, gens, &binds)))
        };
        (values.iter().all(fits) && functions.iter().all(fits)).then_some(binds)
    }

    /// Is `s` a function that is handed a list, a map or a record of a type
    /// parameter it may write to?
    fn writes_what_it_cannot_tell(s: &types::FnSig) -> bool {
        let gens: Vec<String> = s.generics.iter().map(|g| g.0.clone()).collect();
        s.params.iter().any(|p| {
            p.mode != types::Mode::Borrow
                && p.ty
                    .as_ref()
                    .is_some_and(|t| can_be_written(t) && mentions(t, &gens))
        })
    }

    /// Another file's function of that name, that `use` brought.
    fn imported(&self, n: &str) -> Option<&types::FnSig> {
        (self.scope_of(n) == Some(0))
            .then(|| self.prog.module_fns.get(n))
            .flatten()
    }

    /// Where the function a name means here is declared.
    fn fn_at(&self, n: &str) -> Option<usize> {
        self.blocks
            .iter()
            .rev()
            .find_map(|b| b.pulls.get(n))
            .copied()
    }

    fn apply_sig(
        &mut self,
        what: &str,
        s: &stdlib::Sig,
        args: &[Expr],
        span: Span,
        binds: HashMap<String, Ty>,
    ) -> Ty {
        let gens: Vec<String> = s.generics.iter().map(|g| g.to_string()).collect();
        self.apply(
            what,
            &gens,
            &s.params,
            s.optional,
            s.rest.as_ref(),
            &s.ret,
            args,
            span,
            binds,
        )
    }

    fn call(&mut self, callee: &Expr, args: &[Expr], span: Span) -> Ty {
        let prog = self.prog;
        self.given.remove(&(span.start, span.end));
        if matches!(&callee.kind, ExprKind::Ident(n) if n == "exit") && self.is_cigs("exit") {
            self.exits.insert(callee.span.start);
        }
        if let (ExprKind::Ident(n), Some(a)) = (&callee.kind, args.first()) {
            // The lowering's own checks only look at what they are handed.
            if n == "_cg_fits" || n == "_cg_why" {
                self.handed.insert(a.span.start);
            }
        }
        // The lowering turns `str(` into its own `_cg_show(` wherever a file
        // shows a record or an enum, without knowing what `str` names where
        // the call stands. Where it is the file's own, the call is put back.
        if matches!(&callee.kind, ExprKind::Ident(n) if n == "_cg_show")
            && self.written_as(callee, "str")
            && !self.is_cigs("str")
        {
            self.resolutions.push(Resolution::Rename {
                start: callee.span.start,
                end: callee.span.end,
                text: "str".into(),
            });
            let own = Expr {
                kind: ExprKind::Ident("str".into()),
                ..callee.clone()
            };
            return self.call(&own, args, span);
        }
        if let ExprKind::Ident(name) = &callee.kind {
            if self.find_var(name).is_none() {
                if name == "_cg_check" && args.len() == 3 {
                    self.infer(&args[0]);
                    return decode(&args[1]).unwrap_or(Ty::Any);
                }
                if name == "_cg_variant" && args.len() == 3 {
                    for a in args {
                        self.infer(a);
                    }
                    if let (Some(en), Some(v)) = (lit_str(&args[1]), lit_str(&args[2])) {
                        if let Some(ed) = prog.enums.get(&en) {
                            if !ed.variants.iter().any(|x| x.name == v) {
                                let have: Vec<&str> =
                                    ed.variants.iter().map(|x| x.name.as_str()).collect();
                                self.err(
                                    "E1207",
                                    format!("enum `{en}` has no variant `{v}`"),
                                    args[2].span,
                                    Some(format!("its variants are: {}", have.join(", "))),
                                );
                            }
                        }
                    }
                    return Ty::Bool;
                }
                if let Some(t) = self.set_constructor(name, args, span) {
                    return t;
                }
                // `Config.from_json(text)` (#38): `Result<Config, Text>`.
                if let Some(ty) = name.strip_prefix("_cg_json_from_") {
                    for a in args {
                        let t = self.infer(a);
                        self.expect(
                            a,
                            &t,
                            &Ty::Text,
                            "E1201",
                            format!("`{ty}.from_json` reads JSON text"),
                        );
                    }
                    let me = if prog.enums.contains_key(ty) && !prog.records.contains_key(ty) {
                        Ty::Enum(ty.to_string(), Vec::new())
                    } else {
                        Ty::Record(ty.to_string(), Vec::new())
                    };
                    return Ty::Enum("Result".into(), vec![me, Ty::Text]);
                }
                // `exhale m` and `str(m)`, lowered through `_cg_show`: a keyed
                // map or a set shows its keys (#38).
                if name == "_cg_show" && args.len() == 1 {
                    let t = self.infer(&args[0]);
                    self.keyed_show(&args[0], &t);
                    self.shown_plainly(callee, &args[0], &t, span);
                    return Ty::Text;
                }
                if name == "_cg_try" && args.len() == 1 {
                    return self.try_operator(&args[0]);
                }
                if name == "_cg_cough_Err" && args.len() == 1 {
                    return self.cough_as_err(&args[0]);
                }
                if name == "_cg_attempt" && args.len() == 1 {
                    return self.attempt(&args[0]);
                }
                if name == "_cg_coughed" && args.len() == 1 {
                    // `cough R { ... }`, lowered: still an `R` to `coughs`.
                    return self.infer(&args[0]);
                }
                if let Some(layer) = name.strip_prefix("_cg_layer_") {
                    return self.layer_call(layer, callee, args, span);
                }
                if let Some(rest) = name.strip_prefix("_cg_named_") {
                    if let Some(t) = self.named_ctor(rest, args) {
                        return t;
                    }
                }
                if let Some(rn) = name.strip_prefix("_cg_new_") {
                    if let Some(rd) = prog.records.get(rn) {
                        return self.record_ctor(rd, args, span);
                    }
                }
                if let Some(t) = self.enum_ctor(name, args, span) {
                    return t;
                }
                if let Some(s) = self.fn_named(name).cloned() {
                    let gens: Vec<String> = s.generics.iter().map(|g| g.0.clone()).collect();
                    let params = Self::sig_params(&s);
                    let ret = s.ret.clone().unwrap_or(Ty::Any);
                    let place = self.fn_at(name).filter(|_| !self.unsure(name));
                    let honest = |i: usize| {
                        matches!(params[i], Ty::Fn(..))
                            && place.is_some_and(|at| !self.in_doubt(Doubt::Called(at, i)))
                    };
                    self.honest = (0..params.len()).map(honest).collect();
                    let t = self.apply(
                        name,
                        &gens,
                        &params,
                        0,
                        None,
                        &ret,
                        args,
                        span,
                        HashMap::new(),
                    );
                    self.check_bounds(&shown_name(name), &s, span, true);
                    // A value the checker cannot see is checked where it is
                    // passed, so a bad one coughs on the caller's line.
                    let sound = self.sound_call(&s, &gens, &params, args, callee.span.start);
                    if !sound {
                        // It may call what it was handed with anything.
                        for a in args {
                            if let ExprKind::Ident(n) = &a.kind {
                                let of = self.find_var(n).and_then(|v| v.param_of);
                                self.doubts.extend(of.map(|(at, i)| Doubt::Called(at, i)));
                            }
                        }
                    }
                    let binds = std::mem::take(&mut self.last_told);
                    if let Some(at) = self.fn_at(name) {
                        // Then the function tests what it gets from one, or
                        // rests nothing on it.
                        let may_not = self.functions_that_may_not(&params, &gens, &binds, args);
                        let gives = may_not.into_iter().map(|i| Doubt::Gives(at, i));
                        self.doubts.extend(gives);
                    }
                    let direct = sound && args.len() == params.len();
                    if direct && !gens.is_empty() && mentions(&ret, &gens) {
                        let gives = subst(&ret, &gens, &binds);
                        let at = self.fn_at(name).filter(|_| !any_within(&gives));
                        if at.is_some_and(|at| !self.in_doubt(Doubt::Of(at))) {
                            self.given.insert((span.start, span.end), gives);
                        }
                    }
                    if direct {
                        let tys = std::mem::take(&mut self.last_args);
                        for (i, (a, at)) in args.iter().zip(&tys).enumerate() {
                            let want = &subst(&params[i], &gens, &binds);
                            // An `Any` is checked here today. A value whose
                            // type the checker has only on a built-in's word,
                            // or a `List<Any>` for a `List<Int>`, is checked
                            // here once the function has no guards of its own.
                            let later = !needs_check(at, want)
                                && crate::lower::ty::checks(want)
                                && !self.proven_value(a, at, want);
                            if !later && !needs_check(at, want) {
                                continue;
                            }
                            let what = format!("{}: {}", shown_name(name), s.params[i].name);
                            if !later && self.proven_value(a, at, want) {
                                // An `Any` by its type, and proven.
                                self.check_any(a, at, want, &what);
                                continue;
                            }
                            if !self.check_at(a, want, &what, later) {
                                // No check can be written here: the function
                                // keeps its guards.
                                self.blocked.insert(name.clone());
                            }
                        }
                    }
                    self.fn_use(name, callee, !direct);
                    return t;
                }
                if let Some(s) = stdlib::function(None, name) {
                    return self.apply_sig(name, &s, args, span, HashMap::new());
                }
                for a in args {
                    self.infer(a);
                }
                return Ty::Any;
            }
            // `f(x)` for `use tools.plan.{f}`, where `f` takes type
            // parameters: the module's signature, as `plan.f(x)` has it, and
            // the bounds it asks of what this call gives it (#68). The name
            // is the one `use` bound when it is the file's own and nothing
            // nearer has it.
            if let Some(sig) = self.imported(name).cloned() {
                self.callee = Some(callee.span.start);
                self.infer(callee);
                self.callee = None;
                let itself = (callee.span, format!("__cg_o_{name}"));
                return self.module_call(name, &sig, args, span, itself);
            }
        }
        self.callee = Some(callee.span.start);
        let ct = self.infer(callee);
        self.callee = None;
        let of = match &callee.kind {
            ExprKind::Ident(n) => self.find_var(n).and_then(|v| v.param_of),
            _ => None,
        };
        if let Ty::Fn(ps, r) = ct {
            let what = if let ExprKind::Ident(n) = &callee.kind {
                n.clone()
            } else {
                "this function".to_string()
            };
            let t = self.apply(&what, &[], &ps, 0, None, &r, args, span, HashMap::new());
            let each = || args.iter().zip(&self.last_args).zip(&ps);
            let proven = args.len() == ps.len()
                && self.last_args.len() == args.len()
                && each().all(|((a, t), p)| self.proven_value(a, t, p));
            if let Some((at, i)) = of.filter(|_| !proven) {
                self.doubts.insert(Doubt::Called(at, i));
            }
            return t;
        }
        self.doubts.extend(of.map(|(at, i)| Doubt::Called(at, i)));
        for a in args {
            self.infer(a);
        }
        Ty::Any
    }

    /// `e?` (lowered `_cg_try(e)`): `e` is a `Result<T, E>`, the function
    /// around it returns a `Result<U, F>` with `E` fitting `F`, and the value
    /// is the `T` (E1219 otherwise).
    fn try_operator(&mut self, operand: &Expr) -> Ty {
        let t = self.infer(operand);
        let span = operand.span;
        let (fname, ret, in_pack) = match self.ctx.last() {
            Some(c) => (c.name.clone(), c.ret.clone(), c.name == "pack"),
            None => (String::new(), None, false),
        };
        let note = "`?` hands an `Err` back as the function's own result";
        if self.ctx.is_empty() {
            self.err(
                "E1219",
                "`?` outside a function: there is nothing to return the error from".into(),
                span,
                Some(format!(
                    "{note}; put it in a `pull` that returns `Result<T, E>`, or `match` the value"
                )),
            );
        } else if in_pack {
            self.err(
                "E1219",
                "`?` inside a `pack`: a `pack` has no `Result` to return the error as".into(),
                span,
                Some(format!(
                    "{note}; `match` the value here, or do the `?` in the `pull` around the `pack`"
                )),
            );
        } else if let Some(Ty::Enum(rn, ra)) = ret
            .clone()
            .filter(|r| matches!(r, Ty::Enum(n, _) if n == "Result"))
        {
            if let Ty::Enum(_, oa) = &t {
                if let (Some(oe), Some(fe)) = (oa.get(1), ra.get(1)) {
                    if !assignable(oe, fe) {
                        self.err(
                            "E1219",
                            format!("`?` would hand back a `{oe}` as the error, and `{fname}` returns `{rn}<_, {fe}>`"),
                            span,
                            Some(format!("expected `{fe}` here, because of the result type of `{fname}`; change the error with `match`, or the result type of `{fname}`")),
                        );
                    }
                }
            }
        } else {
            self.err(
                "E1219",
                format!("`?` in `{fname}`, which is not declared to return a `Result`"),
                span,
                Some(format!("{note}; declare `{fname}` as `-> Result<T, E>`")),
            );
        }
        match t {
            Ty::Enum(n, a) if n == "Result" => a.first().cloned().unwrap_or(Ty::Any),
            Ty::Any | Ty::Never => Ty::Any,
            other => {
                self.err(
                    "E1219",
                    format!("`?` needs a `Result`, and this is `{other}`"),
                    span,
                    Some("only a `Result<T, E>` has an error to hand back".into()),
                );
                Ty::Any
            }
        }
    }

    /// `cough e` in a function that returns a `Result` (lowered
    /// `snuff _cg_cough_Err(e)`): `e` must be the error type.
    fn cough_as_err(&mut self, value: &Expr) -> Ty {
        let t = self.infer(value);
        if let Some((Ty::Enum(_, ra), fname)) = self
            .ctx
            .last()
            .and_then(|c| c.ret.clone().map(|r| (r, c.name.clone())))
        {
            if let Some(fe) = ra.get(1) {
                let hint = format!(
                    "expected `{fe}` here, because `{fname}` returns a `Result` and a cough is its `Err`"
                );
                if self.expect(value, &t, fe, "E1201", hint) && needs_check(&t, fe) {
                    self.check_here(value, fe, &format!("{fname} coughs"));
                }
            }
        }
        Ty::Never
    }

    /// `attempt(call)` (lowered `_cg_attempt(pack() => call)`): a
    /// `Result<T, E>`: the call's `T`, and the one type its `coughs` list
    /// holds (`Any` when it holds none or several).
    fn attempt(&mut self, lambda: &Expr) -> Ty {
        let t = self.infer(lambda);
        let ok = match t {
            Ty::Fn(_, r) => *r,
            _ => Ty::Any,
        };
        let mut err = Ty::Any;
        if let ExprKind::Lambda {
            body: LambdaBody::Expr(x),
            ..
        } = &lambda.kind
        {
            if let ExprKind::Call { callee, .. } = &x.kind {
                if let ExprKind::Ident(n) = &callee.kind {
                    if let Some(s) = self.fn_named(n) {
                        if s.coughs.len() == 1 {
                            err = s.coughs[0].clone();
                        }
                    }
                }
            }
        }
        Ty::Enum("Result".into(), vec![ok, err])
    }

    /// A channel's `send`, `receive`, `close` and `closed`. A send is made
    /// through a helper on this line, so a send on a closed channel coughs
    /// here.
    fn channel_method(
        &mut self,
        receiver: &Expr,
        name: &str,
        args: &[Expr],
        el: Ty,
        safe: bool,
        span: Span,
    ) -> Ty {
        let tys: Vec<Ty> = args.iter().map(|a| self.infer(a)).collect();
        let arity = |n: usize| if n == 1 { "argument" } else { "arguments" };
        let want = match name {
            "send" => 1,
            "receive" | "close" | "closed" => 0,
            _ => return Ty::Any,
        };
        if args.len() != want {
            self.err(
                "E1216",
                format!(
                    "`.{name}` takes {want} {}, given {}",
                    arity(want),
                    args.len()
                ),
                span,
                None,
            );
            return Ty::Any;
        }
        match name {
            "send" => {
                let hint = format!("expected `{el}` here, because the channel carries `{el}`");
                self.expect(&args[0], &tys[0], &el, "E1201", hint);
                if let Some(f) = self.local(|n| {
                    format!("pull {n}(c, v) {{ if c.closed() {{ cough {{code: \"E1520\", message: \"E1520 send on a closed channel\"}} }}; snuff c.send(v) }}")
                }) {
                    self.resolutions.push(Resolution::Method {
                        recv_start: receiver.span.start,
                        recv_end: receiver.span.end,
                        call_end: span.end,
                        func: f,
                        has_args: true,
                        safe,
                    });
                }
                Ty::Null
            }
            "receive" => opt(el),
            "closed" => Ty::Bool,
            _ => Ty::Null,
        }
    }

    /// The file's text for a span in the lowered text; empty if the caller
    /// gave no source.
    fn text_of(&self, sp: Span) -> String {
        let (a, b) = ((self.original)(sp.start), (self.original)(sp.end));
        self.source
            .get(a..b.max(a))
            .unwrap_or("")
            .trim()
            .to_string()
    }

    /// Remember what a layer expression chose.
    fn note_layer(&mut self, layer: &str, span: Span, args: &[Expr], tys: &[Ty], choice: Choice) {
        let into = layer == "into";
        let at = usize::from(into);
        let (Some(subject), Some(value)) = (args.get(at), args.first()) else {
            return;
        };
        let start = (self.original)(span.start);
        let end = (self.original)(span.end).max(start);
        let ty = |i: usize| tys.get(i).map(|t| strip_opt(t).to_string());
        self.layers.push(LayerNote {
            start,
            end,
            layer: layer.to_string(),
            ty: ty(at).unwrap_or_default(),
            subject: self.text_of(subject.span),
            value: self.text_of(value.span),
            value_ty: ty(0).unwrap_or_default(),
            choice,
            in_burn: self.burn_depth > 0,
        });
    }

    /// `measure x` (`_cg_layer_measure(x)`) and `a into b`
    /// (`_cg_layer_into(a, b)`): the layer is picked by the type of `x` or
    /// `b`, here, and the call renamed to it. A type the checker cannot see
    /// is left to the run-time choice.
    fn layer_call(&mut self, layer: &str, callee: &Expr, args: &[Expr], span: Span) -> Ty {
        let tys: Vec<Ty> = args.iter().map(|a| self.infer(a)).collect();
        let at = if layer == "into" { 1 } else { 0 };
        let Some(t) = tys.get(at).map(strip_opt) else {
            return Ty::Any;
        };
        if matches!(t, Ty::Any | Ty::Param(_) | Ty::Never) {
            self.note_layer(layer, span, args, &tys, Choice::Runtime);
            self.untyped_layer(layer, callee, span);
            return Ty::Any;
        }
        let prog = self.prog;
        let user: Vec<&types::LayerDecl> = prog
            .layers
            .iter()
            .filter(|l| l.layer == layer && layer_fits(&l.for_ty, &t))
            .collect();
        let built_in = builtin_layer(layer, &t);
        let shown = if layer == "into" {
            "the target"
        } else {
            "the value"
        };
        match (user.as_slice(), built_in) {
            ([], None) => {
                self.err(
                    "E1402",
                    format!("nothing gives `{layer}` a meaning for `{t}`"),
                    span,
                    Some(format!(
                        "declare one: `{layer} for {t} = function` ({shown} is `{t}`)"
                    )),
                );
                Ty::Any
            }
            ([one], None) => {
                let f = types::impl_fn_name(layer, &one.for_ty, layer);
                let function = one.function.trim().to_string();
                self.note_layer(layer, span, args, &tys, Choice::Declared { function });
                self.resolutions.push(Resolution::Rename {
                    start: callee.span.start,
                    end: callee.span.end,
                    text: f,
                });
                let ret = self
                    .fns
                    .get(one.function.trim())
                    .and_then(|s| s.ret.clone());
                ret.unwrap_or(Ty::Any)
            }
            ([], Some((f, ret, effect))) => {
                if layer == "into" {
                    if let (Ty::List(el) | Ty::Channel(el), Some(v)) = (&t, tys.first()) {
                        let hint = format!("expected `{el}` here, because the target is `{t}`");
                        self.expect(&args[0], v, el, "E1201", hint);
                    }
                }
                let choice = Choice::Builtin {
                    function: f.to_string(),
                    effect,
                };
                self.note_layer(layer, span, args, &tys, choice);
                if effect && self.burn_depth == 0 {
                    // Context never hides an effect: say which layer made
                    // this one, and why that layer was chosen.
                    let what = args
                        .get(1)
                        .map(|a| self.text_of(a.span))
                        .filter(|x| !x.is_empty())
                        .unwrap_or_else(|| "the target".to_string());
                    let msg = format!(
                        "`{layer}` means *write file* here, because `{what}` is a Path, so it must be inside a burn block"
                    );
                    let hint =
                        "wrap it: burn { ... }, or call this function from inside one".to_string();
                    if self.ctx.is_empty() {
                        self.err("E303", msg, span, Some(hint));
                    } else {
                        self.warn("E303", msg, span, Some(hint));
                    }
                }
                self.resolutions.push(Resolution::Rename {
                    start: callee.span.start,
                    end: callee.span.end,
                    text: f.to_string(),
                });
                ret
            }
            (users, b) => {
                let mut names: Vec<String> = users
                    .iter()
                    .map(|l| format!("`{layer} for {} = {}`", l.for_ty, l.function))
                    .collect();
                if b.is_some() {
                    names.insert(0, format!("the built-in `{layer}` for `{t}`"));
                }
                self.err(
                    "E1401",
                    format!(
                        "`{layer}` has {} meanings for `{t}`: {}",
                        names.len(),
                        names.join(" and ")
                    ),
                    span,
                    Some("keep one: a layer means one thing for a type".to_string()),
                );
                Ty::Any
            }
        }
    }

    /// A layer on a value the checker cannot see: chosen when the program
    /// runs, by a helper declared on this line (so what fails, fails here,
    /// and a write is in the text cig reads).
    fn untyped_layer(&mut self, layer: &str, callee: &Expr, span: Span) {
        let prog = self.prog;
        let into = layer == "into";
        let subject = if into { "t" } else { "v" };
        let mut lines = String::new();
        for l in prog.layers.iter().filter(|l| l.layer == layer) {
            let f = types::impl_fn_name(layer, &l.for_ty, layer);
            let test = crate::lower::type_test(&l.for_ty, subject);
            let call = if into {
                format!("{f}(v, t)")
            } else {
                format!("{f}(v)")
            };
            lines.push_str(&format!("if {test} {{ snuff {call} }}; "));
        }
        match layer {
            "measure" => lines.push_str(
                "stick k = type_of(v); if k == \"list\" or k == \"map\" or k == \"string\" { snuff len(v) }; ",
            ),
            "into" => lines.push_str(
                "if type_of(t) == \"list\" { t.push(v); snuff null }; if type_of(t) == \"string\" { if type_of(v) == \"string\" { fs.write_text(t, v) } else { fs.write_text(t, json.stringify(_cg_plain(v))) }; snuff null }; ",
            ),
            _ => {}
        }
        let params = if into { "v, t" } else { "v" };
        let f = self.local(|n| {
            format!(
                "pull {n}({params}) {{ {lines}cough {{code: \"E1402\", message: \"E1402 nothing gives `{layer}` a meaning for \" + _cg_kind({subject})}} }}"
            )
        });
        if let Some(f) = f {
            self.resolutions.push(Resolution::Rename {
                start: callee.span.start,
                end: callee.span.end,
                text: f,
            });
        }
        if into && self.burn_depth == 0 {
            self.warn(
                "E303",
                "`into` writes a file when its target is a path, and a write must be inside a burn block".into(),
                span,
                Some("wrap it: burn { ... }; a target that is a list needs no burn".into()),
            );
        }
    }

    /// `_cg_named_E_v({field: value, ...})`: an enum variant given by name.
    fn named_ctor(&mut self, rest: &str, args: &[Expr]) -> Option<Ty> {
        let prog = self.prog;
        for (en, ed) in &prog.enums {
            let Some(vn) = rest.strip_prefix(&format!("{en}_")) else {
                continue;
            };
            let Some(v) = ed.variants.iter().find(|v| v.name == vn) else {
                continue;
            };
            let gens = ed.generics.clone();
            let mut binds = HashMap::new();
            if let (1, Some(ExprKind::Map(entries))) = (args.len(), args.first().map(|a| &a.kind)) {
                let mut vals: Vec<(String, Ty, &Expr)> = vec![];
                for (k, val) in entries {
                    let t = self.infer(val);
                    if let MapKey::Static(n) = k {
                        vals.push((n.clone(), t, val));
                    }
                }
                for (fname, fty) in &v.fields {
                    if let Some((_, t, _)) = vals.iter().find(|(n, _, _)| n == fname) {
                        unify(fty, t, &gens, &mut binds);
                    }
                }
                for (n, t, val) in &vals {
                    if let Some((_, fty)) = v.fields.iter().find(|(f, _)| f == n) {
                        let want = subst(fty, &gens, &binds);
                        let hint = format!(
                            "expected `{want}` here, because of field `{n}` of `{en}.{vn}`"
                        );
                        if self.expect(val, t, &want, "E1201", hint) && needs_check(t, &want) {
                            self.check_here(val, &want, &format!("{en}.{vn} {n}"));
                        }
                    }
                }
            } else {
                for a in args {
                    self.infer(a);
                }
            }
            return Some(Ty::Enum(
                en.clone(),
                gens.iter()
                    .map(|g| binds.get(g).cloned().unwrap_or(Ty::Any))
                    .collect(),
            ));
        }
        None
    }

    fn record_ctor(&mut self, rd: &types::RecordDecl, args: &[Expr], span: Span) -> Ty {
        let gens = rd.generics.clone();
        let mut binds = HashMap::new();
        let said = self.diags.len();
        if let (1, Some(ExprKind::Map(entries))) = (args.len(), args.first().map(|a| &a.kind)) {
            let mut dynamic = false;
            let mut given: Vec<&str> = vec![];
            let mut vals: Vec<(&str, Ty, &Expr)> = vec![];
            for (k, v) in entries {
                let t = self.infer(v);
                self.copy_out(v, &t);
                match k {
                    MapKey::Static(s) => {
                        given.push(s);
                        vals.push((s, t, v));
                    }
                    MapKey::Dynamic(x) => {
                        self.infer(x);
                        dynamic = true;
                    }
                }
            }
            let names: Vec<&str> = rd.fields.iter().map(|(f, _)| f.as_str()).collect();
            for (fname, fty) in &rd.fields {
                if let Some((_, t, _)) = vals.iter().find(|(n, _, _)| n == fname) {
                    unify(fty, t, &gens, &mut binds);
                } else if !dynamic && !rd.defaults.iter().any(|d| &d.0 == fname) {
                    // A field with a default may be left out (#38).
                    self.err(
                        "E1205",
                        format!("`{}` is missing the field `{fname}`", rd.name),
                        span,
                        Some(format!("`{}` declares: {}", rd.name, names.join(", "))),
                    );
                }
            }
            for (n, t, v) in &vals {
                match rd.fields.iter().find(|(f, _)| f == n) {
                    None => self.err(
                        "E1206",
                        format!("`{}` has no field `{n}`", rd.name),
                        v.span,
                        Some(format!("`{}` declares: {}", rd.name, names.join(", "))),
                    ),
                    Some((_, fty)) => {
                        let want = subst(fty, &gens, &binds);
                        let hint = format!(
                            "expected `{want}` here, because of the type of field `{n}` in `{}`",
                            rd.name
                        );
                        if self.expect(v, t, &want, "E1201", hint) && needs_check(t, &want) {
                            self.check_any(v, t, &want, &format!("{}.{n}", rd.name));
                        }
                    }
                }
            }
            let _ = given;
            // The constructor tests a field against what the record declares,
            // and a field declared `T` against nothing: one given a value
            // that is not proven to be what `T` is here is checked where it
            // is given, in a program that leaves its other checks out.
            for (n, t, v) in &vals {
                let Some((_, fty)) = rd.fields.iter().find(|(f, _)| f == n) else {
                    continue;
                };
                if !mentions(fty, &gens) {
                    continue;
                }
                let want = subst(fty, &gens, &binds);
                if crate::lower::ty::checks(&want)
                    && !needs_check(t, &want)
                    && !self.proven_value(v, t, &want)
                    && !self.check_at(v, &want, &format!("{}.{n}", rd.name), true)
                {
                    self.loose.insert((span.start, span.end));
                }
                if names_a_parameter(&want) && !self.proven_value(v, t, &want) {
                    // Nor does any check here say it is a `T` of the function
                    // around.
                    self.loose.insert((span.start, span.end));
                }
            }
            if !gens.is_empty() {
                let each = vals.iter().filter_map(|(n, t, v)| {
                    let (_, fty) = rd.fields.iter().find(|(f, _)| f == n)?;
                    Some((fty, Some(t), *v))
                });
                if let Some(told) = self.told(&gens, each) {
                    let args = gens.iter().map(|g| told[g].clone()).collect();
                    let made = Ty::Record(rd.name.clone(), args);
                    self.given.insert((span.start, span.end), made);
                }
            }
            // The constructor makes a map with every field in the record's
            // order, and tests each. Here a field that is not proven is
            // checked where it is given, by the same words (one that names a
            // type parameter was, above), so nothing is left to test: written
            // out in that order, the record is the map, with one shape
            // wherever it is made. One in another order, or with a field left
            // to its default (which is a value written out), is only put
            // together ([`crate::lower::shapes::put_together`]).
            let open: Vec<(&Expr, Ty, String)> = vals
                .iter()
                .filter_map(|(n, t, v)| {
                    let (_, want) = rd.fields.iter().find(|(f, _)| f == n)?;
                    let open = crate::lower::ty::checks(want)
                        && !mentions(want, &gens)
                        && !needs_check(t, want)
                        && !self.proven_value(v, t, want);
                    open.then(|| (*v, want.clone(), format!("{}.{n}", rd.name)))
                })
                .collect();
            let fine = !dynamic && self.diags.len() == said;
            if fine && (open.is_empty() || self.stmt_end.is_some()) {
                for (v, want, what) in open {
                    self.check_at(v, &want, &what, true);
                }
                let in_order = vals.len() == rd.fields.len()
                    && !vals.is_empty()
                    && vals
                        .iter()
                        .zip(&rd.fields)
                        .all(|((n, _, _), (f, _))| n == f);
                let (start, end) = self.bare(span);
                if in_order {
                    self.elide.push(Resolution::Rename {
                        start,
                        end: args[0].span.start + 1,
                        text: format!("{{__record: \"{}\", ", rd.name),
                    });
                    self.elide.push(Resolution::Rename {
                        start: end - 1,
                        end,
                        text: String::new(),
                    });
                } else {
                    let callee = format!("_cg_new_{}", rd.name);
                    if self.text.get(start..start + callee.len()) == Some(&callee) {
                        self.elide.push(Resolution::Rename {
                            start,
                            end: start + callee.len(),
                            text: format!("_cg_put_{}", rd.name),
                        });
                    }
                }
            }
        } else {
            for a in args {
                self.infer(a);
            }
        }
        Ty::Record(
            rd.name.clone(),
            gens.iter()
                .map(|g| binds.get(g).cloned().unwrap_or(Ty::Any))
                .collect(),
        )
    }

    /// Where an expression itself starts and ends. The parser gives one in
    /// parentheses a span that takes them in, and whoever holds it goes by
    /// that. A rewrite of an expression's own first or last sign leaves them.
    fn bare(&self, span: Span) -> (usize, usize) {
        let whole = (span.start, span.end);
        let own = self.text.get(span.start..span.end);
        let Some(Ok(mut signs)) = own.filter(|t| t.starts_with('(')).map(tokenize) else {
            return whole;
        };
        signs.retain(|t| !matches!(t.kind, TokenKind::Newline | TokenKind::Eof));
        // For each sign that closes, the one that opened it.
        let (mut open, mut opened) = (Vec::new(), vec![None; signs.len()]);
        for (i, sign) in signs.iter().enumerate() {
            match sign.kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => open.push(i),
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                    opened[i] = open.pop();
                }
                _ => {}
            }
        }
        let (mut first, mut last) = (0, signs.len().saturating_sub(1));
        while first < last && signs[first].kind == TokenKind::LParen && opened[last] == Some(first)
        {
            first += 1;
            last -= 1;
        }
        match (signs.get(first), signs.get(last)) {
            (Some(a), Some(b)) => (span.start + a.span.start, span.start + b.span.end),
            _ => whole,
        }
    }

    /// A variant made with every part proven or checked where it is given
    /// is the map its constructor makes, written out: the constructor checks
    /// each part again, and where checks are left out that check walks the
    /// whole of what the variant carries (every child of a tree, at every
    /// node). As a map written out it has one shape wherever it is made.
    fn variant_written_out(&mut self, en: &str, v: &types::Variant, args: &[Expr], span: Span) {
        // The lines a stretch of the call holds stay lines.
        let lines =
            |ck: &Self, from: usize, to: usize| "\n".repeat(ck.gap(from, to).matches('\n').count());
        let head = format!("{{__enum: \"{en}\", __variant: \"{}\"", v.name);
        let (start, end) = self.bare(span);
        let Some(first) = args.first() else {
            self.elide.push(Resolution::Rename {
                start,
                end,
                text: format!("{head}}}{}", lines(self, start, end)),
            });
            return;
        };
        self.elide.push(Resolution::Rename {
            start,
            end: first.span.start,
            text: format!(
                "{head}, {}: {}",
                v.fields[0].0,
                lines(self, start, first.span.start)
            ),
        });
        for (i, pair) in args.windows(2).enumerate() {
            let (from, to) = (pair[0].span.end, pair[1].span.start);
            self.elide.push(Resolution::Rename {
                start: from,
                end: to,
                text: format!(", {}: {}", v.fields[i + 1].0, lines(self, from, to)),
            });
        }
        let last = args[args.len() - 1].span.end;
        self.elide.push(Resolution::Rename {
            start: last,
            end,
            text: format!("{}}}", lines(self, last, end)),
        });
    }

    fn enum_ctor(&mut self, name: &str, args: &[Expr], span: Span) -> Option<Ty> {
        let prog = self.prog;
        for (en, ed) in &prog.enums {
            let Some(vn) = name.strip_prefix(&format!("_cg_{en}_")) else {
                continue;
            };
            let Some(v) = ed.variants.iter().find(|v| v.name == vn) else {
                for a in args {
                    self.infer(a);
                }
                let have: Vec<&str> = ed.variants.iter().map(|x| x.name.as_str()).collect();
                self.err(
                    "E1207",
                    format!("enum `{en}` has no variant `{vn}`"),
                    span,
                    Some(format!("its variants are: {}", have.join(", "))),
                );
                return Some(Ty::Enum(en.clone(), vec![]));
            };
            let gens = ed.generics.clone();
            let params: Vec<Ty> = v.fields.iter().map(|(_, t)| t.clone()).collect();
            let mut binds = HashMap::new();
            let said = self.diags.len();
            let arg_tys: Vec<Ty> = args.iter().map(|a| self.infer(a)).collect();
            if arg_tys.len() != params.len() {
                self.err(
                    "E1208",
                    format!(
                        "`{en}.{vn}` takes {} field(s), given {}",
                        params.len(),
                        arg_tys.len()
                    ),
                    span,
                    Some(format!(
                        "expected {} here, because of the declaration of `{vn}`",
                        params.len()
                    )),
                );
            } else {
                for (p, t) in params.iter().zip(&arg_tys) {
                    unify(p, t, &gens, &mut binds);
                }
                // What a variant carries is believed wherever the enum is:
                // each part is proven, or checked where it is given (an
                // `Any` always, as before; a `List<Any>` for a `List<Int>`
                // where the program leaves its other checks out).
                let mut whole = true;
                for (i, (p, t)) in params.iter().zip(&arg_tys).enumerate() {
                    let want = subst(p, &gens, &binds);
                    let hint = format!(
                        "expected `{want}` here, because of field `{}` of `{en}.{vn}`",
                        v.fields[i].0
                    );
                    if !self.expect(&args[i], t, &want, "E1201", hint) {
                        whole = false;
                        continue;
                    }
                    let what = format!("{en}.{vn} {}", v.fields[i].0);
                    if needs_check(t, &want) {
                        whole &= self.check_any(&args[i], t, &want, &what);
                    } else if crate::lower::ty::checks(&want)
                        && !self.proven_value(&args[i], t, &want)
                    {
                        whole &= self.check_at(&args[i], &want, &what, true);
                    }
                }
                if whole {
                    // A variant fits whatever the enum's other parameters
                    // are: `Ok(1)` is a `Result<Int, E>` for every `E`.
                    let made = Ty::Enum(
                        en.clone(),
                        gens.iter()
                            .map(|g| binds.get(g).cloned().unwrap_or(Ty::Never))
                            .collect(),
                    );
                    self.whole.insert((span.start, span.end), made);
                    if self.diags.len() == said {
                        self.variant_written_out(en, v, args, span);
                    }
                }
            }
            return Some(Ty::Enum(
                en.clone(),
                gens.iter()
                    .map(|g| binds.get(g).cloned().unwrap_or(Ty::Any))
                    .collect(),
            ));
        }
        None
    }

    /// `xs.sort()`, `min`, `max`, `sort_by` with a record as its key and
    /// `unique` on a list of records or enums go by the type's own `impl
    /// Ord` or `impl Eq` where it has one, as `<` and `==` do (#59). cig's
    /// own methods would order and compare the maps the records are.
    fn own_order(
        &mut self,
        receiver: &Expr,
        recv: &Ty,
        name: &str,
        args: &[Expr],
        safe: bool,
        span: Span,
    ) {
        let (Ty::List(el) | Ty::ListView(el)) = recv else {
            return;
        };
        let (helper, iface, method, of) = match (name, args.len()) {
            ("sort", 0) => ("_cg_sorted", "Ord", "cmp", (**el).clone()),
            ("min", 0) => ("_cg_least", "Ord", "cmp", (**el).clone()),
            ("max", 0) => ("_cg_most", "Ord", "cmp", (**el).clone()),
            ("unique", 0) => ("_cg_distinct", "Eq", "eq", (**el).clone()),
            ("sort_by", 1) => match self.last_args.first() {
                Some(Ty::Fn(_, key)) => ("_cg_sorted_by", "Ord", "cmp", (**key).clone()),
                _ => return,
            },
            _ => return,
        };
        let of = strip_opt(&of);
        if !matches!(of, Ty::Record(..) | Ty::Enum(..)) || self.select(iface, &of).is_err() {
            return;
        }
        // The helper takes what compares two values: the dispatcher, which
        // picks the `impl` by the value and goes through its door.
        let params = if args.is_empty() { "xs" } else { "xs, key" };
        let Some(func) = self.local(|n| {
            format!(
                "pull {n}({params}) {{ snuff {helper}({params}, _cg_dispatch_{iface}_{method}) }}"
            )
        }) else {
            return;
        };
        self.resolutions.push(Resolution::Method {
            recv_start: receiver.span.start,
            recv_end: receiver.span.end,
            call_end: span.end,
            func,
            has_args: !args.is_empty(),
            safe,
        });
    }

    /// `receiver.name(...)` with `name` from interface `iface`, picked by
    /// the value when it runs: a dispatcher declared on this line, so a
    /// value with no `impl` fails here.
    fn dispatch_by_value(
        &mut self,
        iface: &str,
        receiver: &Expr,
        name: &str,
        nargs: usize,
        safe: bool,
        span: Span,
    ) {
        let prog = self.prog;
        let params: Vec<String> = (1..=nargs).map(|k| format!("a{k}")).collect();
        let list = if params.is_empty() {
            String::new()
        } else {
            format!(", {}", params.join(", "))
        };
        let lines = crate::lower::dispatch_lines(prog, iface, name, &list);
        let plain = params.join(", ");
        let slot = self.resolutions.len();
        let tail = self.dispatch_tail(iface, name, &list, &plain);
        let func = match self.local(|n| format!("pull {n}(self{list}) {{ {lines}snuff {tail} }}")) {
            Some(local) => {
                self.dispatchers.push(Dispatcher {
                    slot,
                    name: local.clone(),
                    iface: iface.to_string(),
                    method: name.to_string(),
                    list: list.clone(),
                    plain: plain.clone(),
                });
                local
            }
            None => format!("_cg_dispatch_{iface}_{name}"),
        };
        self.resolutions.push(Resolution::Method {
            recv_start: receiver.span.start,
            recv_end: receiver.span.end,
            call_end: span.end,
            func,
            has_args: nargs > 0,
            safe,
        });
    }

    /// Where a dispatcher beside a statement goes when none of the `impl`s
    /// this file knows is the value's. The file that is the program knows
    /// them all: the value's own method (a function a map holds, a
    /// built-in's). A module cannot know the `impl`s of the files that use
    /// it (#68): the program's dispatcher, which ends the same way.
    fn dispatch_tail(&self, iface: &str, method: &str, list: &str, plain: &str) -> String {
        let takes_self = self.prog.interfaces.get(iface).is_some_and(|i| {
            i.methods
                .iter()
                .any(|m| m.name == method && m.params.first().is_some_and(|p| p.name == "self"))
        });
        if self.prog.module && takes_self {
            format!("_cg_dispatch_{iface}_{method}(self{list})")
        } else {
            format!("self.{method}({plain})")
        }
    }

    fn method(&mut self, receiver: &Expr, name: &str, args: &[Expr], safe: bool, span: Span) -> Ty {
        let prog = self.prog;
        self.given.remove(&(span.start, span.end));
        let alone = self.alone_at.take() == Some((span.start, span.end));
        // `fs.size(p)`: a stdlib module call
        if let ExprKind::Ident(m) = &receiver.kind {
            if self.find_var(m).is_none() && stdlib::is_module(m) {
                let what = format!("{m}.{name}");
                return match stdlib::function(Some(m), name) {
                    Some(s) => self.apply_sig(&what, &s, args, span, HashMap::new()),
                    None => {
                        for a in args {
                            self.infer(a);
                        }
                        Ty::Any
                    }
                };
            }
        }
        // `plan.f(x)` for `use tools.plan`: the module's signature.
        if let ExprKind::Ident(l) = &receiver.kind {
            if let Some(sig) = prog.module_fns.get(&format!("{l}.{name}")).cloned() {
                self.callee = Some(receiver.span.start);
                self.infer(receiver);
                self.callee = None;
                let what = format!("{l}.{name}");
                let itself = (receiver.span, format!("__cg_o_{l}"));
                let t = self.module_call(&what, &sig, args, span, itself);
                return if safe { opt(t) } else { t };
            }
        }
        let rt = self.infer(receiver);
        if crate::effects::MUTATORS.contains(&name)
            && has_any(&strip_opt(&rt))
            && !self.only_here(receiver.span.start)
        {
            // A write through an `Any`, or into a list of `Any`.
            self.unsafe_at.push(receiver.span.start);
        }
        if !safe {
            self.must_be_value(receiver, &rt, &format!("`.{name}` is called on it"), span);
        }
        let recv = strip_opt(&rt);
        // A `Map<K, V>` or a `Set<T>` (#38).
        if let Some(t) = self.keyed_method(receiver, name, args, safe, span, &recv) {
            return if safe { opt(t) } else { t };
        }
        let bounded = match &recv {
            Ty::Param(p) => self.bounds_of(p).cloned().map(|b| (p.clone(), b)),
            _ => None,
        };
        let result = if let Some((p, bs)) = bounded {
            // A bounded `T` (#38): the methods of its bounds.
            self.bounded_method(receiver, &p, &bs, name, args, safe, span)
        } else if matches!(recv, Ty::Any | Ty::Param(_) | Ty::Fn(..)) {
            // An interface's method on a value the checker cannot see: picked
            // by the value when it runs, by a dispatcher declared on this
            // line (so a value with no `impl` fails here).
            if !matches!(recv, Ty::Fn(..)) {
                if let Some(i) = prog
                    .interfaces
                    .values()
                    .find(|i| i.methods.iter().any(|m| m.name == name))
                {
                    self.dispatch_by_value(&i.name, receiver, name, args.len(), safe, span);
                }
            }
            for a in args {
                self.infer(a);
            }
            Ty::Any
        } else if let Ty::Channel(el) = &recv {
            self.channel_method(receiver, name, args, (**el).clone(), safe, span)
        } else if matches!(&recv, Ty::ListView(_))
            && matches!(name, "push" | "pop" | "insert" | "remove")
        {
            for a in args {
                self.infer(a);
            }
            self.err(
                "E1215",
                format!("`{recv}` is read-only: `.{name}` would write through it"),
                span,
                Some("a `ListView<T>` is for reading; ask for a `List<T>` to write, or `.copy()` it first".into()),
            );
            Ty::Any
        } else if let Some(s) = stdlib::method(&recv, name) {
            // D2 (#22, rule (a)): a mutating method through
            // a `stick`-bound path is a write through a name that cannot
            // be written to. Refused at medium and above. The ListView
            // arm above runs first for read-only lists, so this one only
            // fires for a writable receiver whose root is a `stick`.
            if STICK_MUTATORS.contains(&name)
                && matches!(strip_opt(&recv), Ty::List(_) | Ty::Map(_))
            {
                let how = format!("`.{name}` would write through it");
                self.stick_write(receiver, &how, span, true);
            }
            if self.d2_applies()
                && STICK_MUTATORS.contains(&name)
                && matches!(strip_opt(&recv), Ty::List(_) | Ty::Map(_))
            {
                if let Some(root) = self.stick_root(receiver) {
                    self.err(
                        "E1215",
                        format!("`{root}` is a `stick` and `.{name}` would write through it"),
                        span,
                        Some(format!(
                            "declare it with `roll {root} = ...` if it has to change, or call `.copy()` for a fresh list"
                        )),
                    );
                    // Fall through: still check the argument types so a
                    // caller fixing the stick-vs-roll sees the real
                    // signature, not a second error about the receiver.
                }
            }
            let mut binds = HashMap::new();
            match &recv {
                Ty::List(t) | Ty::ListView(t) => {
                    binds.insert("T".to_string(), (**t).clone());
                }
                Ty::Map(t) => {
                    binds.insert("V".to_string(), (**t).clone());
                }
                _ => {}
            }
            if name == "inc" && !matches!(&recv, Ty::Map(v) if matches!(**v, Ty::Int | Ty::Float)) {
                // A key that isn't there yet gets a number, whatever the map
                // is said to hold.
                self.unsafe_at.push(receiver.span.start);
            }
            self.soft = self.soft_target(receiver);
            let alone = alone && !safe;
            self.into = Some(Into {
                shown: self.shown_into(receiver),
                said: self.said(receiver),
                text: self
                    .plain_text(receiver)
                    .filter(|_| alone)
                    .map(str::to_string),
                name: matches!(receiver.kind, ExprKind::Ident(_)),
            });
            self.with_items = matches!(recv, Ty::List(_) | Ty::ListView(_))
                && CALLS_WITH_ITEMS.contains(&name)
                && self.trusted(receiver);
            let mapped = self.with_items && name == "map";
            let t = self.apply_sig(&format!(".{name}"), &s, args, span, binds);
            if let Some(of) = args.first().filter(|_| mapped) {
                // A list of what the function gives, one for each item.
                if let Some(of) = self.proven_to_give(of).filter(|t| !any_within(t)) {
                    let gives = Ty::List(Box::new(of));
                    self.given.insert((span.start, span.end), gives);
                }
            }
            self.own_order(receiver, &recv, name, args, safe, span);
            t
        } else {
            // an interface method, picked by the receiver's type
            let candidates: Vec<(&types::InterfaceDecl, &types::FnSig)> = prog
                .interfaces
                .values()
                .filter_map(|i| i.methods.iter().find(|m| m.name == name).map(|m| (i, m)))
                .collect();
            if candidates.is_empty() {
                for a in args {
                    self.infer(a);
                }
                let record = matches!(recv, Ty::Record(..) | Ty::Enum(..)) && !any_within(&recv);
                if name == "copy" && args.is_empty() && !safe && record {
                    // cig's copy of a map has the same keys with the same values. (Its
                    // type stays an `Any`: a copy may be given a key more.)
                    if self.trusted(receiver) && !self.may_hold(receiver, name) {
                        self.given.insert((span.start, span.end), recv.clone());
                    }
                }
                // A method a built-in type does not have stops the program
                // when it runs (cig's E404), so it is said here. What cig has
                // and this checker holds no signature for stays unchecked.
                let none = match &recv {
                    Ty::Int | Ty::Float | Ty::Bool | Ty::Sized(_) => true,
                    Ty::Text | Ty::Path | Ty::List(_) | Ty::ListView(_) => {
                        !stdlib::cig_has_method(&recv, name)
                    }
                    // `m.f()` may call a function the map holds under `f`.
                    Ty::Map(v) => {
                        !matches!(**v, Ty::Any | Ty::Fn(..)) && !stdlib::cig_has_method(&recv, name)
                    }
                    _ => false,
                };
                if matches!(&recv, Ty::List(_) | Ty::ListView(_) | Ty::Map(_)) {
                    // One this checker holds no signature for may write
                    // anything into the list or the map.
                    self.unsafe_at.push(receiver.span.start);
                }
                if none {
                    self.err(
                        "E1313",
                        format!("`{recv}` has no method `{name}`"),
                        span,
                        Some(format!(
                            "write a function that takes the `{recv}`, or an `interface` with `{name}` and an `impl` of it for `{recv}`"
                        )),
                    );
                }
                Ty::Any
            } else {
                let mut missing = None;
                let found =
                    candidates
                        .iter()
                        .find_map(|(i, m)| match self.select(&i.name, &recv) {
                            Ok((im, _)) => Some((i, m, im)),
                            Err(miss) => {
                                if missing.is_none() {
                                    missing = miss;
                                }
                                None
                            }
                        });
                if found.is_none() {
                    if let Some(u) = missing {
                        let impls::Unmet {
                            im,
                            param: g,
                            bound: b,
                            ty: t,
                        } = *u;
                        // A generic `impl` fits, and its bound does not hold.
                        for a in args {
                            self.infer(a);
                        }
                        self.err(
                            "E1230",
                            format!(
                                "`{t}` doesn't implement `{b}`, which `impl {} for {}` needs for `{g}`",
                                im.interface, im.for_ty
                            ),
                            span,
                            Some(format!("write `impl {b} for {t} {{ ... }}` (or `derive({b})` once `derive` is built)")),
                        );
                        return Ty::Any;
                    }
                }
                match found {
                    Some((i, m, im)) => {
                        // A method that writes through `self`, or through
                        // what it is handed, writes through a `stick` given
                        // as that (#22 D2).
                        let func = types::impl_fn_name(&i.name, &im.for_ty, name);
                        if let Some(fx) = self.effects.get(&func).cloned() {
                            let how = format!("`.{name}` writes through what it is given");
                            if fx.params.first() == Some(&true) {
                                self.stick_write(receiver, &how, span, false);
                            }
                            for (k, a) in args.iter().enumerate() {
                                if fx.params.get(k + 1) == Some(&true) {
                                    self.stick_write(a, &how, a.span, false);
                                }
                            }
                        }
                        self.resolutions.push(Resolution::Method {
                            recv_start: receiver.span.start,
                            recv_end: receiver.span.end,
                            call_end: span.end,
                            func: types::impl_fn_name(&i.name, &im.for_ty, name),
                            has_args: !args.is_empty(),
                            safe,
                        });
                        // `Self` in the interface's signature is the receiver's type.
                        let selfs = vec![crate::lower::SELF.to_string()];
                        let sb: HashMap<String, Ty> =
                            [(selfs[0].clone(), recv.clone())].into_iter().collect();
                        let params: Vec<Ty> = m
                            .params
                            .iter()
                            .filter(|p| p.name != "self")
                            .map(|p| subst(&p.ty.clone().unwrap_or(Ty::Any), &selfs, &sb))
                            .collect();
                        let ret = subst(&m.ret.clone().unwrap_or(Ty::Any), &selfs, &sb);
                        let t = self.apply(
                            name,
                            &[],
                            &params,
                            0,
                            None,
                            &ret,
                            args,
                            span,
                            HashMap::new(),
                        );
                        let tys = std::mem::take(&mut self.last_args);
                        self.impl_call(
                            &func,
                            name,
                            receiver,
                            &rt,
                            safe,
                            args,
                            &tys,
                            Some((span, &t)),
                        );
                        t
                    }
                    None => {
                        for a in args {
                            self.infer(a);
                        }
                        let names: Vec<&str> =
                            candidates.iter().map(|(i, _)| i.name.as_str()).collect();
                        self.err(
                            "E1313",
                            format!("no `impl` gives `{recv}` the method `{name}`"),
                            span,
                            Some(format!(
                                "`{name}` belongs to {}; add `impl {} for {recv} {{ ... }}`",
                                names.join(", "),
                                names[0]
                            )),
                        );
                        Ty::Any
                    }
                }
            }
        };
        if safe {
            opt(result)
        } else {
            result
        }
    }
}

/// Does a value of type `found` need a check when the program runs to be
/// sure it fits `want`?
/// Does this statement list always end in a `snuff` or a `cough` (or a call
/// that never returns)? `exits`: the calls of `exit` that are cig's where
/// they stand, by where each is written; without it the name is taken at its
/// word, which is enough for a warning.
fn ends(ss: &[Stmt], exits: Option<&HashSet<usize>>) -> bool {
    ss.iter().any(|s| stmt_ends(s, exits)) || match_ends(ss, exits)
}

/// The done flag of a lowered `match` whose arm this statement is: the
/// condition starts with `not <done flag>`.
fn arm_flag(s: &Stmt) -> Option<&str> {
    fn leftmost(e: &Expr) -> &Expr {
        match &e.kind {
            ExprKind::Binary {
                op: BinOp::And,
                lhs,
                ..
            } => leftmost(lhs),
            _ => e,
        }
    }
    let Stmt::If {
        branches,
        otherwise: None,
        ..
    } = s
    else {
        return None;
    };
    let [(cond, _)] = branches.as_slice() else {
        return None;
    };
    match &leftmost(cond).kind {
        ExprKind::Unary {
            op: UnOp::Not,
            expr,
        } => match &expr.kind {
            ExprKind::Ident(n) if n.starts_with("__cg_d") => Some(n.as_str()),
            _ => None,
        },
        _ => None,
    }
}

/// Is this statement an arm of a lowered `match`?
fn is_match_arm(s: &Stmt) -> bool {
    arm_flag(s).is_some()
}

/// A lowered `match` is a run of `if not done and ... { }` arms with no
/// `else`; the checker already refuses one that is not exhaustive (E1211), so
/// when every arm ends the match does too.
fn match_ends(ss: &[Stmt], exits: Option<&HashSet<usize>>) -> bool {
    let mut arms = ss.iter().filter(|s| is_match_arm(s)).peekable();
    arms.peek().is_some()
        && arms.all(|s| match (s, arm_flag(s)) {
            (Stmt::If { branches, .. }, Some(flag)) => {
                let b = &branches[0].1.stmts;
                ends(b, exits) || guarded_arm_ends(b, flag, exits)
            }
            _ => false,
        })
}

/// An arm with a guard lowers to `if (guard) { done = true; body }` as the
/// arm's last statement, `done` being the arm's own flag: where the guard
/// does not hold a later arm takes the value (the cover check has seen to
/// that), so the arm ends when the body under the guard does. An arm with
/// no guard sets the flag itself, in front of its body: an `if` with no
/// `else` at the end of that body is the body's own, and falling out of it
/// is falling out of the `match`. The last arm of a `match` written inside
/// the body has the same look with another flag, and is no guard either.
fn guarded_arm_ends(arm: &[Stmt], flag: &str, exits: Option<&HashSet<usize>>) -> bool {
    let Some(
        last @ Stmt::If {
            branches,
            otherwise: None,
            ..
        },
    ) = arm.last()
    else {
        return false;
    };
    let [(_, under)] = branches.as_slice() else {
        return false;
    };
    let sets_done = matches!(under.stmts.first(), Some(Stmt::Assign {
        target: AssignTarget::Var(n, _),
        ..
    }) if n == flag);
    !is_match_arm(last) && sets_done && ends(&under.stmts, exits)
}

fn stmt_ends(s: &Stmt, exits: Option<&HashSet<usize>>) -> bool {
    match s {
        Stmt::Snuff { .. } | Stmt::Cough { .. } => true,
        Stmt::If {
            branches,
            otherwise,
            ..
        } => {
            otherwise.as_ref().is_some_and(|b| ends(&b.stmts, exits))
                && branches.iter().all(|(_, b)| ends(&b.stmts, exits))
        }
        // `while true { ... }` with no `break` never falls out.
        Stmt::While { cond, body, .. } => {
            matches!(cond.kind, ExprKind::Bool(true)) && !has_break(&body.stmts)
        }
        Stmt::Try {
            body,
            handler,
            finally,
            ..
        } => {
            finally.as_ref().is_some_and(|b| ends(&b.stmts, exits))
                || (ends(&body.stmts, exits)
                    && handler.as_ref().is_none_or(|h| ends(&h.stmts, exits)))
        }
        Stmt::Burn { body, unburn, .. } => {
            ends(&body.stmts, exits) && unburn.as_ref().is_none_or(|u| ends(&u.stmts, exits))
        }
        Stmt::Expr(e) => never_returns(e, exits),
        _ => false,
    }
}

/// A call of cig's `exit`: the program ends there.
fn never_returns(e: &Expr, exits: Option<&HashSet<usize>>) -> bool {
    matches!(&e.kind, ExprKind::Call { callee, .. }
        if matches!(&callee.kind, ExprKind::Ident(n) if n == "exit")
            && exits.is_none_or(|x| x.contains(&callee.span.start)))
}

/// A `break` that leaves this loop (not one inside a loop nested in it).
fn has_break(ss: &[Stmt]) -> bool {
    ss.iter().any(|s| match s {
        Stmt::Break(_) => true,
        Stmt::If {
            branches,
            otherwise,
            ..
        } => {
            branches.iter().any(|(_, b)| has_break(&b.stmts))
                || otherwise.as_ref().is_some_and(|b| has_break(&b.stmts))
        }
        Stmt::Try {
            body,
            handler,
            finally,
            ..
        } => {
            has_break(&body.stmts)
                || handler.as_ref().is_some_and(|b| has_break(&b.stmts))
                || finally.as_ref().is_some_and(|b| has_break(&b.stmts))
        }
        Stmt::Burn { body, unburn, .. } => {
            has_break(&body.stmts) || unburn.as_ref().is_some_and(|b| has_break(&b.stmts))
        }
        _ => false,
    })
}

fn needs_check(found: &Ty, want: &Ty) -> bool {
    crate::lower::ty::checks(want)
        && (matches!(found, Ty::Any) || (matches!(strip_opt(want), Ty::Sized(_)) && found != want))
}

/// A whole number written out: `3`, `-3`.
fn int_literal(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Int(v) => Some(*v),
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } => match &expr.kind {
            ExprKind::Int(v) => v.checked_neg(),
            _ => None,
        },
        _ => None,
    }
}

/// Where a statement's own text ends: after its last expression or its
/// closing `}`, before any comment and the line's end (cig's span for a
/// simple statement runs on through both).
fn stmt_tail(s: &Stmt) -> Option<usize> {
    Some(match s {
        Stmt::Declare { value, .. } | Stmt::Assign { value, .. } | Stmt::Cough { value, .. } => {
            value.span.end
        }
        Stmt::Snuff { value, .. } => value.as_ref()?.span.end,
        Stmt::Exhale { values, .. } => values.last()?.span.end,
        Stmt::Expr(e) => e.span.end,
        Stmt::If {
            branches,
            otherwise,
            ..
        } => match otherwise {
            Some(b) => b.span.end,
            None => branches.last()?.1.span.end,
        },
        Stmt::While { body, .. } | Stmt::For { body, .. } => body.span.end,
        Stmt::Try {
            body,
            handler,
            finally,
            ..
        } => {
            finally
                .as_ref()
                .or(handler.as_ref())
                .unwrap_or(body)
                .span
                .end
        }
        Stmt::Burn { body, unburn, .. } => unburn.as_ref().unwrap_or(body).span.end,
        Stmt::Pull(_) | Stmt::Chain(_) | Stmt::Pack(_) | Stmt::Break(_) | Stmt::Continue(_) => {
            return None
        }
    })
}

/// Does a layer declared for `d` apply to a value of type `t`? `Path` and
/// `Text` are told apart here: a layer is what makes them different.
fn layer_fits(d: &Ty, t: &Ty) -> bool {
    match (d, t) {
        (Ty::List(a), Ty::List(_)) | (Ty::Map(a), Ty::Map(_)) => {
            matches!(**a, Ty::Any) || assignable(t, d)
        }
        (Ty::Record(a, _), Ty::Record(b, _)) | (Ty::Enum(a, _), Ty::Enum(b, _)) => a == b,
        (Ty::Text, Ty::Text)
        | (Ty::Path, Ty::Path)
        | (Ty::Int, Ty::Int)
        | (Ty::Float, Ty::Float)
        | (Ty::Bool, Ty::Bool) => true,
        (Ty::Sized(a), Ty::Sized(b)) => a == b,
        _ => false,
    }
}

/// The built-in layers: the function, its result, and whether it is an
/// effect (needs a burn).
fn builtin_layer(layer: &str, t: &Ty) -> Option<(&'static str, Ty, bool)> {
    match (layer, t) {
        ("measure", Ty::List(_) | Ty::Map(_) | Ty::Text) => Some(("len", Ty::Int, false)),
        ("measure", Ty::Path) => Some(("fs.size", Ty::Int, false)),
        ("into", Ty::List(_)) => Some(("_cg_into_list", Ty::Null, false)),
        ("into", Ty::Channel(_)) => Some(("_cg_into_channel", Ty::Null, false)),
        ("into", Ty::Path | Ty::Text) => Some(("_cg_into_path", Ty::Null, true)),
        _ => None,
    }
}

/// A function's name as written: an `impl` method's lowered name is
/// `_cg_impl_<interface>_<type>_<method>`.
fn shown_name(n: &str) -> String {
    if n.starts_with("_cg_impl_") {
        if let Some(i) = n.rfind('_') {
            return n[i + 1..].to_string();
        }
    }
    n.to_string()
}

/// The type of a literal, worked out without checking anything (so without
/// reporting anything twice).
fn literal_ty(e: &Expr) -> Option<Ty> {
    Some(match &e.kind {
        ExprKind::Null => Ty::Null,
        ExprKind::Bool(_) => Ty::Bool,
        ExprKind::Int(_) => Ty::Int,
        ExprKind::Float(_) => Ty::Float,
        ExprKind::Str(_) => Ty::Text,
        ExprKind::List(items) => {
            let mut el: Option<Ty> = None;
            for i in items {
                let t = literal_ty(i)?;
                el = Some(match el {
                    Some(o) => join(&o, &t),
                    None => t,
                });
            }
            Ty::List(Box::new(el.unwrap_or(Ty::Any)))
        }
        _ => return None,
    })
}

fn strip_opt(t: &Ty) -> Ty {
    match t {
        Ty::Opt(i) => (**i).clone(),
        o => o.clone(),
    }
}

fn opt(t: Ty) -> Ty {
    match t {
        Ty::Any | Ty::Opt(_) => t,
        o => Ty::Opt(Box::new(o)),
    }
}

fn arith(op: BinOp, l: &Ty, r: &Ty) -> Ty {
    use Ty::*;
    match (l, r) {
        // A sized number's arithmetic stays that size (and is range-checked).
        (Sized(a), Sized(b)) if a == b && op != BinOp::Div => Sized(*a),
        (Sized(a), Int) | (Int, Sized(a)) if op != BinOp::Div => Sized(*a),
        (Int | Sized(_), Int | Sized(_)) if op != BinOp::Div => Int,
        (Int | Sized(_), Int | Sized(_)) => Any,
        (Int | Sized(_) | Float, Int | Sized(_) | Float) => Float,
        (Text | Path, Text | Path) if op == BinOp::Add => Text,
        (List(a), List(b)) if op == BinOp::Add => List(Box::new(join(a, b))),
        _ => Any,
    }
}

/// The type of each name that can be assigned, scope by scope: what it is
/// known to be at one point, and what it was declared.
type Flow = Vec<HashMap<String, (Ty, Ty)>>;

/// Is this arm of a lowered `match` one with a guard? An arm without one
/// sets its done flag first; a guarded one sets it inside the guard's `if`.
fn arm_is_guarded(s: &Stmt) -> bool {
    match s {
        Stmt::If { branches, .. } => !branches[0].1.stmts.iter().any(|x| {
            matches!(x, Stmt::Assign { target: AssignTarget::Var(n, _), .. }
                if n.starts_with("__cg_d"))
        }),
        _ => false,
    }
}

/// Every name assigned under `ss`, in the functions and function values
/// written there too.
fn assigned_deep(ss: &[Stmt]) -> HashSet<String> {
    let mut out = HashSet::new();
    lint::walk_stmts(
        ss,
        &mut |s| {
            if let Stmt::Assign {
                target: AssignTarget::Var(n, _),
                ..
            } = s
            {
                out.insert(n.clone());
            }
        },
        &mut |_| {},
    );
    out
}

/// Does anything under `ss` call a function or a method?
fn calls(ss: &[Stmt]) -> bool {
    let mut found = false;
    lint::walk_stmts(ss, &mut |_| {}, &mut |e| {
        if matches!(e.kind, ExprKind::Call { .. } | ExprKind::Method { .. }) {
            found = true;
        }
    });
    found
}

/// What a function assigns that is not its own parameter or local.
fn free_assigned(f: &FnDecl) -> HashSet<String> {
    let mut names = assigned(&f.body.stmts);
    for p in f.params.iter() {
        names.remove(p);
    }
    for s in &f.body.stmts {
        if let Stmt::Declare { name, .. } = s {
            names.remove(name);
        }
    }
    names
}

/// Names assigned anywhere in these statements (to drop narrowing on loop entry).
fn assigned(ss: &[Stmt]) -> HashSet<String> {
    fn walk(ss: &[Stmt], out: &mut HashSet<String>) {
        for s in ss {
            match s {
                Stmt::Assign {
                    target: AssignTarget::Var(n, _),
                    ..
                } => {
                    out.insert(n.clone());
                }
                Stmt::If {
                    branches,
                    otherwise,
                    ..
                } => {
                    for (_, b) in branches {
                        walk(&b.stmts, out);
                    }
                    if let Some(b) = otherwise {
                        walk(&b.stmts, out);
                    }
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => walk(&body.stmts, out),
                Stmt::Try {
                    body,
                    handler,
                    finally,
                    ..
                } => {
                    walk(&body.stmts, out);
                    for b in handler.iter().chain(finally.iter()) {
                        walk(&b.stmts, out);
                    }
                }
                Stmt::Burn { body, unburn, .. } => {
                    walk(&body.stmts, out);
                    if let Some(b) = unburn {
                        walk(&b.stmts, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = HashSet::new();
    walk(ss, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FnSig, Param, RecordDecl};

    fn run(src: &str, prog: &types::Program) -> Vec<Diagnostic> {
        let ast = cigscript::syntax::parse(src).expect("test program parses");
        check(&ast, prog, &|o| o)
    }

    fn codes(d: &[Diagnostic]) -> Vec<&'static str> {
        d.iter().map(|d| d.code).collect()
    }

    fn at(src: &str, needle: &str) -> usize {
        src.find(needle)
            .unwrap_or_else(|| panic!("{needle} not in source"))
    }

    fn move_rec() -> RecordDecl {
        RecordDecl {
            name: "Move".into(),
            generics: vec![],
            derives: vec![],
            defaults: vec![],
            fields: vec![("src".into(), Ty::Path), ("dst".into(), Ty::Path)],
            public: false,
            at: At::default(),
        }
    }

    fn param(n: &str, t: Option<Ty>) -> Param {
        Param {
            name: n.into(),
            ty: t,
            mode: types::Mode::Shared,
        }
    }

    #[test]
    fn a_map_of_unlike_values_is_not_one_of_texts() {
        let map = |t: Ty| Ty::Map(Box::new(t));
        let opt = |t: Ty| Ty::Opt(Box::new(t));
        // Whichever comes first.
        for (a, b, both) in [
            (map(Ty::Any), map(Ty::Text), map(Ty::Any)),
            (map(map(Ty::Any)), map(map(Ty::Int)), map(map(Ty::Any))),
            (opt(map(Ty::Text)), opt(map(Ty::Any)), opt(map(Ty::Any))),
            (map(Ty::Int), map(Ty::Float), map(Ty::Float)),
            (map(Ty::Int), map(Ty::Text), Ty::Any),
        ] {
            assert_eq!(join(&a, &b), both);
            assert_eq!(join(&b, &a), both);
        }
        for src in [
            "for m in [{a: \"x\", b: [1]}, {a: \"y\"}] { if m.has(\"b\") { exhale m.b.sum() } }\n",
            "stick all = {x: {type: \"list\", of: [1]}, y: {type: \"text\"}}\nexhale all.x.of.sum()\n",
            "exhale [\"a\"].zip([1])\n",
        ] {
            assert_eq!(codes(&run(src, &types::Program::default())), [""; 0], "{src}");
        }
    }

    #[test]
    fn mismatch_on_a_typed_stick() {
        let src = "stick x = _cg_check(\"hi\", {k: \"int\"}, \"x\")\n";
        let mut p = types::Program::default();
        p.bindings.insert(0, Ty::Int);
        let d = run(src, &p);
        assert_eq!(codes(&d), ["E1201"]);
        assert!(d[0].message.contains("expected `Int`, found `Text`"));
        assert!(d[0].hint.as_deref().unwrap().contains("declared as `Int`"));
        let sp = d[0].span.unwrap();
        assert_eq!(&src[sp.start..sp.end], "\"hi\"");
    }

    #[test]
    fn null_into_a_non_optional() {
        let src = "stick x = _cg_check(null, {k: \"int\"}, \"x\")\n";
        let mut p = types::Program::default();
        p.bindings.insert(0, Ty::Int);
        assert_eq!(codes(&run(src, &p)), ["E1209"]);
    }

    #[test]
    fn record_literal_missing_and_extra_field() {
        let src = "stick a = _cg_new_Move({src: \"a\"})\nstick b = _cg_new_Move({src: \"a\", dst: \"b\", size: 1})\n";
        let mut p = types::Program::default();
        p.records.insert("Move".into(), move_rec());
        let d = run(src, &p);
        assert_eq!(codes(&d), ["E1205", "E1206"]);
        assert!(d[0].message.contains("missing the field `dst`"));
    }

    #[test]
    fn record_field_type_is_checked() {
        let src = "stick a = _cg_new_Move({src: \"a\", dst: 3})\n";
        let mut p = types::Program::default();
        p.records.insert("Move".into(), move_rec());
        let d = run(src, &p);
        assert_eq!(codes(&d), ["E1201"]);
        assert!(d[0].hint.as_deref().unwrap().contains("field `dst`"));
    }

    #[test]
    fn unknown_field_read() {
        let src = "stick m = _cg_new_Move({src: \"a\", dst: \"b\"})\nexhale m.src\nexhale m.nope\n";
        let mut p = types::Program::default();
        p.records.insert("Move".into(), move_rec());
        let d = run(src, &p);
        assert_eq!(codes(&d), ["E1204"]);
    }

    fn first_prog(src: &str) -> types::Program {
        let mut p = types::Program::default();
        let t = || Ty::Param("T".into());
        p.fns.insert(
            at(src, "pull first"),
            FnSig {
                name: "first".into(),
                generics: vec![("T".into(), vec![])],
                params: vec![param("xs", Some(Ty::List(Box::new(t()))))],
                ret: Some(Ty::Opt(Box::new(t()))),
                ..Default::default()
            },
        );
        p
    }

    #[test]
    fn generic_first_returns_t_or_null() {
        let src = "pull first(xs) {\n  snuff _cg_check(xs[0], {k: \"opt\", of: {k: \"any\"}}, \"result\")\n}\n\
stick ok = _cg_check(first([1, 2]), {k: \"opt\", of: {k: \"int\"}}, \"ok\")\n\
stick bad = _cg_check(first([1, 2]), {k: \"int\"}, \"bad\")\n\
stick worse = _cg_check(first([\"a\"]), {k: \"opt\", of: {k: \"int\"}}, \"worse\")\n";
        let mut p = first_prog(src);
        p.bindings
            .insert(at(src, "stick ok"), Ty::Opt(Box::new(Ty::Int)));
        p.bindings.insert(at(src, "stick bad"), Ty::Int);
        p.bindings
            .insert(at(src, "stick worse"), Ty::Opt(Box::new(Ty::Int)));
        let d = run(src, &p);
        assert_eq!(codes(&d), ["E1201", "E1201"], "{d:?}");
        assert!(d[0].message.contains("found `Int?`"));
        assert!(d[0].hint.as_deref().unwrap().contains("!= null"));
        assert!(d[1].message.contains("found `Text?`"));
    }

    #[test]
    fn generic_arity() {
        let src = "pull first(xs) { snuff null }\nstick a = first([1], 2)\n";
        let p = first_prog(src);
        assert_eq!(codes(&run(src, &p)), ["E1216"]);
    }

    #[test]
    fn snuff_of_the_wrong_type() {
        let src = "pull f(a) {\n  snuff _cg_check(\"x\", {k: \"int\"}, \"result\")\n}\n";
        let mut p = types::Program::default();
        p.fns.insert(
            0,
            FnSig {
                name: "f".into(),
                params: vec![param("a", None)],
                ret: Some(Ty::Int),
                ..Default::default()
            },
        );
        let d = run(src, &p);
        assert_eq!(codes(&d), ["E1217"]);
        assert!(d[0].hint.as_deref().unwrap().contains("result type of `f`"));
    }

    #[test]
    fn assignment_to_a_stick() {
        let src = "stick x = 1\nroll y = 1\ny = 2\nx = 2\n";
        let d = run(src, &types::Program::default());
        assert_eq!(codes(&d), ["E1215"]);
        assert_eq!(d[0].line, Some(4));
    }

    #[test]
    fn any_never_errors() {
        let src = "pull g(a) {\n  stick n = a.b + 1\n  stick y = _cg_check(a, {k: \"int\"}, \"y\")\n  stick z = _cg_check(mystery(a, 1), {k: \"text\"}, \"z\")\n  snuff _cg_check(a.c, {k: \"int\"}, \"result\")\n}\n\
roll r = null\nr = 5\nr = \"now text\"\nstick q = _cg_check(r, {k: \"int\"}, \"q\")\n";
        let mut p = types::Program::default();
        p.fns.insert(
            0,
            FnSig {
                name: "g".into(),
                params: vec![param("a", None)],
                ret: Some(Ty::Int),
                ..Default::default()
            },
        );
        p.bindings.insert(at(src, "stick y"), Ty::Int);
        p.bindings.insert(at(src, "stick z"), Ty::Text);
        p.bindings.insert(at(src, "stick q"), Ty::Int);
        assert_eq!(codes(&run(src, &p)), Vec::<&str>::new());
    }

    #[test]
    fn narrowing_by_null_checks() {
        let src = "pull f(o) {\n  stick a = _cg_check(o, {k: \"opt\", of: {k: \"int\"}}, \"a\")\n  if a != null {\n    stick b = _cg_check(a, {k: \"int\"}, \"b\")\n  }\n  if a == null {\n    snuff 0\n  }\n  stick c = _cg_check(a, {k: \"int\"}, \"c\")\n  stick d = _cg_check(a ?? 0, {k: \"int\"}, \"d\")\n}\n\
roll w = _cg_check(null, {k: \"opt\", of: {k: \"int\"}}, \"w\")\nstick e = _cg_check(w, {k: \"int\"}, \"e\")\n";
        let mut p = types::Program::default();
        p.fns.insert(
            0,
            FnSig {
                name: "f".into(),
                params: vec![param("o", None)],
                ..Default::default()
            },
        );
        let opt_int = Ty::Opt(Box::new(Ty::Int));
        p.bindings.insert(at(src, "stick a"), opt_int.clone());
        p.bindings.insert(at(src, "stick b"), Ty::Int);
        p.bindings.insert(at(src, "stick c"), Ty::Int);
        p.bindings.insert(at(src, "stick d"), Ty::Int);
        p.bindings.insert(at(src, "roll w"), opt_int);
        p.bindings.insert(at(src, "stick e"), Ty::Int);
        let d = run(src, &p);
        // only the un-narrowed top-level `w` is an error
        assert_eq!(codes(&d), ["E1201"], "{d:?}");
        assert!(d[0].message.contains("found `Int?`"));
    }

    #[test]
    fn enum_constructors() {
        let src = "stick a = _cg_Status_failed(\"disk\")\nstick b = _cg_Status_failed(1)\nstick c = _cg_Status_ok(1)\nstick d = _cg_Status_nope()\n";
        let mut p = types::Program::default();
        p.enums.insert(
            "Status".into(),
            types::EnumDecl {
                name: "Status".into(),
                generics: vec![],
                derives: vec![],
                variants: vec![
                    types::Variant {
                        name: "ok".into(),
                        fields: vec![],
                        at: At::default(),
                    },
                    types::Variant {
                        name: "failed".into(),
                        fields: vec![("reason".into(), Ty::Text)],
                        at: At::default(),
                    },
                ],
                public: false,
                at: At::default(),
            },
        );
        assert_eq!(codes(&run(src, &p)), ["E1201", "E1208", "E1207"]);
    }

    #[test]
    fn spans_are_mapped_to_the_original() {
        let src = "stick x = _cg_check(\"hi\", {k: \"int\"}, \"x\")\n";
        let mut p = types::Program::default();
        p.bindings.insert(0, Ty::Int);
        let ast = cigscript::syntax::parse(src).unwrap();
        let d = check(&ast, &p, &|o| o + 100);
        assert_eq!(d[0].span.unwrap().start, 100 + at(src, "\"hi\""));
    }

    #[test]
    fn a_clean_typed_program() {
        let src = "pull size_of(p) {\n  snuff _cg_check(fs.size(p), {k: \"int\"}, \"result\")\n}\n\
stick m = _cg_new_Move({src: \"a.txt\", dst: \"b/a.txt\"})\n\
stick n = _cg_check(size_of(m.src), {k: \"int\"}, \"n\")\n\
roll names = _cg_check([], {k: \"list\", of: {k: \"text\"}}, \"names\")\n\
names = [\"a\", \"b\"]\n\
for s in names {\n  stick t = _cg_check(s, {k: \"text\"}, \"t\")\n}\n\
stick total = _cg_check(len(names) + 1, {k: \"int\"}, \"total\")\n\
stick f = pack(a, b) => a + b\nstick g = f(1, 2)\n";
        let mut p = types::Program::default();
        p.records.insert("Move".into(), move_rec());
        p.fns.insert(
            0,
            FnSig {
                name: "size_of".into(),
                params: vec![param("p", Some(Ty::Path))],
                ret: Some(Ty::Int),
                ..Default::default()
            },
        );
        p.bindings.insert(at(src, "stick n"), Ty::Int);
        p.bindings
            .insert(at(src, "roll names"), Ty::List(Box::new(Ty::Text)));
        p.bindings.insert(at(src, "stick t"), Ty::Text);
        p.bindings.insert(at(src, "stick total"), Ty::Int);
        assert_eq!(codes(&run(src, &p)), Vec::<&str>::new());
    }
}
