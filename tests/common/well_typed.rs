// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! Random well-typed programs (otmof-ops/cigar-script#22, order step 7;
//! otmof-ops/cig-compile#34's audit).
//!
//! Each program is a medium `.cigar` file made from a seed: records, enums
//! and `match`, interfaces with `impl`s whose methods are called on a
//! record and on a value nobody typed, typed functions that call the ones
//! before them, functions inside functions, lists of numbers and texts,
//! optionals, values that pass through an `Any` on their way to a typed
//! place, and functions as values. Every expression is made for the type
//! its place wants, so the file checks; nothing in it divides, indexes past
//! an end or reads a missing key, so it runs to its end. What it must never
//! do is stop on a type.
//!
//! Every program also has a generic record, enum and two generic functions,
//! a function that calls itself and writes no result, and now and then a
//! set, a map with keys that are numbers, a value piped into a call, a
//! built-in called by its name, and functions that write no result whose
//! value goes where a type is written.
//!
//! Any expression may be in parentheses it does not need, and any may be in a
//! text (`"n=${...}"`), where it means what it means outside.
//!
//! A function gives some of its own names (parameters, variables, loop
//! variables, what a `match` arm binds, a function inside it) the name of a
//! built-in or of one of the file's functions, and then never calls what
//! that name was outside: the program means the same, and whatever finds a
//! function by its name has to look where the name stands.

/// xorshift64*: small, and the same on every machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // A seed of 0 would stay 0.
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n.max(1)
    }

    /// True `num` times in `den`.
    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.below(den) < num
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    Int,
    Text,
    Bool,
    OptInt,
    OptText,
    ListInt,
    ListText,
    Rec(usize),
    Enum(usize),
    /// `Box<Int>`, of `record Box<T> { v: T }`.
    BoxInt,
    /// `Maybe<Int>`, of `enum Maybe<T> { Some(T), None }`.
    MaybeInt,
    /// `(Int) -> Int`.
    Fn,
}

/// What an enum's variant can hold.
const HELD: [Ty; 4] = [Ty::Int, Ty::Text, Ty::Bool, Ty::ListInt];

/// Built-ins a function's own names can take.
const BUILTINS: [&str; 9] = [
    "len", "str", "repr", "int", "float", "bool", "type_of", "range", "keys",
];

const VALUES: [Ty; 7] = [
    Ty::Int,
    Ty::Text,
    Ty::Bool,
    Ty::OptInt,
    Ty::OptText,
    Ty::ListInt,
    Ty::ListText,
];

struct Func {
    name: String,
    params: Vec<Ty>,
    ret: Ty,
    /// It writes no result: what it gives is an `Any` to the checker, used
    /// where a type is written.
    untyped: bool,
}

/// A method of an interface, with the records that have an `impl` of it.
struct Method {
    name: String,
    params: Vec<Ty>,
    ret: Ty,
    on: Vec<usize>,
}

#[derive(Clone)]
struct Var {
    name: String,
    ty: Ty,
    /// A `roll`: it can be assigned, and a list in it added to.
    roll: bool,
}

struct Gen {
    rng: Rng,
    out: String,
    /// Each record's fields.
    recs: Vec<Vec<(String, Ty)>>,
    /// Each enum's variants: the name, and what it holds if anything.
    enums: Vec<Vec<(String, Option<Ty>)>>,
    methods: Vec<Method>,
    /// How many of the methods the place being written may call: a method's
    /// body calls the ones before it.
    mupto: usize,
    funcs: Vec<Func>,
    /// How many functions the file will have.
    count: usize,
    /// The names of built-ins and of the file's functions that the function
    /// being written gives to names of its own: its body calls none of them.
    shadows: Vec<String>,
    /// Those not given yet.
    spare: Vec<String>,
    /// What the family of functions that may give nothing gives when it
    /// gives something (`q0a` to `q0d`), in the programs that have one.
    maybe: Option<Ty>,
    names: usize,
}

impl Gen {
    /// A new name: now and then one the function took from outside.
    fn fresh(&mut self, stem: &str) -> String {
        if !self.spare.is_empty() && self.rng.chance(1, 3) {
            let i = self.rng.below(self.spare.len());
            return self.spare.swap_remove(i);
        }
        self.names += 1;
        format!("{stem}{}", self.names)
    }

    /// A name for a function inside a function: now and then a built-in's
    /// or another function's, so that the file has two functions of one
    /// name.
    fn fresh_fn(&mut self) -> String {
        if !self.spare.is_empty() && self.rng.chance(1, 2) {
            let i = self.rng.below(self.spare.len());
            return self.spare.swap_remove(i);
        }
        self.names += 1;
        format!("h{}", self.names)
    }

    /// The names the function being written takes from outside.
    fn take_names(&mut self) {
        self.shadows.clear();
        self.spare.clear();
        if !self.rng.chance(1, 2) {
            return;
        }
        let mut pool: Vec<String> = BUILTINS.iter().map(|s| s.to_string()).collect();
        pool.push("hide".into());
        pool.extend((0..self.count).map(|j| format!("f{j}")));
        for _ in 0..1 + self.rng.below(3) {
            let k = self.rng.below(pool.len());
            let name = pool.swap_remove(k);
            self.shadows.push(name.clone());
            self.spare.push(name);
        }
    }

    /// `hide(e)`, or `e` where the function gave the name `hide` away.
    fn hidden(&self, e: &str) -> String {
        if self.shadows.iter().any(|s| s == "hide") {
            e.to_string()
        } else {
            format!("hide({e})")
        }
    }

    fn written(&self, t: Ty) -> String {
        match t {
            Ty::Int => "Int".into(),
            Ty::Text => "Text".into(),
            Ty::Bool => "Bool".into(),
            Ty::OptInt => "Int?".into(),
            Ty::OptText => "Text?".into(),
            Ty::ListInt => "List<Int>".into(),
            Ty::ListText => "List<Text>".into(),
            Ty::Rec(k) => format!("R{k}"),
            Ty::BoxInt => "Box<Int>".into(),
            Ty::MaybeInt => "Maybe<Int>".into(),
            Ty::Enum(k) => format!("E{k}"),
            Ty::Fn => "(Int) -> Int".into(),
        }
    }

    fn any_ty(&mut self) -> Ty {
        let n = VALUES.len() + self.recs.len() + self.enums.len();
        let i = self.rng.below(n + 2);
        if i == n {
            Ty::BoxInt
        } else if i == n + 1 {
            Ty::MaybeInt
        } else if i < VALUES.len() {
            VALUES[i]
        } else if i < VALUES.len() + self.recs.len() {
            Ty::Rec(i - VALUES.len())
        } else {
            Ty::Enum(i - VALUES.len() - self.recs.len())
        }
    }

    fn vars<'a>(&self, scope: &'a [Var], t: Ty) -> Vec<&'a Var> {
        scope.iter().filter(|v| v.ty == t).collect()
    }

    /// A function made so far that gives a `t`, called with arguments made
    /// for its parameters.
    fn call(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> Option<String> {
        let fits = self.callable(t, upto, false);
        if fits.is_empty() {
            return None;
        }
        let i = fits[self.rng.below(fits.len())];
        let (name, params) = (self.funcs[i].name.clone(), self.funcs[i].params.clone());
        let args: Vec<String> = params
            .iter()
            .map(|p| self.expr(*p, depth.saturating_sub(1), scope, upto))
            .collect();
        Some(format!("{name}({})", args.join(", ")))
    }

    /// A value piped into a function that gives a `t`: the checker follows
    /// neither the value nor how many arguments there are, so the pipe is
    /// an `Any`, for a place where the type is written.
    fn piped(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> Option<String> {
        let fits: Vec<usize> = self
            .callable(t, upto, false)
            .into_iter()
            .filter(|i| !self.funcs[*i].params.is_empty())
            .collect();
        if fits.is_empty() {
            return None;
        }
        let i = fits[self.rng.below(fits.len())];
        let (name, params) = (self.funcs[i].name.clone(), self.funcs[i].params.clone());
        let mut args: Vec<String> = params
            .iter()
            .map(|p| self.expr(*p, depth.saturating_sub(1), scope, upto))
            .collect();
        let first = args.remove(0);
        Some(format!("{first} >> {name}({})", args.join(", ")))
    }

    /// The functions written so far that give a `t` and that the function
    /// being written has not given its name to something else: the ones
    /// with a written result, or the ones without.
    fn callable(&self, t: Ty, upto: usize, untyped: bool) -> Vec<usize> {
        (0..upto.min(self.funcs.len()))
            .filter(|i| {
                let f = &self.funcs[*i];
                f.ret == t && f.untyped == untyped && !self.shadows.contains(&f.name)
            })
            .collect()
    }

    /// A call of a function that writes no result and gives a `t`: an `Any`
    /// to the checker, for a place where the type is written.
    fn untyped_call(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> Option<String> {
        if t == Ty::BoxInt && self.rng.chance(1, 2) {
            return Some(format!("grow({})", self.rng.below(4)));
        }
        let fits = self.callable(t, upto, true);
        if fits.is_empty() {
            return None;
        }
        let i = fits[self.rng.below(fits.len())];
        let (name, params) = (self.funcs[i].name.clone(), self.funcs[i].params.clone());
        let args: Vec<String> = params
            .iter()
            .map(|p| self.expr(*p, depth.saturating_sub(1), scope, upto))
            .collect();
        Some(format!("{name}({})", args.join(", ")))
    }

    /// Is the built-in `name` still cig's in the function being written?
    fn cigs(&self, name: &str) -> bool {
        !self.shadows.iter().any(|s| s == name)
    }

    /// The records in scope with a method that gives a `t`: each name with
    /// the method's place in the list.
    fn receivers(&self, t: Option<Ty>, scope: &[Var]) -> Vec<(String, usize)> {
        let mut found = Vec::new();
        for v in scope {
            let Ty::Rec(k) = v.ty else { continue };
            for (j, m) in self.methods.iter().enumerate().take(self.mupto) {
                if m.on.contains(&k) && t.is_none_or(|t| m.ret == t) {
                    found.push((v.name.clone(), j));
                }
            }
        }
        found
    }

    /// The arguments of a call of method `j`: now and then one that passed
    /// through an `Any`.
    fn method_args(&mut self, j: usize, depth: usize, scope: &[Var], upto: usize) -> String {
        let params = self.methods[j].params.clone();
        let args: Vec<String> = params
            .iter()
            .map(|p| {
                let e = self.expr(*p, depth.saturating_sub(1), scope, upto);
                if self.rng.chance(1, 6) {
                    self.hidden(&e)
                } else {
                    e
                }
            })
            .collect();
        args.join(", ")
    }

    /// A method that gives a `t`, called on a record in scope.
    fn method_call(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> Option<String> {
        let found = self.receivers(Some(t), scope);
        if found.is_empty() {
            return None;
        }
        let (v, j) = found[self.rng.below(found.len())].clone();
        let args = self.method_args(j, depth, scope, upto);
        Some(format!("{v}.{}({args})", self.methods[j].name))
    }

    fn literal(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> String {
        match t {
            Ty::Int => self.rng.below(10).to_string(),
            Ty::Text => format!("\"{}\"", ["a", "bc", "def", "g h", ""][self.rng.below(5)]),
            Ty::Bool => ["true", "false"][self.rng.below(2)].into(),
            Ty::OptInt => {
                if self.rng.chance(1, 3) {
                    "null".into()
                } else {
                    self.rng.below(10).to_string()
                }
            }
            Ty::OptText => {
                if self.rng.chance(1, 3) {
                    "null".into()
                } else {
                    "\"opt\"".into()
                }
            }
            Ty::ListInt | Ty::ListText => {
                let of = if t == Ty::ListInt { Ty::Int } else { Ty::Text };
                let n = 1 + self.rng.below(3);
                let items: Vec<String> = (0..n)
                    .map(|_| self.expr(of, depth.saturating_sub(1), scope, upto))
                    .collect();
                format!("[{}]", items.join(", "))
            }
            Ty::Rec(k) => {
                let fields = self.recs[k].clone();
                let items: Vec<String> = fields
                    .iter()
                    .map(|(f, ft)| {
                        // Now and then what a function with no written
                        // result gives goes straight into the field.
                        // (Only above the leaves: the call's own arguments
                        // are made one level further down.)
                        let given = if depth > 0 && self.rng.chance(1, 5) {
                            self.untyped_call(*ft, depth - 1, scope, upto)
                        } else {
                            None
                        };
                        let e = given.unwrap_or_else(|| {
                            self.expr(*ft, depth.saturating_sub(1), scope, upto)
                        });
                        format!("{f}: {e}")
                    })
                    .collect();
                format!("R{k} {{ {} }}", items.join(", "))
            }
            Ty::Enum(k) => {
                let variants = self.enums[k].clone();
                let (name, held) = &variants[self.rng.below(variants.len())];
                match held {
                    Some(h) => format!(
                        "E{k}.{name}({})",
                        self.expr(*h, depth.saturating_sub(1), scope, upto)
                    ),
                    None => format!("E{k}.{name}"),
                }
            }
            Ty::BoxInt => format!(
                "Box {{ v: {} }}",
                self.expr(Ty::Int, depth.saturating_sub(1), scope, upto)
            ),
            Ty::MaybeInt => {
                if self.rng.chance(1, 3) {
                    "Maybe.None".into()
                } else {
                    format!(
                        "Maybe.Some({})",
                        self.expr(Ty::Int, depth.saturating_sub(1), scope, upto)
                    )
                }
            }
            Ty::Fn => {
                let n = self.rng.below(5);
                format!("pack(v: Int) => v + {n}")
            }
        }
    }

    /// An expression of exactly the type `t`, now and then in parentheses it
    /// does not need. `upto` is how many of the functions it may call: the ones
    /// written before the place it is in.
    fn expr(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> String {
        let e = self.plain_expr(t, depth, scope, upto);
        match self.rng.below(12) {
            0 => format!("({e})"),
            1 if depth > 1 => format!("(( {e} ))"),
            _ => e,
        }
    }

    fn plain_expr(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> String {
        let names: Vec<String> = self.vars(scope, t).iter().map(|v| v.name.clone()).collect();
        if depth == 0 {
            return if !names.is_empty() && self.rng.chance(2, 3) {
                names[self.rng.below(names.len())].clone()
            } else {
                self.literal(t, 0, scope, upto)
            };
        }
        let d = depth - 1;
        let pick = self.rng.below(9);
        if pick < 2 && !names.is_empty() {
            return names[self.rng.below(names.len())].clone();
        }
        if pick == 2 {
            if let Some(c) = self.call(t, depth, scope, upto) {
                return c;
            }
        }
        if pick == 3 {
            if let Some(c) = self.method_call(t, depth, scope, upto) {
                return c;
            }
        }
        match t {
            Ty::Int => match self.rng.below(12) {
                8 => format!("same({})", self.expr(Ty::Int, d, scope, upto)),
                9 => format!(
                    "first_of({}, {})",
                    self.expr(Ty::ListInt, d, scope, upto),
                    self.expr(Ty::Int, d, scope, upto)
                ),
                10 if self.cigs("len") => {
                    format!("len({})", self.expr(Ty::ListInt, d, scope, upto))
                }
                11 => match self.vars(scope, Ty::BoxInt).first().map(|v| v.name.clone()) {
                    Some(b) => format!("{b}.v"),
                    None => self.literal(t, d, scope, upto),
                },
                0 => format!(
                    "({} + {})",
                    self.expr(Ty::Int, d, scope, upto),
                    self.expr(Ty::Int, d, scope, upto)
                ),
                1 => format!(
                    "({} - {})",
                    self.expr(Ty::Int, d, scope, upto),
                    self.expr(Ty::Int, d, scope, upto)
                ),
                2 => format!("({} * 2)", self.expr(Ty::Int, d, scope, upto)),
                3 => format!("{}.len()", self.expr(Ty::ListInt, d, scope, upto)),
                4 => format!("{}.len()", self.atom(Ty::Text, scope)),
                5 => format!(
                    "({} ?? {})",
                    self.expr(Ty::OptInt, d, scope, upto),
                    self.rng.below(9)
                ),
                6 => self
                    .field(Ty::Int, scope)
                    .unwrap_or_else(|| self.literal(t, d, scope, upto)),
                _ => match self.vars(scope, Ty::Fn).first().map(|v| v.name.clone()) {
                    Some(f) => format!("{f}({})", self.expr(Ty::Int, d, scope, upto)),
                    None => self.literal(t, d, scope, upto),
                },
            },
            Ty::Text => match self.rng.below(7) {
                5 => format!("same({})", self.expr(Ty::Text, d, scope, upto)),
                6 if self.cigs("str") => format!("str({})", self.expr(Ty::Int, d, scope, upto)),
                0 => format!(
                    "({} + {})",
                    self.expr(Ty::Text, d, scope, upto),
                    self.expr(Ty::Text, d, scope, upto)
                ),
                1 => format!("{}.upper()", self.atom(Ty::Text, scope)),
                2 => format!("({} ?? \"none\")", self.expr(Ty::OptText, d, scope, upto)),
                3 => {
                    // Any expression goes inside a text, a text in it too.
                    let held = [Ty::Int, Ty::Text, Ty::Bool, Ty::OptInt][self.rng.below(4)];
                    let inside = self.expr(held, d, scope, upto);
                    format!("\"n=${{{inside}}}\"")
                }
                _ => self
                    .field(Ty::Text, scope)
                    .unwrap_or_else(|| self.literal(t, d, scope, upto)),
            },
            Ty::Bool => match self.rng.below(5) {
                0 => format!(
                    "({} < {})",
                    self.expr(Ty::Int, d, scope, upto),
                    self.expr(Ty::Int, d, scope, upto)
                ),
                1 => format!(
                    "({} == {})",
                    self.expr(Ty::Int, d, scope, upto),
                    self.expr(Ty::Int, d, scope, upto)
                ),
                2 => format!("({} == \"a\")", self.expr(Ty::Text, d, scope, upto)),
                3 => format!(
                    "({} and {})",
                    self.expr(Ty::Bool, d, scope, upto),
                    self.expr(Ty::Bool, d, scope, upto)
                ),
                _ => self.literal(t, d, scope, upto),
            },
            Ty::OptInt => match self.rng.below(3) {
                0 => self.expr(Ty::Int, d, scope, upto),
                1 => format!("{}.first()", self.expr(Ty::ListInt, d, scope, upto)),
                _ => self.literal(t, d, scope, upto),
            },
            Ty::OptText => match self.rng.below(3) {
                0 => self.expr(Ty::Text, d, scope, upto),
                1 => format!("{}.first()", self.expr(Ty::ListText, d, scope, upto)),
                _ => self.literal(t, d, scope, upto),
            },
            Ty::ListInt => match self.rng.below(5) {
                0 => format!("{}.copy()", self.atom(Ty::ListInt, scope)),
                1 => format!(
                    "{}.map(pack(v) => v + {})",
                    self.atom(Ty::ListInt, scope),
                    self.rng.below(4)
                ),
                2 => format!(
                    "{}.filter(pack(v) => v > {})",
                    self.atom(Ty::ListInt, scope),
                    self.rng.below(4)
                ),
                3 => match self.vars(scope, Ty::Fn).first().map(|v| v.name.clone()) {
                    Some(f) => format!("{}.map({f})", self.atom(Ty::ListInt, scope)),
                    None => self.literal(t, d, scope, upto),
                },
                _ => self.literal(t, d, scope, upto),
            },
            Ty::ListText => match self.rng.below(3) {
                0 => format!("{}.copy()", self.atom(Ty::ListText, scope)),
                1 => format!(
                    "{}.map(pack(v) => v + \"!\")",
                    self.atom(Ty::ListText, scope)
                ),
                _ => self.literal(t, d, scope, upto),
            },
            Ty::Rec(_) | Ty::Enum(_) | Ty::BoxInt | Ty::MaybeInt | Ty::Fn => {
                self.literal(t, d, scope, upto)
            }
        }
    }

    /// A name of the type, or a literal: something a method can be called on.
    fn atom(&mut self, t: Ty, scope: &[Var]) -> String {
        let names: Vec<String> = self.vars(scope, t).iter().map(|v| v.name.clone()).collect();
        if names.is_empty() {
            self.literal(t, 0, scope, 0)
        } else {
            names[self.rng.below(names.len())].clone()
        }
    }

    /// `r.f`, for a record in scope with a field of the type.
    fn field(&mut self, t: Ty, scope: &[Var]) -> Option<String> {
        let mut found = Vec::new();
        for v in scope {
            if let Ty::Rec(k) = v.ty {
                for (f, ft) in &self.recs[k] {
                    if *ft == t {
                        found.push(format!("{}.{f}", v.name));
                    }
                }
            }
        }
        if found.is_empty() {
            None
        } else {
            Some(found[self.rng.below(found.len())].clone())
        }
    }

    fn line(&mut self, pad: usize, text: &str) {
        for _ in 0..pad {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// One statement, at `pad`. What it declares is added to `scope`.
    fn stmt(&mut self, pad: usize, scope: &mut Vec<Var>, upto: usize, nest: usize) {
        let t = self.any_ty();
        match self.rng.below(25) {
            // A typed name, a name with no type, a name whose value came
            // through an `Any`.
            0 | 1 => {
                let n = self.fresh("v");
                let e = self.expr(t, 2, scope, upto);
                let ty = self.written(t);
                self.line(pad, &format!("stick {n}: {ty} = {e}"));
                scope.push(Var {
                    name: n,
                    ty: t,
                    roll: false,
                });
            }
            2 => {
                // Inferred: only where the value's own type is the one meant.
                let t = [Ty::Int, Ty::Text, Ty::Bool][self.rng.below(3)];
                let n = self.fresh("v");
                let e = self.expr(t, 2, scope, upto);
                self.line(pad, &format!("stick {n} = {e}"));
                scope.push(Var {
                    name: n,
                    ty: t,
                    roll: false,
                });
            }
            3 => {
                let n = self.fresh("v");
                let e = self.expr(t, 2, scope, upto);
                let ty = self.written(t);
                let e = self.hidden(&e);
                self.line(pad, &format!("stick {n}: {ty} = {e}"));
                scope.push(Var {
                    name: n,
                    ty: t,
                    roll: false,
                });
            }
            4 => {
                let (a, n) = (self.fresh("a"), self.fresh("v"));
                let e = self.expr(t, 1, scope, upto);
                let ty = self.written(t);
                self.line(pad, &format!("stick {a}: Any = {e}"));
                self.line(pad, &format!("stick {n}: {ty} = {a}"));
                scope.push(Var {
                    name: n,
                    ty: t,
                    roll: false,
                });
            }
            // A `roll`, set again.
            5 => {
                let t = [Ty::Int, Ty::Text, Ty::ListInt, Ty::ListText][self.rng.below(4)];
                let n = self.fresh("r");
                let e = match t {
                    // A list that will be added to is the `roll`'s own: a
                    // `roll` of a `stick`'s list could not be (E1215).
                    Ty::ListInt | Ty::ListText => format!("{}.copy()", self.atom(t, scope)),
                    _ => self.expr(t, 1, scope, upto),
                };
                let ty = self.written(t);
                self.line(pad, &format!("roll {n}: {ty} = {e}"));
                scope.push(Var {
                    name: n,
                    ty: t,
                    roll: true,
                });
            }
            6 => {
                let rolls: Vec<Var> = scope.iter().filter(|v| v.roll).cloned().collect();
                if rolls.is_empty() {
                    return self.stmt(pad, scope, upto, nest);
                }
                let v = rolls[self.rng.below(rolls.len())].clone();
                match v.ty {
                    Ty::Int | Ty::Text => {
                        let e = self.expr(v.ty, 2, scope, upto);
                        let op = if self.rng.chance(1, 2) { "=" } else { "+=" };
                        self.line(pad, &format!("{} {op} {e}", v.name));
                    }
                    _ => {
                        let of = if v.ty == Ty::ListInt {
                            Ty::Int
                        } else {
                            Ty::Text
                        };
                        let e = self.expr(of, 1, scope, upto);
                        // Now and then a value the checker cannot see goes
                        // in: such a program keeps every check.
                        if self.rng.chance(1, 8) {
                            let e = self.hidden(&e);
                            self.line(pad, &format!("{}.push({e})", v.name));
                        } else {
                            self.line(pad, &format!("{}.push({e})", v.name));
                        }
                    }
                }
            }
            // A loop over a list, adding up.
            7 if nest < 2 => {
                let acc = self.fresh("r");
                self.line(pad, &format!("roll {acc}: Int = 0"));
                let xs = self.atom(Ty::ListInt, scope);
                let x = self.fresh("x");
                self.line(pad, &format!("for {x} in {xs} {{"));
                let mut inner = scope.clone();
                inner.push(Var {
                    name: x.clone(),
                    ty: Ty::Int,
                    roll: false,
                });
                inner.push(Var {
                    name: acc.clone(),
                    ty: Ty::Int,
                    roll: true,
                });
                self.line(pad + 1, &format!("{acc} += {x}"));
                if self.rng.chance(1, 2) {
                    self.stmt(pad + 1, &mut inner, upto, nest + 1);
                }
                self.line(pad, "}");
                scope.push(Var {
                    name: acc,
                    ty: Ty::Int,
                    roll: true,
                });
            }
            // A branch.
            8 if nest < 2 => {
                let c = self.expr(Ty::Bool, 2, scope, upto);
                self.line(pad, &format!("if {c} {{"));
                let mut inner = scope.clone();
                self.stmt(pad + 1, &mut inner, upto, nest + 1);
                if self.rng.chance(1, 2) {
                    self.line(pad, "} else {");
                    let mut other = scope.clone();
                    self.stmt(pad + 1, &mut other, upto, nest + 1);
                }
                self.line(pad, "}");
            }
            // An optional, used where it is known not to be null.
            9 => {
                let o = self.fresh("o");
                let e = self.expr(Ty::OptInt, 2, scope, upto);
                self.line(pad, &format!("stick {o}: Int? = {e}"));
                self.line(pad, &format!("if {o} != null {{"));
                self.line(pad + 1, &format!("exhale {o} + 1"));
                self.line(pad, "}");
                scope.push(Var {
                    name: o,
                    ty: Ty::OptInt,
                    roll: false,
                });
            }
            // A function as a value: typed, with no type, and through `Any`.
            10 => {
                let unary: Vec<String> = self.funcs[..upto.min(self.funcs.len())]
                    .iter()
                    .filter(|f| f.params == [Ty::Int] && f.ret == Ty::Int && !f.untyped)
                    .filter(|f| !self.shadows.contains(&f.name))
                    .map(|f| f.name.clone())
                    .collect();
                let from = if unary.is_empty() || self.rng.chance(1, 4) {
                    self.literal(Ty::Fn, 0, scope, upto)
                } else {
                    unary[self.rng.below(unary.len())].clone()
                };
                let g = self.fresh("g");
                match self.rng.below(3) {
                    0 => {
                        self.line(pad, &format!("stick {g}: (Int) -> Int = {from}"));
                        scope.push(Var {
                            name: g,
                            ty: Ty::Fn,
                            roll: false,
                        });
                    }
                    1 => {
                        self.line(pad, &format!("stick {g} = {from}"));
                        scope.push(Var {
                            name: g,
                            ty: Ty::Fn,
                            roll: false,
                        });
                    }
                    _ => {
                        let n = self.fresh("v");
                        let e = self.expr(Ty::Int, 1, scope, upto);
                        self.line(pad, &format!("stick {g}: Any = {from}"));
                        self.line(pad, &format!("stick {n}: Int = {g}({e})"));
                        scope.push(Var {
                            name: n,
                            ty: Ty::Int,
                            roll: false,
                        });
                    }
                }
            }
            // An enum taken apart: each arm is a block of its own, and
            // what a variant holds has a name there.
            11 | 12 if nest < 2 && !self.enums.is_empty() => {
                let k = self.rng.below(self.enums.len());
                let e = self.atom(Ty::Enum(k), scope);
                self.line(pad, &format!("match {e} {{"));
                for (name, held) in self.enums[k].clone() {
                    let mut inner = scope.clone();
                    match held {
                        Some(h) => {
                            let x = self.fresh("x");
                            self.line(pad + 1, &format!("{name}({x}) => {{"));
                            inner.push(Var {
                                name: x,
                                ty: h,
                                roll: false,
                            });
                        }
                        None => self.line(pad + 1, &format!("{name} => {{")),
                    }
                    self.stmt(pad + 2, &mut inner, upto, nest + 1);
                    self.line(pad + 1, "}");
                }
                self.line(pad, "}");
            }
            // A function inside the one being written: called by its name,
            // and a value like any other.
            13 => {
                let h = self.fresh_fn();
                let ints: Vec<String> = scope
                    .iter()
                    .filter(|v| v.ty == Ty::Int && !v.roll)
                    .map(|v| v.name.clone())
                    .collect();
                let with = if ints.is_empty() || self.rng.chance(1, 2) {
                    self.rng.below(5).to_string()
                } else {
                    ints[self.rng.below(ints.len())].clone()
                };
                // Its parameter is a name of its own, whatever the function
                // around it calls its names.
                self.names += 1;
                let a = format!("n{}", self.names);
                self.line(
                    pad,
                    &format!("pull {h}({a}: Int) -> Int {{ snuff {a} + {with} }}"),
                );
                scope.push(Var {
                    name: h,
                    ty: Ty::Fn,
                    roll: false,
                });
            }
            // A method picked by the value when the program runs: the
            // receiver went through an `Any`, and so does what comes back.
            14 => {
                let found = self.receivers(None, scope);
                if found.is_empty() || self.shadows.iter().any(|s| s == "hide") {
                    return self.stmt(pad, scope, upto, nest);
                }
                let (v, j) = found[self.rng.below(found.len())].clone();
                let args = self.method_args(j, 2, scope, upto);
                let (m, ret) = (self.methods[j].name.clone(), self.methods[j].ret);
                let n = self.fresh("v");
                let ty = self.written(ret);
                self.line(pad, &format!("stick {n}: {ty} = hide({v}).{m}({args})"));
                scope.push(Var {
                    name: n,
                    ty: ret,
                    roll: false,
                });
            }
            // A generic enum taken apart: the name an arm gives has the
            // type the value's own type says.
            15 if nest < 2 => {
                let m = match self
                    .vars(scope, Ty::MaybeInt)
                    .first()
                    .map(|v| v.name.clone())
                {
                    Some(m) => m,
                    None => {
                        let m = self.fresh("v");
                        let e = self.literal(Ty::MaybeInt, 1, scope, upto);
                        self.line(pad, &format!("stick {m}: Maybe<Int> = {e}"));
                        scope.push(Var {
                            name: m.clone(),
                            ty: Ty::MaybeInt,
                            roll: false,
                        });
                        m
                    }
                };
                let x = self.fresh("x");
                self.line(pad, &format!("match {m} {{"));
                self.line(pad + 1, &format!("Some({x}) => {{"));
                let mut inner = scope.clone();
                inner.push(Var {
                    name: x.clone(),
                    ty: Ty::Int,
                    roll: false,
                });
                self.line(pad + 2, &format!("exhale {x} + 1"));
                self.stmt(pad + 2, &mut inner, upto, nest + 1);
                self.line(pad + 1, "}");
                self.line(pad + 1, "None => {");
                let mut other = scope.clone();
                self.stmt(pad + 2, &mut other, upto, nest + 1);
                self.line(pad + 1, "}");
                self.line(pad, "}");
            }
            // A set: what a loop reads out of it is checked where it meets
            // a type.
            16 if nest < 2 => {
                let (s, x, k, b) = (
                    self.fresh("r"),
                    self.fresh("x"),
                    self.fresh("v"),
                    self.fresh("v"),
                );
                let xs = self.expr(Ty::ListInt, 1, scope, upto);
                let (a, h) = (
                    self.expr(Ty::Int, 1, scope, upto),
                    self.expr(Ty::Int, 1, scope, upto),
                );
                self.line(pad, &format!("roll {s}: Set<Int> = Set.of({xs})"));
                self.line(pad, &format!("{s}.add({a})"));
                self.line(pad, &format!("stick {b}: Bool = {s}.has({h})"));
                self.line(pad, &format!("for {x} in {s} {{"));
                self.line(pad + 1, &format!("stick {k}: Int = {x}"));
                self.line(pad + 1, &format!("exhale {k} + 1"));
                self.line(pad, "}");
                self.line(pad, &format!("exhale {s}.len()"));
                scope.push(Var {
                    name: b,
                    ty: Ty::Bool,
                    roll: false,
                });
            }
            // A map with keys that are numbers.
            17 if nest < 2 => {
                let (m, t2, k, n) = (
                    self.fresh("r"),
                    self.fresh("v"),
                    self.fresh("x"),
                    self.fresh("v"),
                );
                let (k1, v1, v2, k2) = (
                    self.expr(Ty::Int, 1, scope, upto),
                    self.expr(Ty::Text, 1, scope, upto),
                    self.expr(Ty::Text, 1, scope, upto),
                    self.expr(Ty::Int, 1, scope, upto),
                );
                self.line(pad, &format!("roll {m}: Map<Int, Text> = {{}}"));
                self.line(pad, &format!("{m}[{k1}] = {v1}"));
                let fixed = self.rng.below(9);
                self.line(pad, &format!("{m}[{fixed}] = {v2}"));
                self.line(pad, &format!("stick {t2}: Text? = {m}.get({k2})"));
                self.line(pad, &format!("for {k} in {m} {{"));
                self.line(pad + 1, &format!("stick {n}: Int = {k}"));
                self.line(pad + 1, &format!("exhale {n}, {m}[{n}]"));
                self.line(pad, "}");
                self.line(pad, &format!("exhale {m}.len()"));
                scope.push(Var {
                    name: t2,
                    ty: Ty::OptText,
                    roll: false,
                });
            }
            // What a function that writes no result gives, into a typed
            // name.
            20 => match self.piped(t, 2, scope, upto) {
                Some(piped) => {
                    let n = self.fresh("v");
                    let ty = self.written(t);
                    self.line(pad, &format!("stick {n}: {ty} = {piped}"));
                    scope.push(Var {
                        name: n,
                        ty: t,
                        roll: false,
                    });
                }
                None => self.stmt(pad, scope, upto, nest),
            },
            // What a function that may give nothing gives: into a name
            // that says so, or met by the bare type inside a `try`, where a
            // null stops at the type and the `ashtray` takes it.
            21 | 22 if self.maybe.is_some() => {
                let of = self.maybe.unwrap_or(Ty::Int);
                let (ty, opt) = if of == Ty::Int {
                    ("Int", Ty::OptInt)
                } else {
                    ("Text", Ty::OptText)
                };
                let which = ["a", "b", "c", "d"][self.rng.below(4)];
                let n = self.expr(Ty::Int, 1, scope, upto);
                if self.rng.chance(1, 2) {
                    let v = self.fresh("o");
                    self.line(pad, &format!("stick {v}: {ty}? = q0{which}({n})"));
                    scope.push(Var {
                        name: v,
                        ty: opt,
                        roll: false,
                    });
                } else {
                    let (k, e) = (self.fresh("v"), self.fresh("x"));
                    self.line(pad, "try {");
                    self.line(pad + 1, &format!("stick {k}: {ty} = q0{which}({n})"));
                    self.line(pad + 1, &format!("exhale {k}"));
                    self.line(pad, &format!("}} ashtray {e} {{"));
                    self.line(pad + 1, "exhale \"nothing came\"");
                    self.line(pad, "}");
                }
            }
            18 | 19 => match self.untyped_call(t, 2, scope, upto) {
                Some(call) => {
                    let n = self.fresh("v");
                    let ty = self.written(t);
                    self.line(pad, &format!("stick {n}: {ty} = {call}"));
                    scope.push(Var {
                        name: n,
                        ty: t,
                        roll: false,
                    });
                }
                None => self.stmt(pad, scope, upto, nest),
            },
            _ => {
                let e = self.expr(t, 2, scope, upto);
                // A function value has no fixed way of being shown.
                if t != Ty::Fn {
                    self.line(pad, &format!("exhale {e}"));
                }
            }
        }
    }

    /// An interface with one method, and an `impl` of it for some of the
    /// records. A method's body reads `self` and calls the methods before it.
    fn interface(&mut self, j: usize) {
        let n = self.rng.below(3);
        let params: Vec<Ty> = (0..n).map(|_| self.any_ty()).collect();
        let ret = self.any_ty();
        let name = format!("m{j}");
        let mut head = vec!["self".to_string()];
        head.extend(
            params
                .iter()
                .enumerate()
                .map(|(k, t)| format!("a{k}: {}", self.written(*t))),
        );
        let (head, ret_ty) = (head.join(", "), self.written(ret));
        self.line(
            0,
            &format!("interface I{j} {{ pull {name}({head}) -> {ret_ty} }}"),
        );
        let first = self.rng.below(self.recs.len());
        let on: Vec<usize> = (0..self.recs.len())
            .filter(|k| *k == first || self.rng.chance(1, 2))
            .collect();
        self.mupto = j;
        for k in &on {
            self.line(0, &format!("impl I{j} for R{k} {{"));
            self.line(1, &format!("pull {name}({head}) -> {ret_ty} {{"));
            let mut scope = vec![Var {
                name: "self".into(),
                ty: Ty::Rec(*k),
                roll: false,
            }];
            scope.extend(params.iter().enumerate().map(|(i, t)| Var {
                name: format!("a{i}"),
                ty: *t,
                roll: false,
            }));
            if self.rng.chance(1, 3) {
                let c = self.expr(Ty::Bool, 1, &scope, 0);
                let e = self.expr(ret, 1, &scope, 0);
                self.line(2, &format!("if {c} {{ snuff {e} }}"));
            }
            let e = self.expr(ret, 2, &scope, 0);
            self.line(2, &format!("snuff {e}"));
            self.line(1, "}");
            self.line(0, "}");
        }
        self.methods.push(Method {
            name,
            params,
            ret,
            on,
        });
        self.mupto = self.methods.len();
    }

    fn function(&mut self, i: usize) {
        let n = self.rng.below(4);
        let mut params: Vec<Ty> = (0..n).map(|_| self.any_ty()).collect();
        let mut ret = self.any_ty();
        // A few are `(Int) -> Int`, for the function values.
        if i % 3 == 0 {
            params = vec![Ty::Int];
            ret = Ty::Int;
        }
        let name = format!("f{i}");
        self.take_names();
        let named: Vec<String> = (0..params.len())
            .map(|k| {
                if !self.spare.is_empty() && self.rng.chance(1, 4) {
                    let at = self.rng.below(self.spare.len());
                    self.spare.swap_remove(at)
                } else {
                    format!("p{k}")
                }
            })
            .collect();
        let head: Vec<String> = params
            .iter()
            .zip(&named)
            .map(|(t, n)| format!("{n}: {}", self.written(*t)))
            .collect();
        let ret_ty = self.written(ret);
        // One in three writes no result: every way out of it still gives
        // the same type, and the checker has to find that or check.
        let untyped = i % 3 != 0 && self.rng.chance(1, 3);
        if untyped {
            self.line(0, &format!("pull {name}({}) {{", head.join(", ")));
        } else {
            self.line(
                0,
                &format!("pull {name}({}) -> {ret_ty} {{", head.join(", ")),
            );
        }
        let mut scope: Vec<Var> = params
            .iter()
            .zip(&named)
            .map(|(t, n)| Var {
                name: n.clone(),
                ty: *t,
                roll: false,
            })
            .collect();
        for _ in 0..self.rng.below(4) {
            self.stmt(1, &mut scope, i, 0);
        }
        if self.rng.chance(1, 3) {
            let c = self.expr(Ty::Bool, 1, &scope, i);
            let e = self.expr(ret, 1, &scope, i);
            self.line(1, &format!("if {c} {{ snuff {e} }}"));
        }
        let e = self.expr(ret, 2, &scope, i);
        self.line(1, &format!("snuff {e}"));
        self.line(0, "}");
        self.shadows.clear();
        self.spare.clear();
        self.funcs.push(Func {
            name,
            params,
            ret,
            untyped,
        });
    }
}

/// The program of a seed.
pub fn program(seed: u64) -> String {
    let mut g = Gen {
        rng: Rng::new(seed),
        out: String::new(),
        recs: Vec::new(),
        enums: Vec::new(),
        methods: Vec::new(),
        mupto: 0,
        funcs: Vec::new(),
        count: 0,
        shadows: Vec::new(),
        spare: Vec::new(),
        maybe: None,
        names: 0,
    };
    g.line(0, "strength medium");
    g.line(0, "pull hide(v: Any) -> Any { snuff v }");
    // Generic declarations every program has, and a function that calls
    // itself and writes no result.
    g.line(0, "record Box<T> { v: T }");
    g.line(0, "enum Maybe<T> { Some(T), None }");
    g.line(0, "pull same<T>(x: T) -> T { snuff x }");
    g.line(0, "pull first_of<T>(xs: List<T>, d: T) -> T {");
    g.line(1, "for x in xs { snuff x }");
    g.line(1, "snuff d");
    g.line(0, "}");
    g.line(0, "pull grow(n: Int) {");
    g.line(1, "if n < 1 { snuff Box { v: 0 } }");
    g.line(1, "stick rest: Box<Int> = grow(n - 1)");
    g.line(1, "snuff Box { v: rest.v + 1 }");
    g.line(0, "}");
    // Two programs in three have a family of functions that write no result
    // and may give nothing: one whose body can fall off its end, one that
    // hands that on, one that hands it on beside a way out of its own, and
    // one whose way out is an optional itself.
    if g.rng.chance(2, 3) {
        let of = [Ty::Int, Ty::Text][g.rng.below(2)];
        let (ty, value) = if of == Ty::Int {
            ("Int", (1 + g.rng.below(8)).to_string())
        } else {
            ("Text", "\"kept\"".to_string())
        };
        g.line(0, "pull q0a(n: Int) {");
        match g.rng.below(4) {
            0 => g.line(1, &format!("if n > 0 {{ snuff {value} }}")),
            1 => {
                g.line(1, "for x in [1, 2] {");
                g.line(2, &format!("if x < n {{ snuff {value} }}"));
                g.line(1, "}");
            }
            2 => {
                g.line(1, "match n {");
                g.line(2, "0 => { exhale \"none\" }");
                g.line(2, &format!("_ => {{ snuff {value} }}"));
                g.line(1, "}");
            }
            _ => {
                g.line(1, "try {");
                g.line(2, "if n < 1 { cough \"no\" }");
                g.line(2, &format!("snuff {value}"));
                g.line(1, "} ashtray e { }");
            }
        }
        g.line(0, "}");
        g.line(0, "pull q0b(n: Int) { snuff q0a(n) }");
        g.line(0, "pull q0c(n: Int) {");
        g.line(1, &format!("if n > 5 {{ snuff {value} }}"));
        g.line(1, "snuff q0b(n - 1)");
        g.line(0, "}");
        g.line(0, "pull q0d(n: Int) {");
        g.line(1, &format!("stick o: {ty}? = q0c(n)"));
        g.line(1, "snuff o");
        g.line(0, "}");
        g.maybe = Some(of);
    }
    for k in 0..g.rng.below(3) {
        let n = 1 + g.rng.below(3);
        let fields: Vec<(String, Ty)> = (0..n)
            .map(|i| (format!("f{i}"), VALUES[g.rng.below(VALUES.len())]))
            .collect();
        let shown: Vec<String> = fields
            .iter()
            .map(|(f, t)| format!("{f}: {}", g.written(*t)))
            .collect();
        g.line(0, &format!("record R{k} {{ {} }}", shown.join(", ")));
        g.recs.push(fields);
    }
    for k in 0..g.rng.below(3) {
        let n = 2 + g.rng.below(2);
        let variants: Vec<(String, Option<Ty>)> = (0..n)
            .map(|i| {
                let held = g.rng.chance(1, 2).then(|| HELD[g.rng.below(HELD.len())]);
                (format!("u{k}{}", ["a", "b", "c"][i]), held)
            })
            .collect();
        let shown: Vec<String> = variants
            .iter()
            .map(|(v, held)| match held {
                Some(h) => format!("{v}({})", g.written(*h)),
                None => v.clone(),
            })
            .collect();
        g.line(0, &format!("enum E{k} {{ {} }}", shown.join(", ")));
        g.enums.push(variants);
    }
    if !g.recs.is_empty() {
        for j in 0..g.rng.below(3) {
            g.interface(j);
        }
    }
    let count = 3 + g.rng.below(5);
    g.count = count;
    for i in 0..count {
        g.function(i);
    }
    let mut scope = Vec::new();
    let all = g.funcs.len();
    for _ in 0..(6 + g.rng.below(10)) {
        g.stmt(0, &mut scope, all, 0);
    }
    // Every function is called at least once, and what it gives is shown.
    for i in 0..all {
        let (name, params, ret) = (
            g.funcs[i].name.clone(),
            g.funcs[i].params.clone(),
            g.funcs[i].ret,
        );
        let args: Vec<String> = params.iter().map(|p| g.expr(*p, 1, &scope, all)).collect();
        let call = format!("{name}({})", args.join(", "));
        if ret == Ty::Fn {
            g.line(0, &format!("exhale {call}(1)"));
        } else {
            g.line(0, &format!("exhale {call}"));
        }
    }
    g.out
}

/// One function with a written result, whose body is a run of nested ways
/// to end (`if`, `match`, a guarded arm, `try`, a loop, `exit`): right, or
/// with one path on which it falls off its end. The first must check; the
/// second must be refused (`E1217`), whatever shape hides the path.
pub fn body(seed: u64) -> (String, bool) {
    let mut rng = Rng::new(seed);
    let wrong = rng.chance(1, 2);
    let mut b = Body {
        rng,
        out: String::new(),
        own_exit: false,
    };
    let mut text = String::new();
    b.ending(1, 3, wrong);
    text.push_str("strength medium\nenum E { A, B(Int) }\n");
    if b.own_exit {
        // A function the file calls `exit`: it comes back.
        text.push_str("pull exit(n: Int) { exhale \"not really\" }\n");
    }
    text.push_str("pull g(n: Int, e: E, xs: List<Int>) -> Int {\n");
    text.push_str(&b.out);
    text.push_str("}\nexhale 1\n");
    (text, wrong)
}

struct Body {
    rng: Rng,
    out: String,
    own_exit: bool,
}

impl Body {
    fn line(&mut self, pad: usize, text: &str) {
        for _ in 0..pad {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// Statements at `pad` after which nothing runs: every path gives a
    /// result, or with `wrong` one path does not.
    fn ending(&mut self, pad: usize, depth: usize, wrong: bool) {
        if depth == 0 {
            return self.leaf(pad, wrong);
        }
        // Which of the two or three parts holds the wrong path, if any.
        let at = self.rng.below(3);
        let bad = |k: usize| wrong && k == at;
        match self.rng.below(7) {
            0 => self.leaf(pad, wrong),
            1 => {
                self.line(pad, "if n > 2 {");
                self.ending(pad + 1, depth - 1, bad(0));
                self.line(pad, "} else {");
                self.ending(pad + 1, depth - 1, wrong && at != 0);
                self.line(pad, "}");
            }
            2 => {
                self.line(pad, "match n {");
                self.line(pad + 1, "0 => {");
                self.ending(pad + 2, depth - 1, bad(0));
                self.line(pad + 1, "}");
                self.line(pad + 1, "_ => {");
                self.ending(pad + 2, depth - 1, wrong && at != 0);
                self.line(pad + 1, "}");
                self.line(pad, "}");
            }
            3 => {
                // An arm with a guard, taken by the arm after it where the
                // guard does not hold.
                self.line(pad, "match e {");
                self.line(pad + 1, "A => {");
                self.ending(pad + 2, depth - 1, bad(0));
                self.line(pad + 1, "}");
                self.line(pad + 1, "B(v) if v > 1 => {");
                self.ending(pad + 2, depth - 1, bad(1));
                self.line(pad + 1, "}");
                self.line(pad + 1, "B(v) => {");
                self.ending(pad + 2, depth - 1, bad(2));
                self.line(pad + 1, "}");
                self.line(pad, "}");
            }
            4 => {
                self.line(pad, "try {");
                self.ending(pad + 1, depth - 1, bad(0));
                self.line(pad, "} ashtray c {");
                self.ending(pad + 1, depth - 1, wrong && at != 0);
                self.line(pad, "}");
            }
            5 => {
                // Something in front that ends on some paths only.
                self.line(pad, "if n > 7 { snuff 7 }");
                self.line(pad, "for x in xs { if x > n { snuff x } }");
                self.ending(pad, depth - 1, wrong);
            }
            _ => {
                self.line(pad, "while true {");
                if wrong {
                    self.line(pad + 1, "if n > 3 { break }");
                }
                self.line(pad + 1, "snuff 3");
                self.line(pad, "}");
            }
        }
    }

    /// The end of a path: a result, or one of the ways to have none.
    fn leaf(&mut self, pad: usize, wrong: bool) {
        if !wrong {
            match self.rng.below(4) {
                0 => self.line(pad, "cough \"no\""),
                // cig's own `exit`, in a file that gives the name to nothing.
                1 if !self.own_exit => self.line(pad, "exit(0)"),
                _ => {
                    let v = self.rng.below(9);
                    self.line(pad, &format!("snuff {v}"));
                }
            }
            return;
        }
        match self.rng.below(6) {
            0 => self.line(pad, "if n > 1 { snuff n }"),
            1 => self.line(pad, "exhale n"),
            2 => self.line(pad, "for x in xs { snuff x }"),
            3 => {
                self.line(pad, "match e {");
                self.line(pad + 1, "A => { snuff 1 }");
                self.line(pad + 1, "B(w) => { if w > 1 { snuff w } }");
                self.line(pad, "}");
            }
            4 => {
                self.line(pad, "match e {");
                self.line(pad + 1, "A => { snuff 1 }");
                self.line(pad + 1, "B(w) if w > 1 => { exhale w }");
                self.line(pad + 1, "B(w) => { snuff 2 }");
                self.line(pad, "}");
            }
            _ => {
                self.own_exit = true;
                self.line(pad, "exit(0)");
            }
        }
    }
}
