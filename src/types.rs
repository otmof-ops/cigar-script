// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! CigarScript's types, and what the lowering pass hands the checker.
//!
//! The pipeline (docs/LANGUAGE.md, "How a file is checked and run"):
//!
//! 1. `lower` reads a `.cigar` file's new constructs (records, enums,
//!    `match`, annotations, ...) and rewrites them **in place** into
//!    CigScript text that keeps every line on its line. Helpers and
//!    lowered declarations are `pull`s appended after the last line (cig
//!    hoists `pull`s). It returns the text and a [`Program`]: the
//!    declarations and every annotation, keyed by **offsets in the lowered
//!    text**.
//! 2. cig parses and checks the lowered text, exactly as `cig check` does.
//! 3. The type checker walks cig's AST of the lowered text with the
//!    [`Program`] beside it.
//! 4. `cigar run` hands the lowered text to cig's own run machinery.
//!
//! Every name the lowering makes starts with `_cg_` (functions) or
//! `__cg_` (temporaries); a `.cigar` file may not use either prefix.

use std::collections::BTreeMap;
use std::fmt;

/// A type. `Any` is the type of every untyped value (mild code, and an
/// unannotated binding the checker cannot infer): it is compatible both
/// ways, and a value crossing from `Any` into a typed place is checked at
/// run time, once, at that boundary.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ty {
    Any,
    /// The type of `null`.
    Null,
    Bool,
    Int,
    Float,
    /// Text: a string.
    Text,
    /// A path: text that names a file or folder. A `Path` is accepted
    /// where `Text` is (it is text), and text is accepted where a `Path`
    /// is (cig's paths are strings); the difference is the layer `into`
    /// and `measure` pick for it.
    Path,
    /// Raw bytes (full).
    Bytes,
    /// A sized integer (full): `u8`..`u64`, `i8`..`i64`. Checked for range
    /// on every arithmetic result.
    Sized(SizedInt),
    List(Box<Ty>),
    /// `ListView<T>`: a list that can be read and not written through. It is
    /// covariant in `T`, which a `List<T>` is not.
    ListView(Box<Ty>),
    /// Keys are text in cig; `Map<V>` and `Map<Text, V>` are the same.
    Map(Box<Ty>),
    /// `Map<K, V>` whose keys are not text (#38): `K` implements `Hash` and
    /// `Eq`, and the map is lowered through `K`'s `hash()`.
    KeyMap(Box<Ty>, Box<Ty>),
    /// `Set<T>` (#38): `T` implements `Hash` and `Eq`.
    Set(Box<Ty>),
    /// `T?`: a `T` or `null`.
    Opt(Box<Ty>),
    /// A function: parameters, result.
    Fn(Vec<Ty>, Box<Ty>),
    /// A record by name, with its type arguments.
    Record(String, Vec<Ty>),
    /// An enum by name, with its type arguments.
    Enum(String, Vec<Ty>),
    /// A type parameter in a generic declaration.
    Param(String),
    /// A channel of `T` (full).
    Channel(Box<Ty>),
    /// What a block that never finishes (a `cough`) has: fits anywhere.
    Never,
}

/// The sized integers of full.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SizedInt {
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
}

impl SizedInt {
    pub const ALL: [(&'static str, SizedInt); 8] = [
        ("u8", SizedInt::U8),
        ("u16", SizedInt::U16),
        ("u32", SizedInt::U32),
        ("u64", SizedInt::U64),
        ("i8", SizedInt::I8),
        ("i16", SizedInt::I16),
        ("i32", SizedInt::I32),
        ("i64", SizedInt::I64),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, s)| *s == self)
            .map(|(n, _)| *n)
            .unwrap_or("i64")
    }

    /// The inclusive range, as cig's 64-bit integers can hold it (`u64`
    /// is held to `i64::MAX`: cig's integers are signed 64-bit).
    pub fn range(self) -> (i64, i64) {
        match self {
            SizedInt::U8 => (0, u8::MAX as i64),
            SizedInt::U16 => (0, u16::MAX as i64),
            SizedInt::U32 => (0, u32::MAX as i64),
            SizedInt::U64 => (0, i64::MAX),
            SizedInt::I8 => (i8::MIN as i64, i8::MAX as i64),
            SizedInt::I16 => (i16::MIN as i64, i16::MAX as i64),
            SizedInt::I32 => (i32::MIN as i64, i32::MAX as i64),
            SizedInt::I64 => (i64::MIN, i64::MAX),
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn args(f: &mut fmt::Formatter<'_>, a: &[Ty]) -> fmt::Result {
            if a.is_empty() {
                return Ok(());
            }
            write!(f, "<")?;
            for (i, t) in a.iter().enumerate() {
                if i > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{t}")?;
            }
            write!(f, ">")
        }
        match self {
            Ty::Any => write!(f, "Any"),
            Ty::Null => write!(f, "Null"),
            Ty::Bool => write!(f, "Bool"),
            Ty::Int => write!(f, "Int"),
            Ty::Float => write!(f, "Float"),
            Ty::Text => write!(f, "Text"),
            Ty::Path => write!(f, "Path"),
            Ty::Bytes => write!(f, "Bytes"),
            Ty::Sized(s) => write!(f, "{}", s.name()),
            Ty::List(t) => write!(f, "List<{t}>"),
            Ty::ListView(t) => write!(f, "ListView<{t}>"),
            Ty::Map(t) => write!(f, "Map<{t}>"),
            Ty::KeyMap(k, v) => write!(f, "Map<{k}, {v}>"),
            Ty::Set(t) => write!(f, "Set<{t}>"),
            Ty::Opt(t) => write!(f, "{t}?"),
            Ty::Fn(ps, r) => {
                write!(f, "(")?;
                for (i, p) in ps.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{p}")?;
                }
                write!(f, ") -> {r}")
            }
            Ty::Record(n, a) | Ty::Enum(n, a) => {
                write!(f, "{n}")?;
                args(f, a)
            }
            Ty::Param(n) => write!(f, "{n}"),
            Ty::Channel(t) => write!(f, "Channel<{t}>"),
            Ty::Never => write!(f, "Never"),
        }
    }
}

/// Where something was written in the **original** file (byte offsets),
/// for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct At {
    pub start: usize,
    pub end: usize,
}

/// `record Name<T> { field: Type, ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordDecl {
    pub name: String,
    pub generics: Vec<String>,
    /// In declaration order.
    pub fields: Vec<(String, Ty)>,
    /// `derive(Eq, Copy, ...)` (#38): each interface, and where it is written.
    pub derives: Vec<(String, At)>,
    /// Field defaults (`retries: Int = 3`): the field, the value as written
    /// (a literal), and the literal's type.
    pub defaults: Vec<(String, String, Ty)>,
    pub public: bool,
    pub at: At,
}

/// One variant of an enum: `ok`, `failed(reason: Text)` or `pair(Int, Int)`
/// (positional fields are named `_0`, `_1`, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub name: String,
    pub fields: Vec<(String, Ty)>,
    pub at: At,
}

/// `enum Name<T> { variant, variant(field: Type), ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumDecl {
    pub name: String,
    pub generics: Vec<String>,
    pub variants: Vec<Variant>,
    /// `derive(Eq, Show, ...)` (#38).
    pub derives: Vec<(String, At)>,
    pub public: bool,
    pub at: At,
}

/// A function's signature as written. Unannotated parameters and results
/// are `None` (typed `Any`, or inferred inside the function).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FnSig {
    pub name: String,
    pub generics: Vec<(String, Vec<String>)>,
    pub params: Vec<Param>,
    pub ret: Option<Ty>,
    /// `coughs E1, E2`: the record or enum types this function may cough.
    pub coughs: Vec<Ty>,
    pub public: bool,
    pub at: At,
    pub proven: Proven,
}

/// What a file has proven of a function it exports, for the files that use it
/// (decision 0004).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Proven {
    /// Of each parameter: it is a function, and only ever called with values
    /// proven to be of the types it takes.
    pub calls: Vec<bool>,
    /// The result is of the type the signature says, where that names a type
    /// parameter: no check tells.
    pub gives: bool,
    /// What it is handed is tested at a door beside it, and not in it.
    pub door: bool,
    /// That door would look for the end of a value that may have none
    /// ([`crate::lower::shapes::endless`]).
    pub endless: bool,
}

/// One parameter: its name, its type if written, and its ownership mode
/// (full).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Param {
    pub name: String,
    pub ty: Option<Ty>,
    pub mode: Mode,
}

/// How a parameter holds its value (full, #12). Mild and medium code is
/// always `Shared`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Shared,
    Owned,
    Borrow,
}

/// `interface Name { pull method(self, ...) -> T ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct InterfaceDecl {
    pub name: String,
    pub methods: Vec<FnSig>,
    /// The methods written with a body (#38, default methods): an `impl`
    /// that leaves one out gets the interface's.
    pub defaults: Vec<String>,
    pub public: bool,
    pub at: At,
}

/// `impl Interface for Type { pull ... }`: each method is lowered to a
/// function named by [`impl_fn_name`].
#[derive(Clone, Debug, PartialEq)]
pub struct ImplDecl {
    /// `impl<T: Show> Show for List<T>` (#38): the impl's type parameters
    /// and their bounds.
    pub generics: Vec<(String, Vec<String>)>,
    pub interface: String,
    pub for_ty: Ty,
    pub methods: Vec<FnSig>,
    pub at: At,
    /// One of the prelude's impls for a built-in type (#38).
    pub builtin: bool,
    /// The module that writes it, by its dotted name, when it is not this
    /// file's own (#68): an `impl` is the whole program's, so a file has the
    /// ones of every module it uses beside its own.
    pub module: Option<String>,
}

/// A layer: `measure for Path = fs.size` (or `into`, or a layer declared
/// with `layer name` at full). `function` is the CigScript expression the
/// layer reduces to, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerDecl {
    pub layer: String,
    pub for_ty: Ty,
    pub function: String,
    pub at: At,
}

/// What lowering hands the checker. Every map is keyed by a byte offset in
/// the **lowered** text, at the start of the token the AST node's span
/// starts at (the `stick`/`roll` keyword of a declaration, the `pull`
/// keyword of a function, the `pack` keyword of a lambda).
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub records: BTreeMap<String, RecordDecl>,
    pub enums: BTreeMap<String, EnumDecl>,
    pub interfaces: BTreeMap<String, InterfaceDecl>,
    pub impls: Vec<ImplDecl>,
    pub layers: Vec<LayerDecl>,
    /// `pull` signatures, by the lowered offset of `pull`.
    pub fns: BTreeMap<usize, FnSig>,
    /// `stick x: T = ...` / `roll x: T = ...`, and every binding a `match`
    /// pattern makes, by the lowered offset of the statement's keyword.
    pub bindings: BTreeMap<usize, Ty>,
    /// Typed lambda parameters, by the lowered offset of `pack`.
    pub lambdas: BTreeMap<usize, Vec<Option<Ty>>>,
    /// Every name given to `move` (full), by the lowered offset of the name.
    pub moves: std::collections::BTreeSet<usize>,
    /// Every `parallel(...) for` loop (full), by the lowered offset of `for`.
    pub parallel_fors: std::collections::BTreeSet<usize>,
    /// The functions modules export, as this file reaches them: `plan.f`
    /// for `use tools.plan`, and `f` for `use tools.plan.{f}`.
    pub module_fns: BTreeMap<String, FnSig>,
    /// The interfaces, records and enums a module declares and this file
    /// uses: what the orphan rule (#38, `E1231`) does not let it `impl`
    /// together.
    pub foreign: std::collections::BTreeSet<String>,
    /// The prelude's standard interfaces this file has (#38): no file's own,
    /// so an `impl` of one is never an orphan.
    pub standard: std::collections::BTreeSet<String>,
    /// What `derive` generated, for `cigar explain --derive`: the type, the
    /// interface, and the generated function as CigScript.
    pub derived: Vec<(String, String, String)>,
    /// The file is lowered as a module of a program (#68): the `impl`s of
    /// the files that use it are not among `impls`, so a method picked by
    /// the value goes on to the program's dispatcher.
    pub module: bool,
    /// The functions of this file's `impl`s and default methods that stand
    /// in its own text (#68), each with its parameters. In a module they are
    /// inside the module's function, and the rest of the program reaches
    /// them through the program's table of them.
    pub impl_fns: Vec<(String, Vec<String>)>,
    /// The helpers this file's lowered text calls that a program holds once
    /// (#68): the names of [`crate::lower::SHARED`].
    pub shared: std::collections::BTreeSet<String>,
    /// The module that declares each record, enum and interface this file
    /// has from a module, by the name: the module's dotted name.
    pub origins: BTreeMap<String, String>,
    /// The modules this file uses itself, by the name of each one's function
    /// (`_cg_mod_tools_plan`).
    pub uses: std::collections::BTreeSet<String>,
    /// Every `pub stick` and `pub roll`, by the lowered offset of its
    /// keyword: a file that uses the module reads it, so it is used.
    pub public_bindings: std::collections::BTreeSet<usize>,
}

impl Program {
    /// Does the record or enum `name` carry `derive(Copy)` (#22 D3 (i))?
    pub fn is_copy(&self, name: &str) -> bool {
        let says = |d: &[(String, At)]| d.iter().any(|(i, _)| i == "Copy");
        self.records.get(name).is_some_and(|r| says(&r.derives))
            || self.enums.get(name).is_some_and(|e| says(&e.derives))
    }

    /// Is a value of type `t` a copy (#22 D3 (i)): a scalar, text, `null`,
    /// or a record or enum that carries `derive(Copy)`?
    pub fn copy_type(&self, t: &Ty) -> bool {
        match t {
            Ty::Null | Ty::Bool | Ty::Int | Ty::Float | Ty::Text | Ty::Path | Ty::Sized(_) => true,
            Ty::Record(n, _) | Ty::Enum(n, _) => self.is_copy(n),
            _ => false,
        }
    }
}

/// `t` with the type parameter `Self` replaced by `with`.
pub fn subst_self(t: &Ty, with: &Ty) -> Ty {
    let go = |x: &Ty| subst_self(x, with);
    match t {
        Ty::Param(p) if p == "Self" => with.clone(),
        Ty::List(a) => Ty::List(Box::new(go(a))),
        Ty::ListView(a) => Ty::ListView(Box::new(go(a))),
        Ty::Map(a) => Ty::Map(Box::new(go(a))),
        Ty::KeyMap(k, v) => Ty::KeyMap(Box::new(go(k)), Box::new(go(v))),
        Ty::Set(a) => Ty::Set(Box::new(go(a))),
        Ty::Opt(a) => Ty::Opt(Box::new(go(a))),
        Ty::Channel(a) => Ty::Channel(Box::new(go(a))),
        Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(go).collect(), Box::new(go(r))),
        Ty::Record(n, a) => Ty::Record(n.clone(), a.iter().map(go).collect()),
        Ty::Enum(n, a) => Ty::Enum(n.clone(), a.iter().map(go).collect()),
        o => o.clone(),
    }
}

/// The built-in `enum Result<T, E> { Ok(value: T), Err(error: E) }` (#2),
/// which every medium or full file has unless it declares a `Result` of
/// its own. `Ok(v)` and `Err(e)` are its variants, spelled bare.
pub fn result_decl() -> EnumDecl {
    EnumDecl {
        name: "Result".to_string(),
        generics: vec!["T".to_string(), "E".to_string()],
        derives: Vec::new(),
        variants: vec![
            Variant {
                name: "Ok".to_string(),
                fields: vec![("value".to_string(), Ty::Param("T".to_string()))],
                at: At::default(),
            },
            Variant {
                name: "Err".to_string(),
                fields: vec![("error".to_string(), Ty::Param("E".to_string()))],
                at: At::default(),
            },
        ],
        public: true,
        at: At::default(),
    }
}

/// The name of the lowered function that implements `method` of
/// `interface` for `ty` (a layer is an interface with one method).
pub fn impl_fn_name(interface: &str, ty: &Ty, method: &str) -> String {
    let t: String = ty
        .to_string()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("_cg_impl_{interface}_{t}_{method}")
}

/// Is `name` a built-in type's, which no record, enum or type parameter
/// may take (#70)? Where a file could declare one, every use of the name
/// still meant the built-in, and the two were told apart by nothing a
/// message could show. `Result` is the one a file may declare for itself.
pub fn is_builtin_type(name: &str) -> bool {
    name != "Result"
        && (BUILTIN_TYPES.iter().any(|(n, _)| *n == name)
            || SizedInt::ALL.iter().any(|(n, _)| *n == name))
}

/// The built-in type names, and what each means. Anything else that
/// starts with a capital letter is a record, an enum or a type parameter.
pub const BUILTIN_TYPES: &[(&str, &str)] = &[
    ("Any", "any value; checked where it meets a typed place"),
    ("Null", "null"),
    ("Bool", "true or false"),
    ("Int", "a 64-bit integer"),
    ("Float", "a 64-bit float"),
    ("Text", "text"),
    ("Path", "text that names a file or folder"),
    ("Bytes", "raw bytes (full)"),
    ("List", "List<T>: a list of T"),
    (
        "ListView",
        "ListView<T>: a list read through, never written (covariant)",
    ),
    (
        "Map",
        "Map<V> or Map<Text, V>: text keys to V; Map<K, V>: keys of a Hash + Eq type",
    ),
    ("Set", "Set<T>: values of a Hash + Eq type, each once"),
    ("Channel", "Channel<T>: a channel of T (full)"),
    (
        "Result",
        "Result<T, E>: Ok(T) or Err(E), unless the file declares its own",
    ),
];
