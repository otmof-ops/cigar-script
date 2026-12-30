// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! What the checker knows, kept for a compiler (otmof-ops/cig-script#339,
//! step C3): the type of each expression, where `infer` returns it, and the
//! type of each declared name (a parameter, a `stick`, a `roll`, a loop's
//! variable), where it is defined.
//!
//! Nothing here changes a verdict: it is a record of what was found, read
//! after the check. A compiler takes each type as a guess that its code
//! checks where the value is made, so a record that is wrong costs speed
//! and never an answer. A record the checker is not sure of is still left
//! out: an expression it saw as two types is of neither.
//!
//! Places are byte offsets in the text the checker read, which is the
//! lowered text before the rewrites the types decide. `crate::check` moves
//! them to the text that runs and drops what a rewrite changed.

use std::collections::HashMap;

use cigscript::syntax::ast::{Program, Stmt};

use super::{Ck, Ty};

/// The value of each `stick` and `roll` of a program, by where its
/// statement starts: the expression's start and end.
pub fn values(ast: &Program) -> HashMap<usize, (usize, usize)> {
    let mut found = HashMap::new();
    super::lint::walk_stmts(
        &ast.body,
        &mut |s| {
            if let Stmt::Declare { value, span, .. } = s {
                found.insert(span.start, (value.span.start, value.span.end));
            }
        },
        &mut |_| {},
    );
    found
}

/// What a declared name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Name {
    /// Parameter `index` of the function (`pull` or `pack`) at `function`.
    Param { function: usize, index: usize },
    /// The `stick` declared by the statement at `at`.
    Stick { at: usize },
    /// The `roll` declared by the statement at `at`.
    Roll { at: usize },
    /// The variable of the `for` at `at`.
    Loop { at: usize },
}

/// The checker's record, one pass's.
#[derive(Default)]
pub struct Known {
    /// Each expression by its span, with its type; `None` once it was seen
    /// as two types.
    exprs: HashMap<(usize, usize), Option<Ty>>,
    /// Each declared name, with its name and type; `None` once it was
    /// defined as two types.
    names: HashMap<Name, (String, Option<Ty>)>,
}

impl Known {
    /// Every expression the checker gave one type, by its span.
    pub fn exprs(&self) -> impl Iterator<Item = ((usize, usize), &Ty)> {
        self.exprs
            .iter()
            .filter_map(|(at, t)| t.as_ref().map(|t| (*at, t)))
    }

    /// Every declared name the checker gave one type.
    pub fn names(&self) -> impl Iterator<Item = (Name, &str, &Ty)> {
        self.names
            .iter()
            .filter_map(|(n, (name, t))| t.as_ref().map(|t| (*n, name.as_str(), t)))
    }

    /// The type of the expression at `start..end`, if it was seen as one.
    pub(super) fn of(&self, start: usize, end: usize) -> Option<&Ty> {
        self.exprs.get(&(start, end))?.as_ref()
    }

    pub(crate) fn expr(&mut self, start: usize, end: usize, ty: &Ty) {
        self.exprs
            .entry((start, end))
            .and_modify(|seen| {
                if seen.as_ref() != Some(ty) {
                    *seen = None;
                }
            })
            .or_insert_with(|| Some(ty.clone()));
    }

    fn name(&mut self, what: Name, name: &str, ty: &Ty) {
        self.names
            .entry(what)
            .and_modify(|(_, seen)| {
                if seen.as_ref() != Some(ty) {
                    *seen = None;
                }
            })
            .or_insert_with(|| (name.to_string(), Some(ty.clone())));
    }
}

impl Ck<'_> {
    /// Keep the type `infer` returned for the expression at `start..end`.
    pub(super) fn know_expr(&mut self, start: usize, end: usize, ty: &Ty) {
        self.known.expr(start, end, ty);
    }

    /// Keep the type the name just defined has: the type it was declared
    /// as, where that is also its type here. A `roll` an earlier pass saw
    /// widened is defined as one type and read as another, and is left
    /// out.
    pub(super) fn know_name(&mut self, what: Name, name: &str) {
        let Some(v) = self.find_var(name) else {
            return;
        };
        if v.ty != v.declared {
            return;
        }
        let ty = v.declared.clone();
        self.known.name(what, name, &ty);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::path::{Path, PathBuf};

    use cigscript::syntax::ast::{Expr, ExprKind, Stmt};

    use crate::prepare::{prepare, Prepared, Render, Tag, TypeRow, What};

    fn prepared(path: &Path, text: &str) -> Option<Prepared> {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let render = Render {
            json: false,
            plain: true,
            color: false,
        };
        prepare(path, &name, text, None, render).ok()
    }

    /// A file of its own, checked from a folder of its own.
    fn of(text: &str) -> Prepared {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.cigar");
        std::fs::write(&path, text).unwrap();
        prepared(&path, text).expect("the file checks")
    }

    /// What the text that runs holds, read again by cig's own parser: each
    /// expression's span with what it is when it is written out, and each
    /// declaration by where it starts.
    #[derive(Default)]
    struct Read {
        exprs: HashMap<(usize, usize), Option<Tag>>,
        sticks: HashMap<usize, (String, bool, (usize, usize))>,
        loops: HashMap<usize, String>,
        functions: HashMap<usize, Vec<String>>,
    }

    fn written_out(e: &Expr) -> Option<Tag> {
        match &e.kind {
            ExprKind::Int(_) => Some(Tag::Int),
            ExprKind::Float(_) => Some(Tag::Float),
            ExprKind::Bool(_) => Some(Tag::Bool),
            ExprKind::Str(_) => Some(Tag::Text),
            ExprKind::List(_) => Some(Tag::List),
            ExprKind::Map(_) => Some(Tag::Map),
            _ => None,
        }
    }

    fn read(source: &str) -> Read {
        let ast = cigscript::syntax::parse(source).expect("the text that runs parses");
        let found = std::cell::RefCell::new(Read::default());
        super::super::lint::walk_stmts(
            &ast.body,
            &mut |s| match s {
                Stmt::Declare {
                    name,
                    mutable,
                    value,
                    span,
                } => {
                    let mut f = found.borrow_mut();
                    let value = (value.span.start, value.span.end);
                    f.sticks.insert(span.start, (name.clone(), *mutable, value));
                }
                Stmt::For { var, span, .. } => {
                    found.borrow_mut().loops.insert(span.start, var.clone());
                }
                Stmt::Pull(f) => {
                    let params = f.params.iter().cloned().collect();
                    found.borrow_mut().functions.insert(f.span.start, params);
                }
                _ => {}
            },
            &mut |e| {
                let mut f = found.borrow_mut();
                f.exprs.insert((e.span.start, e.span.end), written_out(e));
                if let ExprKind::Lambda { params, .. } = &e.kind {
                    f.functions
                        .insert(e.span.start, params.iter().cloned().collect());
                }
            },
        );
        found.into_inner()
    }

    /// What is wrong with a row, against the text that runs read again.
    fn wrong(row: &TypeRow, source: &str, read: &Read) -> Option<String> {
        let Some(text) = source.get(row.start..row.end).filter(|t| !t.is_empty()) else {
            return Some("out of bounds, or not on character boundaries".to_string());
        };
        let named = |name: Option<&str>| match name {
            Some(n) if n == text => None,
            Some(n) => Some(format!("the text is `{text}`, and the name is `{n}`")),
            None => Some(format!("nothing of that kind is declared there (`{text}`)")),
        };
        match row.what {
            What::Expr => match read.exprs.get(&(row.start, row.end)) {
                None => Some(format!("`{text}` is not an expression of the text")),
                Some(Some(tag)) if *tag != row.tag => {
                    Some(format!("`{text}` is written out as {tag:?}"))
                }
                Some(_) => None,
            },
            What::Stick { at, value } => named(
                read.sticks
                    .get(&at)
                    .filter(|(_, mutable, v)| !mutable && *v == value)
                    .map(|(n, ..)| n.as_str()),
            ),
            What::Roll { at, value } => named(
                read.sticks
                    .get(&at)
                    .filter(|(_, mutable, v)| *mutable && *v == value)
                    .map(|(n, ..)| n.as_str()),
            ),
            What::Loop { at } => named(read.loops.get(&at).map(String::as_str)),
            What::Param { function, index } => named(
                read.functions
                    .get(&function)
                    .and_then(|p| p.get(index))
                    .map(String::as_str),
            ),
        }
    }

    fn corpus(folder: &str) -> Vec<PathBuf> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/corpus")
            .join(folder);
        let mut out = Vec::new();
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "cigar") {
                out.push(p);
            } else if p.join("main.cigar").is_file() {
                out.push(p.join("main.cigar"));
            }
        }
        out.sort();
        out
    }

    /// Over every program of the corpus: each row is in bounds and on
    /// character boundaries, an expression's row is exactly an expression
    /// of the text that runs (and says what a value written out is), and a
    /// name's row is the name declared where the row says.
    #[test]
    fn every_row_of_the_corpus_is_the_text_it_says() {
        let mut bad = Vec::new();
        let (mut files, mut rows) = (0, 0);
        let mut kinds: HashSet<&'static str> = HashSet::new();
        for case in corpus("run").into_iter().chain(corpus("runtime")) {
            let text = std::fs::read_to_string(&case).unwrap();
            let Some(p) = prepared(&case, &text) else {
                continue;
            };
            files += 1;
            let again = read(&p.source);
            for row in &p.types {
                rows += 1;
                kinds.insert(match row.what {
                    What::Expr => "expr",
                    What::Param { .. } => "param",
                    What::Stick { .. } => "stick",
                    What::Roll { .. } => "roll",
                    What::Loop { .. } => "loop",
                });
                if let Some(why) = wrong(row, &p.source, &again) {
                    bad.push(format!("{}: {row:?}: {why}", case.display()));
                }
            }
            let mut sorted = p.types.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted, p.types, "{}: in order, each once", case.display());
        }
        assert!(bad.is_empty(), "{} rows:\n{}", bad.len(), bad.join("\n"));
        eprintln!("{files} files, {rows} rows");
        // The corpus had 89 files that check and 5,253 rows when this was
        // written; far fewer means the rows are not being made.
        assert!(files >= 80 && rows >= 4000, "{files} files, {rows} rows");
        assert_eq!(kinds.len(), 5, "every kind of row: {kinds:?}");
    }

    fn at(p: &Prepared, needle: &str) -> (usize, usize) {
        let start = p
            .source
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` is not in\n{}", p.source));
        (start, start + needle.len())
    }

    /// The tag of the expression that is exactly `needle`, at its first
    /// place in the text.
    fn expr(p: &Prepared, needle: &str) -> Option<Tag> {
        let (start, end) = at(p, needle);
        p.types
            .iter()
            .find(|r| r.what == What::Expr && (r.start, r.end) == (start, end))
            .map(|r| r.tag)
    }

    /// The row of the name declared as the last word of `decl` (`stick
    /// name`, `for v`): what it is and its tag.
    fn name(p: &Prepared, decl: &str) -> Option<(What, Tag)> {
        let (start, end) = at(p, decl);
        let word = start + decl.rfind(' ').map_or(0, |i| i + 1);
        p.types
            .iter()
            .find(|r| r.what != What::Expr && (r.start, r.end) == (word, end))
            .map(|r| (r.what, r.tag))
    }

    const MEDIUM: &str = "strength medium\n\
        \n\
        record P { x: Float, n: Int }\n\
        pull scale(xs: List<Float>, k: Float) -> Float {\n\
        \x20 roll sum: Float = 0.0\n\
        \x20 for v in xs {\n\
        \x20   sum = sum + v * k\n\
        \x20 }\n\
        \x20 snuff sum\n\
        }\n\
        pull load() { snuff \"seven\" }\n\
        pull same<T>(it: T) -> T { snuff it }\n\
        stick ps: List<P> = [P { x: 1.5, n: 2 }]\n\
        stick title: Text = \"a\"\n\
        stick on: Bool = true\n\
        stick counts: Map<Int> = {\"a\": 1}\n\
        stick first = ps[0]\n\
        stick maybe: Int? = null\n\
        stick loaded = load()\n\
        stick twice = pack(q: Int) => q * 2\n\
        exhale scale([1.0, 2.0], 2.0) + first.x\n\
        exhale counts[\"a\"] + twice(first.n) + same(4)\n\
        exhale title, on, maybe, loaded\n";

    /// Each kind of row, in a file written for it.
    #[test]
    fn a_medium_file_has_a_row_for_each_thing_it_declares() {
        let p = of(MEDIUM);
        let function = at(&p, "pull scale").0;
        // Parameters, by the function and their index.
        let param = |decl: &str, index: usize| {
            let (start, end) = at(&p, decl);
            p.types
                .iter()
                .find(|r| (r.start, r.end) == (start, end) && matches!(r.what, What::Param { .. }))
                .map(|r| (r.what, r.tag))
                .filter(|(what, _)| matches!(what, What::Param { index: i, .. } if *i == index))
        };
        assert_eq!(
            param("xs", 0),
            Some((What::Param { function, index: 0 }, Tag::List))
        );
        assert_eq!(
            param("k", 1).map(|(_, t)| t),
            Some(Tag::Float),
            "{:?}",
            p.types
        );
        // A `roll`, a loop's variable, and a `stick` of each type.
        let (roll, tag) = name(&p, "roll sum").unwrap();
        assert!(matches!(roll, What::Roll { at, .. } if at == at_of(&p, "roll sum")));
        // Its value is the expression after the `=`.
        assert!(
            matches!(roll, What::Roll { value, .. } if &p.source[value.0..value.1] == "0.0"),
            "{roll:?}"
        );
        assert_eq!(tag, Tag::Float);
        let (looped, tag) = name(&p, "for v").unwrap();
        assert!(matches!(looped, What::Loop { at } if at == at_of(&p, "for v")));
        assert_eq!(tag, Tag::Float);
        for (decl, want) in [
            ("stick ps", Tag::List),
            ("stick title", Tag::Text),
            ("stick on", Tag::Bool),
            ("stick counts", Tag::Map),
            ("stick first", Tag::Map),
        ] {
            let (what, tag) = name(&p, decl).unwrap_or_else(|| panic!("{decl}: {:?}", p.types));
            assert!(
                matches!(what, What::Stick { at, .. } if at == at_of(&p, decl)),
                "{decl}"
            );
            assert_eq!(tag, want, "{decl}");
        }
        // A lambda's parameter.
        let pack = at(&p, "pack(q").0;
        assert!(
            p.types.iter().any(|r| r.what
                == What::Param {
                    function: pack,
                    index: 0
                }
                && r.tag == Tag::Int
                && &p.source[r.start..r.end] == "q"),
            "{:?}",
            p.types
        );
        // Expressions: an element, a field, a call, arithmetic.
        assert_eq!(expr(&p, "ps[0]"), Some(Tag::Map));
        assert_eq!(expr(&p, "first.x"), Some(Tag::Float));
        assert_eq!(expr(&p, "first.n"), Some(Tag::Int));
        assert_eq!(expr(&p, "v * k"), Some(Tag::Float));
        assert_eq!(expr(&p, "scale([1.0, 2.0], 2.0)"), Some(Tag::Float));
        assert_eq!(expr(&p, "counts[\"a\"]"), Some(Tag::Int));
        assert_eq!(expr(&p, "[1.0, 2.0]"), Some(Tag::List));
        // No row: a `T?`, an `Any`, a type parameter.
        assert_eq!(name(&p, "stick maybe"), None);
        assert_eq!(name(&p, "stick loaded"), None);
        assert_eq!(expr(&p, "load()"), None);
        let generic = at(&p, "pull same").0;
        assert!(
            !p.types
                .iter()
                .any(|r| matches!(r.what, What::Param { function, .. } if function == generic)),
            "{:?}",
            p.types
        );
    }

    fn at_of(p: &Prepared, needle: &str) -> usize {
        at(p, needle).0
    }

    /// A sized integer is an int, and a name whose value the lowering
    /// wrapped in a check keeps its row while the wrapped text has none of
    /// its own.
    #[test]
    fn sized_integers_and_checked_bindings() {
        let p = of("strength full\n\nstick b: u8 = 7\nroll c: i32 = 1\nc = c + b\nexhale c\n");
        assert_eq!(name(&p, "stick b").map(|(_, t)| t), Some(Tag::Int));
        assert_eq!(name(&p, "roll c").map(|(_, t)| t), Some(Tag::Int));
        let p = of(
            "strength medium\n\npull load() { snuff \"seven\" }\n\nstick n: Int = load()\nexhale n\n",
        );
        assert_eq!(name(&p, "stick n").map(|(_, t)| t), Some(Tag::Int));
        // Every row is still the text it says, in text the lowering changed.
        let again = read(&p.source);
        for row in &p.types {
            assert_eq!(wrong(row, &p.source, &again), None, "{row:?}");
        }
    }

    /// A mild file is its own text, and its rows are what the checker
    /// infers of it; a mild file the deeper check refuses has none.
    #[test]
    fn a_mild_file_has_what_the_checker_infers() {
        let p = of("strength mild\n\nstick xs = [1, 2, 3]\nroll t = 0\nfor x in xs { t = t + x }\nexhale t\n");
        assert!(p.places.is_none(), "a mild file is not lowered");
        assert_eq!(name(&p, "stick xs").map(|(_, t)| t), Some(Tag::List));
        assert_eq!(name(&p, "for x").map(|(_, t)| t), Some(Tag::Int));
        assert_eq!(expr(&p, "[1, 2, 3]"), Some(Tag::List));
        assert_eq!(expr(&p, "t + x"), Some(Tag::Int));
        let again = read(&p.source);
        for row in &p.types {
            assert_eq!(wrong(row, &p.source, &again), None, "{row:?}");
        }
        // Medium keeps the word `record` for itself; a mild file may use
        // it as a name, and the deeper check then says nothing of the file.
        let p = of("strength mild\n\nstick record = [1]\nexhale record[0]\n");
        assert!(p.types.is_empty(), "{:?}", p.types);
    }
}
