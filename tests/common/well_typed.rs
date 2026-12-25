// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! Random well-typed programs (otmof-ops/cigar-script#22, order step 7;
//! otmof-ops/cig-compile#34's audit).
//!
//! Each program is a medium `.cigar` file made from a seed: records, typed
//! functions that call the ones before them, lists of numbers and texts,
//! optionals, values that pass through an `Any` on their way to a typed
//! place, and functions as values. Every expression is made for the type
//! its place wants, so the file checks; nothing in it divides, indexes past
//! an end or reads a missing key, so it runs to its end. What it must never
//! do is stop on a type.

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
    /// `(Int) -> Int`.
    Fn,
}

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
    funcs: Vec<Func>,
    names: usize,
}

impl Gen {
    fn fresh(&mut self, stem: &str) -> String {
        self.names += 1;
        format!("{stem}{}", self.names)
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
            Ty::Fn => "(Int) -> Int".into(),
        }
    }

    fn any_ty(&mut self) -> Ty {
        let n = VALUES.len() + self.recs.len();
        let i = self.rng.below(n);
        if i < VALUES.len() {
            VALUES[i]
        } else {
            Ty::Rec(i - VALUES.len())
        }
    }

    fn vars<'a>(&self, scope: &'a [Var], t: Ty) -> Vec<&'a Var> {
        scope.iter().filter(|v| v.ty == t).collect()
    }

    /// A function made so far that gives a `t`, called with arguments made
    /// for its parameters.
    fn call(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> Option<String> {
        let fits: Vec<usize> = (0..upto.min(self.funcs.len()))
            .filter(|i| self.funcs[*i].ret == t)
            .collect();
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
                        format!(
                            "{f}: {}",
                            self.expr(*ft, depth.saturating_sub(1), scope, upto)
                        )
                    })
                    .collect();
                format!("R{k} {{ {} }}", items.join(", "))
            }
            Ty::Fn => {
                let n = self.rng.below(5);
                format!("pack(v: Int) => v + {n}")
            }
        }
    }

    /// An expression of exactly the type `t`. `upto` is how many of the
    /// functions it may call: the ones written before the place it is in.
    fn expr(&mut self, t: Ty, depth: usize, scope: &[Var], upto: usize) -> String {
        let names: Vec<String> = self.vars(scope, t).iter().map(|v| v.name.clone()).collect();
        if depth == 0 {
            return if !names.is_empty() && self.rng.chance(2, 3) {
                names[self.rng.below(names.len())].clone()
            } else {
                self.literal(t, 0, scope, upto)
            };
        }
        let d = depth - 1;
        let pick = self.rng.below(8);
        if pick < 2 && !names.is_empty() {
            return names[self.rng.below(names.len())].clone();
        }
        if pick == 2 {
            if let Some(c) = self.call(t, depth, scope, upto) {
                return c;
            }
        }
        match t {
            Ty::Int => match self.rng.below(8) {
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
            Ty::Text => match self.rng.below(5) {
                0 => format!(
                    "({} + {})",
                    self.expr(Ty::Text, d, scope, upto),
                    self.expr(Ty::Text, d, scope, upto)
                ),
                1 => format!("{}.upper()", self.atom(Ty::Text, scope)),
                2 => format!("({} ?? \"none\")", self.expr(Ty::OptText, d, scope, upto)),
                3 => {
                    // Only a name goes inside a string.
                    let ints: Vec<String> = self
                        .vars(scope, Ty::Int)
                        .iter()
                        .map(|v| v.name.clone())
                        .collect();
                    match ints.first() {
                        Some(n) => format!("\"n=${{{n}}}\""),
                        None => self.literal(t, d, scope, upto),
                    }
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
            Ty::Rec(_) | Ty::Fn => self.literal(t, d, scope, upto),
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
        match self.rng.below(12) {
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
                self.line(pad, &format!("stick {n}: {ty} = hide({e})"));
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
                            self.line(pad, &format!("{}.push(hide({e}))", v.name));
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
                    .filter(|f| f.params == [Ty::Int] && f.ret == Ty::Int)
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
            _ => {
                let e = self.expr(t, 2, scope, upto);
                // A function value has no fixed way of being shown.
                if t != Ty::Fn {
                    self.line(pad, &format!("exhale {e}"));
                }
            }
        }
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
        let head: Vec<String> = params
            .iter()
            .enumerate()
            .map(|(k, t)| format!("p{k}: {}", self.written(*t)))
            .collect();
        let ret_ty = self.written(ret);
        self.line(
            0,
            &format!("pull {name}({}) -> {ret_ty} {{", head.join(", ")),
        );
        let mut scope: Vec<Var> = params
            .iter()
            .enumerate()
            .map(|(k, t)| Var {
                name: format!("p{k}"),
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
        self.funcs.push(Func { name, params, ret });
    }
}

/// The program of a seed.
pub fn program(seed: u64) -> String {
    let mut g = Gen {
        rng: Rng::new(seed),
        out: String::new(),
        recs: Vec::new(),
        funcs: Vec::new(),
        names: 0,
    };
    g.line(0, "strength medium");
    g.line(0, "pull hide(v: Any) -> Any { snuff v }");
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
    let count = 3 + g.rng.below(5);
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
