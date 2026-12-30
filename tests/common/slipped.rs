// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! Random programs in which some values are not what their type says
//! (decision 0004).
//!
//! The well-typed programs beside this one (`well_typed`) must never stop on a
//! type. These may: a text comes through an `Any` to where a number belongs,
//! by every way there is. It is handed to a function with type parameters, given
//! back by a function that was handed over, written into a list by another name
//! for it, or pushed onto a list nobody typed, which then goes where a list of
//! numbers is wanted, or went there before. A program that leaves its proven
//! checks out has to find it where the program that keeps them all does, and no
//! check that was left out may be one that would have failed.
//!
//! Each program is the same set of functions, a dozen or so statements over
//! variables of a few types, and after each statement a look at some variable
//! by its type: that look is the check that must stay when something slipped in.

use super::well_typed::Rng;

/// What every program can call: a file of its own, or the head of the one.
const LIBRARY: &str = r#"strength medium
pub record Box<T> { value: T }
pub record Bag<T> { items: List<T>, n: Int }
pub record Link { value: Int, next: Link? }
pub record Pair { a: Int, b: Text = "b" }
pub enum Tree { leaf, node(l: Tree, v: Int, r: Tree) }
pub pull bag<T>() -> Bag<T> { snuff Bag { items: [], n: 0 } }
pub pull put<T>(b: Bag<T>, x: T) { b.items.push(x); b.n += 1 }
pub pull at<T>(b: Bag<T>, i: Int) -> T? { if i >= b.items.len() { snuff null }; snuff b.items[i] }
pub pull each<T>(b: Bag<T>, f: (T) -> Null) { for x in b.items { f(x) } }
pub pull mapped<T, U>(b: Bag<T>, f: (T) -> U) -> Bag<U> {
  roll out: Bag<U> = bag()
  each(b, pack(x: T) { put(out, f(x)) })
  snuff out
}
pub pull listed<T, U>(xs: List<T>, f: (T) -> U) -> List<U> {
  roll out: List<U> = []
  for x in xs { out.push(f(x)) }
  snuff out
}
pub pull folded<T, U>(b: Bag<T>, start: U, f: (U, T) -> U) -> U {
  roll acc: U = start
  for x in b.items { acc = f(acc, x) }
  snuff acc
}
pub pull both<A, B, C>(a: A, f: (A) -> B, g: (B) -> C) -> C { snuff g(f(a)) }
pub pull opened<T>(f: (Int) -> Box<T>) -> T { stick b: Box<T> = f(2); snuff b.value }
pub pull once(f: (Int) -> Int) -> Int { stick n: Int = f(1); snuff n }
pub pull passed(f: (Int) -> Int, n: Int) -> Int { if n <= 0 { snuff once(f) }; snuff passed(f, n - 1) }
pub pull fill<U>(b: Bag<U>, f: () -> U) { b.items.push(f()); b.n += 1 }
pub pull ints(xs: List<Int>) -> List<Int> { snuff xs }
pub pull other<T>(x: T, alt: Any) -> T { if alt != null { snuff alt }; snuff x }
pub pull double(n: Int) -> Int { snuff n * 2 }
pub pull show(n: Int) { exhale n }
pub pull worth(l: Link) -> Int { snuff l.value }
pub pull depth(t: Tree) -> Int { match t { leaf => { snuff 0 } node(l, v, r) => { snuff 1 + depth(l) } } }
"#;

/// And what holds something after its call is over: `last` a function, `seen` a
/// list, `count` a number, `rows` a map of records with a list each.
const OWN: &str = r#"roll last: Any = null
roll seen: List<Int> = []
roll count: Int = 1
roll rows: Map<Bag<Int>> = {first: Bag { items: [1, 2], n: 2 }}
pull counted(v: Any) { count = v }
pull added(v: Any) { count += v }
pull swapped(f: (Int) -> Int) -> Int { stick n: Int = f(1); if last != null { f = last; stick m: Int = f(n); snuff m }; snuff n }
pull keep(f: (Int) -> Int) { last = f }
pull remember(xs: List<Int>) -> Int { seen = xs; snuff xs.len() }
"#;

/// The names of [`LIBRARY`], as another file asks for them.
const USED: &str =
    "strength medium\nuse tools.lib.{Box, Bag, Link, Pair, Tree, bag, put, at, each, \
mapped, listed, folded, both, opened, once, passed, fill, ints, other, double, show, worth, depth}\n";

/// What a variable is declared as.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Is {
    Int,
    Any,
    Ints,
    Bag,
    Texts,
    Link,
    Tree,
    /// `roll out = []`, which has no type of its own.
    Out,
    /// A list of lists of anything.
    Lists,
    /// A map of numbers.
    Counts,
    Box,
    Pair,
}

struct Slip<'r> {
    r: &'r mut Rng,
    vars: Vec<(String, Is)>,
    made: usize,
    out: String,
    /// How deep in blocks the next line is.
    pad: usize,
    /// It writes nothing into a typed list that keeps every check for sure:
    /// what slips in comes by a way the checker has to follow.
    careful: bool,
}

impl Slip<'_> {
    fn line(&mut self, text: &str) {
        self.out.push_str(&"  ".repeat(self.pad));
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn fresh(&mut self, stem: &str, is: Is) -> String {
        self.made += 1;
        let name = format!("{stem}{}", self.made);
        self.vars.push((name.clone(), is));
        name
    }

    fn pick(&mut self, is: Is) -> Option<String> {
        let of: Vec<String> = self
            .vars
            .iter()
            .filter(|(_, i)| *i == is)
            .map(|(n, _)| n.clone())
            .collect();
        (!of.is_empty()).then(|| of[self.r.below(of.len())].clone())
    }

    /// Something the checker takes for a number: mostly one, now and then what
    /// an `Any` holds.
    fn number(&mut self) -> String {
        match self.r.below(8) {
            // What a built-in gives, and what is picked out of something.
            6 => [
                "\"ab\".find(\"b\")",
                "int(\"3\")",
                "[1, 2][0]",
                "[1, \"t\"][1]",
                "7 / 2",
            ][self.r.below(5)]
            .into(),
            7 => match self.pick(Is::Any) {
                Some(a) => format!("({a} ?? 3)"),
                None => "6".into(),
            },
            0 | 1 => self.r.below(9).to_string(),
            2 | 3 => match self.pick(Is::Int) {
                Some(n) => format!("{n} + 1"),
                None => "4".into(),
            },
            4 => "double(3)".into(),
            _ => self.pick(Is::Any).unwrap_or_else(|| "5".into()),
        }
    }

    /// The same where it is written into something typed.
    fn written(&mut self) -> String {
        match self.careful {
            true => self.r.below(9).to_string(),
            false => self.number(),
        }
    }

    /// A value of any kind, as an `Any` gets it.
    fn anything(&mut self) -> String {
        match self.r.below(9) {
            0 | 1 => "\"text\"".into(),
            2 => self.r.below(9).to_string(),
            3 => "[\"t\"]".into(),
            4 => "pack(x) => \"given\"".into(),
            5 => self.pick(Is::Ints).unwrap_or_else(|| "[1]".into()),
            6 => self.pick(Is::Bag).unwrap_or_else(|| "null".into()),
            7 => self.pick(Is::Link).unwrap_or_else(|| "2".into()),
            _ => self.pick(Is::Out).unwrap_or_else(|| "3".into()),
        }
    }

    /// A function from a number to a number, by what it is written as.
    fn function(&mut self) -> String {
        let n = self.number();
        match self.r.below(7) {
            0 => "double".into(),
            1 | 2 => format!("pack(x: Int) => {n}"),
            3 => "pack(x: Int) => x + 1".into(),
            4 => format!("pack(x: Int) {{ if x > 1 {{ snuff x }}; snuff {n} }}"),
            5 => "pack(x: Int) { stick y: Int = x; snuff y * 3 }".into(),
            _ => self.pick(Is::Any).unwrap_or_else(|| "double".into()),
        }
    }

    /// `line`, and an error of it is caught: whoever reads on finds what was there.
    fn caught(&mut self, line: &str) {
        match self.r.chance(1, 2) {
            true => self.line(&format!(
                "try {{ {line} }} ashtray e {{ exhale \"caught\" }}"
            )),
            false => self.line(line),
        }
    }

    /// Something typed gets another value, by `=`, by `op=` or by a method.
    fn set(&mut self) {
        let sign = ["", "+", "-", "*", "/"][self.r.below(5)];
        let by = match self.r.below(3) {
            0 if !sign.is_empty() => ["2", "1.5", "3"][self.r.below(3)].to_string(),
            _ => self.number(),
        };
        let line = match self.r.below(8) {
            0 => self.pick(Is::Int).map(|n| format!("{n} {sign}= {by}")),
            1 => self
                .pick(Is::Ints)
                .map(|xs| format!("if {xs}.len() > 0 {{ {xs}[0] {sign}= {by} }}")),
            2 => self
                .pick(Is::Ints)
                .map(|xs| format!("if {xs}.len() < 9 {{ {xs}.insert(0, {by}) }}")),
            3 => self
                .pick(Is::Counts)
                .map(|m| format!("if {m}.has(\"a\") {{ {m}[\"a\"] {sign}= {by} }}")),
            4 => self.pick(Is::Pair).map(|p| format!("{p}.a {sign}= {by}")),
            5 => Some(format!("rows.first.items[0] {sign}= {by}")),
            6 => Some(format!(
                "if rows.first.items.len() < 9 {{ rows[\"first\"].items.push({by}) }}"
            )),
            _ => {
                let to = ["counted", "added"][self.r.below(2)];
                Some(format!("{to}({by})"))
            }
        };
        if let Some(line) = line {
            self.caught(&line);
        }
        let look = match self.r.below(3) {
            0 => "if true { stick i: Int = count; exhale i }",
            1 => "for it in rows.first.items { stick i: Int = it; exhale i }",
            _ => return,
        };
        self.line(look);
    }

    fn statement(&mut self, nest: usize) {
        if !self.careful && self.r.chance(1, 5) {
            return self.set();
        }
        match self.r.below(33) {
            0 | 1 => {
                let v = self.anything();
                let a = self.fresh("any", Is::Any);
                self.line(&format!("roll {a}: Any = {v}"));
            }
            2 => {
                let n = self.number();
                let made = match self.pick(Is::Any) {
                    Some(a) if self.r.chance(1, 2) => format!("other({}, {a})", self.r.below(9)),
                    _ => n,
                };
                let i = self.fresh("n", Is::Int);
                self.line(&format!("roll {i}: Int = {made}"));
            }
            3 => {
                let n = self.number();
                let xs = self.fresh("xs", Is::Ints);
                self.line(&format!("roll {xs}: List<Int> = [1, {n}]"));
            }
            4 => {
                let b = self.fresh("bag", Is::Bag);
                self.line(&format!(
                    "roll {b}: Bag<Int> = Bag {{ items: [1, 2], n: 2 }}"
                ));
            }
            5 => {
                let l = self.fresh("link", Is::Link);
                let n = self.r.below(9);
                self.line(&format!(
                    "roll {l}: Link = Link {{ next: null, value: {n} }}"
                ));
                if self.r.chance(1, 2) {
                    self.line(&format!("{l}.next = {l}"));
                }
            }
            6 | 7 => {
                let o = self.fresh("out", Is::Out);
                self.line(&format!("roll {o} = []"));
            }
            // Writes: into a typed list, by whatever name there is for it.
            8 | 9 => {
                let to = [Is::Out, Is::Ints, Is::Any];
                let to = to[self.r.below(if self.careful { 2 } else { 3 })];
                if let Some(xs) = self.pick(to) {
                    let n = match to {
                        Is::Out => self.number(),
                        _ => self.written(),
                    };
                    let list = format!("if type_of({xs}) == \"list\" {{ {xs}.push({n}) }}");
                    self.line(&match to {
                        Is::Any => list,
                        _ => format!("{xs}.push({n})"),
                    });
                }
            }
            10 => {
                if let Some(xs) = self.pick(Is::Ints) {
                    let n = self.written();
                    self.line(&format!("if {xs}.len() > 0 {{ {xs}[0] = {n} }}"));
                }
            }
            11 => {
                let from = [Is::Any, Is::Ints][usize::from(self.careful)];
                if let (Some(xs), Some(a)) = (self.pick(Is::Ints), self.pick(from)) {
                    self.line(&format!(
                        "if type_of({a}) == \"list\" and {xs}.len() < 9 {{ {xs}.extend({a}) }}"
                    ));
                }
            }
            12 => {
                if let Some(b) = self.pick(Is::Bag) {
                    let n = self.written();
                    let line = match self.r.below(3) {
                        0 => format!("{b}.items.push({n})"),
                        1 => format!("{b}.n = {n}"),
                        _ => format!("put({b}, {})", self.r.below(9)),
                    };
                    self.line(&line);
                }
            }
            // An untyped list goes where a typed one is wanted, and stays there.
            13 | 14 => {
                if let Some(o) = self.pick(Is::Out) {
                    let line = match self.r.below(4) {
                        0 => format!("exhale remember({o})"),
                        1 => format!("seen = {o}"),
                        2 => format!("last = {o}"),
                        _ => {
                            let xs = self.fresh("xs", Is::Ints);
                            format!("roll {xs}: List<Int> = {o}")
                        }
                    };
                    self.line(&line);
                }
            }
            // Functions handed over.
            15 | 16 => {
                let f = self.function();
                let how = match self.r.below(5) {
                    0 | 1 => "once(F)",
                    2 => "passed(F, 2)",
                    3 => "swapped(F)",
                    _ => "keep(F)",
                };
                self.line(&format!("exhale {}", how.replace('F', &f)));
            }
            17 => {
                if let Some(b) = self.pick(Is::Bag) {
                    let f = self.function();
                    let m = self.fresh("bag", Is::Bag);
                    self.line(&format!("roll {m}: Bag<Int> = mapped({b}, {f})"));
                }
            }
            18 => {
                if let Some(xs) = self.pick(Is::Ints) {
                    let f = self.function();
                    let m = self.fresh("xs", Is::Ints);
                    let made = match self.r.below(4) {
                        0 => format!("{xs}.map({f})"),
                        1 => format!("{xs}.filter(pack(x) => x != 2)"),
                        _ => format!("listed({xs}, {f})"),
                    };
                    self.line(&format!("roll {m}: List<Int> = {made}"));
                    if self.r.chance(1, 3) {
                        let from = [Is::Ints, Is::Out][self.r.below(2)];
                        let from = self.pick(from).unwrap_or_else(|| xs.clone());
                        self.line(&format!(
                            "{from}.each(pack(x) {{ if {m}.len() < 9 {{ {m}.push(x) }} }})"
                        ));
                    }
                }
            }
            19 => {
                if let Some(b) = self.pick(Is::Bag) {
                    let n = self.number();
                    let f = self.fresh("n", Is::Int);
                    self.line(&format!(
                        "roll {f}: Int = folded({b}, 0, pack(a: Int, x: Int) => {n})"
                    ));
                }
            }
            20 => {
                let (f, g) = (self.function(), self.function());
                let n = self.fresh("n", Is::Int);
                self.line(&format!("roll {n}: Int = both(1, {f}, {g})"));
            }
            21 => {
                let n = self.number();
                let i = self.fresh("n", Is::Int);
                self.line(&format!(
                    "roll {i}: Int = opened(pack(k: Int) => Box {{ value: {n} }})"
                ));
            }
            22 if self.r.chance(1, 3) => {
                if let Some(b) = self.pick(Is::Bag) {
                    // By a function nobody typed calls with what it likes.
                    let a = self.anything();
                    self.line(&format!("last = pack(x: Int) {{ fill({b}, pack() => x) }}"));
                    self.line(&format!("if {b}.n < 9 {{ last({a}) }}"));
                }
            }
            22 => {
                if let Some(b) = self.pick(Is::Bag) {
                    let what = match self.r.below(3) {
                        0 => "show".to_string(),
                        1 => "pack(x: Int) { stick y: Int = x; exhale y }".to_string(),
                        _ => match self.pick(Is::Out) {
                            Some(o) => format!("pack(x: Int) {{ {o}.push(x) }}"),
                            None => "show".to_string(),
                        },
                    };
                    self.line(&format!("each({b}, {what})"));
                }
            }
            23 => {
                let a = self.pick(Is::Any).unwrap_or_else(|| "null".into());
                let line = match self.r.below(if self.careful { 2 } else { 3 }) {
                    0 => format!("last = {a}"),
                    1 => "if type_of(last) == \"function\" { exhale str(last(1)) }".to_string(),
                    _ => format!("if type_of(last) == \"list\" {{ last.push({a}) }}"),
                };
                self.line(&line);
            }
            24 => {
                let t = self.fresh("tree", Is::Tree);
                let from = match self.pick(Is::Any) {
                    Some(a) if self.r.chance(1, 4) => a,
                    _ => "Tree.node(r: Tree.leaf, v: 2, l: Tree.leaf)".into(),
                };
                self.line(&format!("roll {t}: Tree = {from}"));
            }
            25 | 26 => match self.pick(Is::Lists) {
                Some(l) => {
                    let v = match self.r.below(3) {
                        0 => self.anything(),
                        1 => self.pick(Is::Out).unwrap_or_else(|| "[1]".into()),
                        _ => "[]".into(),
                    };
                    let line = match self.r.chance(1, 3) {
                        true => format!("if {l}.len() > 0 {{ {l}[0] = {v} }}"),
                        false => format!("{l}.push({v})"),
                    };
                    self.line(&line);
                }
                None => {
                    let l = self.fresh("lists", Is::Lists);
                    self.line(&format!("roll {l}: List<List<Any>> = []"));
                }
            },
            27 | 28 => match self.pick(Is::Counts) {
                Some(m) => {
                    let n = self.written();
                    let line = match self.r.below(4) {
                        0 => format!("{m}[\"a\"] = {n}"),
                        1 => format!("{m}.b = {n}"),
                        2 => format!("{m}.inc(\"c\")"),
                        _ => format!("{m}.set(\"d\", {n})"),
                    };
                    self.line(&line);
                }
                None => {
                    let m = self.fresh("counts", Is::Counts);
                    self.line(&format!("roll {m}: Map<Int> = {{}}"));
                }
            },
            29 => match self.pick(Is::Box) {
                Some(b) => {
                    let n = self.written();
                    self.line(&format!("{b}.value = {n}"));
                }
                None => {
                    let n = self.number();
                    let b = self.fresh("box", Is::Box);
                    self.line(&format!("roll {b}: Box<Int> = Box {{ value: {n} }}"));
                }
            },
            30 => {
                let n = self.number();
                let made = match self.r.below(3) {
                    0 => format!("Pair {{ a: {n} }}"),
                    1 => format!("Pair {{ a: {n}, b: \"t\" }}"),
                    _ => format!("Pair {{ b: \"t\", a: {n} }}"),
                };
                let p = self.fresh("pair", Is::Pair);
                self.line(&format!("roll {p}: Pair = {made}"));
            }
            // A block, once or in turns: what comes later in the text can
            // come first.
            _ if nest < 2 => {
                let turns = self.r.chance(2, 3);
                self.line(match turns {
                    true => "for turn in 0..2 {",
                    false => "if seen.len() < 9 {",
                });
                self.pad += 1;
                let here = self.vars.len();
                for _ in 0..1 + self.r.below(4) {
                    self.statement(nest + 1);
                    self.look();
                }
                self.vars.truncate(here);
                self.pad -= 1;
                self.line("}");
            }
            _ => {}
        }
    }

    /// Reads a variable by what its type says it holds.
    fn look(&mut self) {
        if self.vars.is_empty() {
            return;
        }
        let (v, is) = self.vars[self.r.below(self.vars.len())].clone();
        let each = |xs: &str| format!("for it in {xs} {{ stick i: Int = it; exhale i }}");
        self.line(&match is {
            Is::Int => format!("if true {{ stick i: Int = {v}; exhale i }}"),
            Is::Ints => each(&v),
            Is::Bag => format!("{}; exhale {v}.n", each(&format!("{v}.items"))),
            Is::Texts => format!("for it in {v} {{ stick t: Text = it; exhale t }}"),
            Is::Link => format!("exhale worth({v})"),
            Is::Tree => format!("exhale depth({v})"),
            Is::Out => format!("exhale {v}.len()"),
            Is::Any => format!("exhale type_of({v})"),
            Is::Lists => {
                format!("for it in {v} {{ stick l: List<Any> = it; exhale l.len() }}")
            }
            Is::Counts => format!("for k in {v} {{ stick i: Int = {v}[k]; exhale i }}"),
            Is::Box => format!("if true {{ stick i: Int = {v}.value; exhale i }}"),
            Is::Pair => format!("if true {{ stick i: Int = {v}.a; exhale i, {v} }}"),
        });
    }
}

/// The program of a seed, in one file.
pub fn program(seed: u64) -> String {
    let head = LIBRARY.replace("\npub ", "\n");
    format!("{head}{OWN}{}", body(seed))
}

/// The same with the library in a file of its own, `tools/lib.cigar`: that
/// file, and the one that uses it.
pub fn with_module(seed: u64) -> (String, String) {
    (LIBRARY.to_string(), format!("{USED}{OWN}{}", body(seed)))
}

fn body(seed: u64) -> String {
    let mut r = Rng::new(seed ^ 0x51_1d_ed);
    let careful = r.chance(2, 3);
    let mut s = Slip {
        r: &mut r,
        careful,
        vars: Vec::new(),
        made: 0,
        out: String::new(),
        pad: 0,
    };
    for _ in 0..6 + s.r.below(14) {
        s.statement(0);
        s.look();
    }
    s.line("for it in seen { stick i: Int = it; exhale i }");
    s.out
}
