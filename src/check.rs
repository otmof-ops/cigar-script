// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! Checking one file: the pipeline cigscript's `check` sits inside.
//!
//! A `.cig` file goes straight to cigscript's parse + check. A `.cigar`
//! file has its `strength` declaration read and blanked, and the blanked
//! source scanned for features above the effective strength. If the scan
//! finds anything, we stop there. A mild file then goes to cigscript as it
//! is. A medium or full file is lowered to CigScript (docs/LANGUAGE.md,
//! "How a file is checked and run"):
//!
//! 1. lowering rewrites its constructs in place, keeping every line;
//! 2. cig's parser reads the lowered text;
//! 3. the type checker and, at full, the ownership checker read cig's AST;
//! 4. what the types decided (layers, `impl`s, range checks) is applied;
//! 5. cig's own check reads the result, exactly as `cig check` would.
//!
//! Every diagnostic is reported where it is in the file as written.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cigscript::check::Report;
use cigscript::diagnostics::{Diagnostic, Kind as DK};
use cigscript::syntax::span::Span;

use crate::features::Strength;
use crate::lower::{self, shapes, Module};
use crate::{gate, own, resolve, strength, typeck, types};

pub use crate::typeck::lint::Deny;

/// Which language the file is: `.cig` is always mild CigScript; `.cigar`
/// has a declared strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cig,
    Cigar,
}

impl Kind {
    pub fn from_path(path: &Path) -> Option<Kind> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("cig") => Some(Kind::Cig),
            Some("cigar") => Some(Kind::Cigar),
            _ => None,
        }
    }
}

/// The outcome of a check: the effective strength, the CigScript cig
/// checks (and runs), the source as written, and all the diagnostics.
pub struct Checked {
    pub kind: Kind,
    pub strength: Strength,
    /// What cigscript saw: the file with its declaration blanked (mild), or
    /// lowered (medium and full). This is what `cigar run` runs.
    pub source_as_cigscript_saw_it: String,
    /// The file as written. Every diagnostic's span and line are measured
    /// against this.
    pub source_as_written: String,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
    /// What the deeper checker finds in a `.cig` file, which keeps
    /// CigScript's exact acceptance: each error it would give at strength
    /// medium, as a hint (issue #1). Always empty for a `.cigar` file.
    pub hints: Vec<Diagnostic>,
    /// The declarations and signatures lowering found (medium and full).
    pub program: types::Program,
    /// Where each place in `source_as_cigscript_saw_it` was written, when the
    /// file was lowered (medium and full).
    pub map: Option<SourceMap>,
}

/// From the CigScript a file was lowered to, back to the file as written.
pub struct SourceMap {
    lowered: lower::Lowered,
    resolved: crate::lower::edits::Applied,
    /// Which layer each `into` and `measure` chose.
    pub layers: Vec<typeck::LayerNote>,
    /// The file, or a module it uses, writes where the checker cannot follow
    /// the type: every run-time check is kept.
    pub keeps_checks: bool,
    /// A module's text with the proven checks left out, when it has one.
    open: Option<String>,
    /// What is proven of the functions a module exports.
    proven: std::collections::HashMap<String, types::Proven>,
    /// What the checker knows the type of, in the lowered text's offsets
    /// ([`crate::prepare::TypeRow`]).
    pub types: Vec<crate::prepare::TypeRow>,
}

impl SourceMap {
    /// The offset in the file as written that an offset in the lowered text
    /// came from; `None` for text appended after the file (declarations,
    /// modules, the prelude).
    pub fn original(&self, p: usize) -> Option<usize> {
        let l = self.resolved.original(p);
        (l < self.lowered.appended_at()).then(|| self.lowered.original(l))
    }

    /// [`SourceMap::original`] for an offset in the text the program's types
    /// were written for ([`types::Program`]): the lowered text before the
    /// checker's own edits.
    pub fn declared(&self, p: usize) -> Option<usize> {
        (p < self.lowered.appended_at()).then(|| self.lowered.original(p))
    }

    /// Was the text at an offset in the lowered text written in the file,
    /// rather than by the lowering?
    pub fn written(&self, p: usize) -> bool {
        self.resolved.copied(p) && self.lowered.copied(self.resolved.original(p))
    }
}

impl SourceMap {
    /// The map as a program carries it (cig's section `written`, its
    /// decision 0021): a row for each stretch of `lowered` that is the
    /// file's own text, that the lowering made in place of something in
    /// the file, or that it appended after the file. For every offset the
    /// rows answer what [`SourceMap::original`] and [`SourceMap::written`]
    /// answer, which is how they are made: each offset is asked, and a row
    /// lasts for as long as the answers go on as it says.
    pub fn rows(&self, lowered: &str) -> Vec<cigscript::written::Row> {
        use cigscript::written::{Kind, Row};
        let mut rows: Vec<Row> = Vec::new();
        // The row being made: where it starts, lowered and as written.
        let mut open: Option<(usize, usize, Kind)> = None;
        if u32::try_from(lowered.len()).is_err() {
            return rows;
        }
        for p in 0..=lowered.len() {
            let (o, kind) = match (self.original(p), self.written(p)) {
                (None, _) => (0, Kind::Appended),
                (Some(o), true) => (o, Kind::Copied),
                (Some(o), false) => (o, Kind::Made),
            };
            let goes_on = open.is_some_and(|(p0, o0, k0)| {
                k0 == kind
                    && match kind {
                        Kind::Appended => true,
                        Kind::Made => o == o0,
                        Kind::Copied => o == o0 + (p - p0),
                    }
            });
            if !goes_on {
                open = Some((p, o, kind));
                rows.push(Row {
                    lowered: p as u32,
                    written: u32::try_from(o).unwrap_or(u32::MAX),
                    kind,
                });
            }
        }
        rows
    }

    /// Every `within` block in the file as written.
    pub fn withins(&self) -> &[lower::WithinNote] {
        &self.lowered.withins
    }
}

impl Checked {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }

    /// Section `written`'s body for the program this file lowers to (cig's
    /// decision 0021): the file as written, and where each place of the
    /// lowered text was written in it. The program's runtime shows a
    /// run-time error there. `None` for a file that was not lowered, which
    /// runs its own text and needs no map.
    pub fn places(&self) -> Option<Vec<u8>> {
        let map = self.map.as_ref()?;
        let body = cigscript::written::encode(
            &map.rows(&self.source_as_cigscript_saw_it),
            &self.source_as_written,
        );
        debug_assert!(
            body.is_ok(),
            "the lowering's map is not one cig reads: {body:?}"
        );
        body.ok()
    }
}

/// Check one file that has no path: its modules cannot be found.
///
/// `source` is the file's whole content. `kind` is which language the
/// file is. `override_strength`, when set, forces the effective strength
/// (for `--strength X`); a `.cig` file ignores it, because `.cig` is
/// always mild.
pub fn check_source(kind: Kind, source: &str, override_strength: Option<Strength>) -> Checked {
    check_file_source(kind, source, override_strength, None)
}

/// Check one file, read from `file`: its modules are found from its folder.
pub fn check_file_source(
    kind: Kind,
    source: &str,
    override_strength: Option<Strength>,
    file: Option<&Path>,
) -> Checked {
    check_file_source_deny(kind, source, override_strength, file, Deny::default())
}

/// For the tests of the checks at boundaries (otmof-ops/cig-compile#34):
/// the file checked as [`check_file_source`] checks it, with every run-time
/// check the checker proved kept in the text it gives, as a check that
/// coughs `E1299 a check that was left out would have failed` if it ever
/// does. A program that runs the same under both, and never coughs it, had
/// nothing wrongly left out. Nothing in `cigar` calls this.
#[doc(hidden)]
pub fn check_file_source_audit(source: &str, file: Option<&Path>) -> Checked {
    check_with(Kind::Cigar, source, None, file, Deny::default(), true)
}

/// `check_file_source`, with some warnings denied (`--deny any`,
/// `--deny warnings`): a `.cig` file is never held to them.
pub fn check_file_source_deny(
    kind: Kind,
    source: &str,
    override_strength: Option<Strength>,
    file: Option<&Path>,
    deny: Deny,
) -> Checked {
    check_with(kind, source, override_strength, file, deny, false)
}

fn check_with(
    kind: Kind,
    source: &str,
    override_strength: Option<Strength>,
    file: Option<&Path>,
    deny: Deny,
    audit: bool,
) -> Checked {
    let modules = RefCell::new(BTreeMap::new());
    let root = file.map(|f| match f.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    });
    let name = file
        .and_then(|f| f.file_stem())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "this file".to_string());
    let env = Env {
        file,
        root: root.as_deref(),
        stack: Vec::new(),
        modules: &modules,
        name,
        // A `.cig` file is never held to a warning (#1): its deeper check
        // is a hint, and the file is not judged by what is denied.
        deny: if kind == Kind::Cig {
            Deny::default()
        } else {
            deny
        },
        module: false,
        audit,
        open: true,
    };
    match kind {
        Kind::Cig => check_cig(source, &env),
        Kind::Cigar => check_cigar(source, override_strength, &env),
    }
}

/// Where a file sits in the program being checked.
struct Env<'a> {
    file: Option<&'a Path>,
    root: Option<&'a Path>,
    stack: Vec<(String, PathBuf)>,
    modules: &'a RefCell<BTreeMap<String, Module>>,
    name: String,
    deny: Deny,
    /// The file is a module of the program being checked, not the program.
    module: bool,
    /// For the tests: keep each check the checker proved, as one that coughs
    /// `E1299` if it fails.
    audit: bool,
    /// Modules give their text with the proven checks left out.
    open: bool,
}

/// What a check that was left out coughs when the audit runs it and it
/// fails. `E1299` is a code for the tests of the checker: no released
/// program carries this text.
const LEFT_OUT: &str = "\npull _cg_left_out(v, d, w) { snuff {code: \"E1299\", message: \"E1299 a check that was left out would have failed: \" + w + \" should be \" + _cg_tname(d) + \" and is \" + _cg_what(v)} }\n";

/// What a `.cig` file says in a hint, ahead of what the deeper checker said.
pub const HINT_PREFIX: &str = "this would be an error at strength medium: ";

fn check_cig(source: &str, env: &Env) -> Checked {
    let (errors, warnings) = parse_and_check(source);
    let hints = medium_hints(source, &errors, env);
    Checked {
        kind: Kind::Cig,
        strength: Strength::Mild,
        source_as_cigscript_saw_it: source.to_string(),
        source_as_written: source.to_string(),
        errors,
        warnings,
        hints,
        program: types::Program::default(),
        map: None,
    }
}

/// A `.cig` file never gets a new error (issue #1): the file is checked
/// again as medium CigarScript, and each error that finds, which CigScript
/// did not give, comes back as a hint at the place it is. The file is not
/// changed by it, and what runs is what `cig run` runs.
fn medium_hints(source: &str, mild_errors: &[Diagnostic], env: &Env) -> Vec<Diagnostic> {
    // A file CigScript cannot read has its error already; nothing deeper to say.
    if !mild_errors.is_empty() {
        return Vec::new();
    }
    let deeper = check_cigar(source, Some(Strength::Medium), env);
    deeper
        .errors
        .into_iter()
        .map(|mut d| {
            d.message = format!("{HINT_PREFIX}{}", d.message);
            d
        })
        .collect()
}

fn check_cigar(source: &str, override_strength: Option<Strength>, env: &Env) -> Checked {
    let done = |strength, text: String, mut errors: Vec<Diagnostic>, warnings, program, map| {
        // One list in the order the findings sit in the file: a late
        // declaration's E1103 among the features it came after.
        errors.sort_by_key(|d: &Diagnostic| (d.line.unwrap_or(0), d.col.unwrap_or(0)));
        Checked {
            kind: Kind::Cigar,
            strength,
            source_as_cigscript_saw_it: text,
            source_as_written: source.to_string(),
            errors,
            warnings,
            hints: Vec::new(),
            program,
            map,
        }
    };
    // Reading the declaration can itself fail at lex time; a lex error
    // is reported as the only finding.
    let open = crate::phases::begin();
    let read = strength::read(source);
    open.end("lex");
    let decl = match read {
        Ok(d) => d,
        Err(d) => {
            return done(
                Strength::Mild,
                source.to_string(),
                vec![d],
                Vec::new(),
                Default::default(),
                None,
            )
        }
    };
    let effective = override_strength.unwrap_or(decl.strength);
    // Any E1103 the reader raised comes first (they are at the top of
    // the file by definition).
    let mut errors = decl.errors;
    // What the gate warns of (W1234) goes with the file wherever it ends.
    let mut gate_warnings = Vec::new();
    // A mild file may `use` a module (#7, DECISIONS 20): the module is
    // checked at its own strength, and what the file passes it is checked
    // when it runs. `use` is the one medium word a mild file may write.
    let mut mild_uses_modules = false;
    let open = crate::phases::begin();
    let scanned = gate::scan_all(&decl.blanked, effective);
    open.end("gate");
    match scanned {
        Ok(found) => {
            for d in found.errors {
                if effective == Strength::Mild && is_modules_finding(&d) {
                    mild_uses_modules = true;
                } else {
                    errors.push(d);
                }
            }
            gate_warnings = placed(found.warnings, source);
        }
        Err(d) => errors.push(d),
    }
    if !errors.is_empty() {
        return done(
            effective,
            decl.blanked,
            errors,
            gate_warnings,
            Default::default(),
            None,
        );
    }
    if effective == Strength::Mild && !mild_uses_modules {
        // Mild is CigScript: the blanked source goes to cig as it is.
        let (errors, mut warnings) = crate::phases::phase("cig", || parse_and_check(&decl.blanked));
        warnings.extend(gate_warnings);
        warnings.sort_by_key(|d: &Diagnostic| (d.line.unwrap_or(0), d.col.unwrap_or(0)));
        return done(
            effective,
            decl.blanked,
            errors,
            warnings,
            Default::default(),
            None,
        );
    }

    // 1. Lower.
    let opts = lower::Options {
        strength: effective,
        file: env.file,
        root: env.root,
        stack: env.stack.clone(),
        modules: env.modules,
        name: env.name.clone(),
        compile: &compile_module,
        open: env.open,
        audit: env.audit,
        module: env.module,
    };
    let lowered = crate::phases::phase("lower", || lower::lower(&decl.blanked, &opts));
    if !lowered.diags.is_empty() {
        let errors = placed(lowered.diags, source);
        return done(
            effective,
            lowered.text,
            errors,
            Vec::new(),
            lowered.program,
            None,
        );
    }
    let program = lowered.program.clone();

    // 2. cig reads the lowered text.
    let open = crate::phases::begin();
    let parsed = cigscript::syntax::parse(&lowered.text);
    open.end("cig");
    let ast = match parsed {
        Ok(a) => a,
        Err(d) => {
            let late = d.span.is_some_and(|s| s.start >= lowered.appended_at());
            let d = mapped(d, &|p| lowered.original(p));
            let d = if late { internal(d) } else { d };
            return done(
                effective,
                lowered.text,
                placed(vec![d], source),
                Vec::new(),
                program,
                None,
            );
        }
    };

    // 3. Types and ownership.
    let original = |p: usize| lowered.original(p);
    let out = crate::phases::phase("typeck", || {
        typeck::check_all_strength(
            &ast,
            &lowered.program,
            &original,
            source,
            &lowered.text,
            Some(effective),
        )
    });
    let mut errors = out.errors;
    let mut warnings = out.warnings;
    let parts = out.parts;
    // A `roll` nobody typed that became `Any` (#22 L1), for the names the
    // file itself declares: what the lowering writes is not the file's.
    for (at, d) in out.any_rolls {
        if !lowered.copied(at) {
            continue;
        }
        if effective == Strength::Full || env.deny.any {
            errors.push(d);
        } else if effective == Strength::Medium {
            warnings.push(d);
        }
    }
    // What a strict checker says that is not a type error (#22, L1-L4).
    let written = |p: usize| lowered.copied(p);
    let found = crate::phases::phase("typeck", || {
        typeck::lint::run(
            &ast,
            &lowered.program,
            &lowered.text,
            effective,
            env.deny,
            &original,
            &written,
        )
    });
    errors.extend(found.errors);
    warnings.extend(found.warnings);
    if effective == Strength::Full {
        errors.extend(crate::phases::phase("own", || {
            own::check(&ast, &lowered.program, &original, &parts)
        }));
    } else if effective == Strength::Medium && own::crosses(&lowered.program) {
        // A medium file's calls into full functions (#22 D3).
        errors.extend(crate::phases::phase("own", || {
            own::boundary(&ast, &lowered.program, &original)
        }));
    }

    // 4. What the types decided. A check the checker proved is left out only
    // when the whole program is checked code that writes nothing the checker
    // cannot follow: otherwise a typed list may hold what its type does not
    // say, and every check stays where it was.
    // A write the checker cannot follow counts where the file wrote it.
    let unsafe_write = out.unsafe_at.iter().any(|at| *at < lowered.appended_at());
    // Nor when a check would stay that looks for the end of a value which may
    // have none.
    let no_end = || {
        let endless = shapes::endless(&lowered.program);
        !endless.is_empty() && {
            let mut rs = out.resolutions.clone();
            rs.extend(out.elide.iter().cloned());
            let text = resolve::apply(&lowered.text, &rs).text;
            let own = text.split(lower::APPENDED_MARK).next();
            own.is_some_and(|own| shapes::tests_endless(&lowered.program, own))
        }
    };
    let own_keeps = out.keeps_checks || unsafe_write || no_end();
    let keeps_checks = own_keeps
        || effective == Strength::Mild
        || env
            .modules
            .borrow()
            .values()
            .any(|m| m.mild || m.keeps_checks);
    if keeps_checks && env.open && !env.module && !env.modules.borrow().is_empty() {
        // The modules gave their text with checks left out, and the program
        // keeps every check: once more, with theirs kept too.
        let kept = Env {
            file: env.file,
            root: env.root,
            stack: env.stack.clone(),
            modules: env.modules,
            name: env.name.clone(),
            deny: env.deny,
            module: false,
            audit: env.audit,
            open: false,
        };
        return check_cigar(source, override_strength, &kept);
    }
    let mut resolutions = out.resolutions;
    // A module's text is the one with every check, and beside it the one
    // with the proven checks left out, for a program that keeps none.
    let opened = (env.module && !own_keeps).then(|| {
        let mut rs = resolutions.clone();
        rs.extend(if env.audit {
            out.audit.clone()
        } else {
            out.elide.clone()
        });
        resolve::apply(&lowered.text, &rs).text
    });
    if !keeps_checks && !env.module {
        resolutions.extend(if env.audit { out.audit } else { out.elide });
        // The records put together here, and in the modules that are part of
        // this text.
        let here = |f: &str| {
            let made = resolutions.iter().any(|r| match r {
                typeck::Resolution::Rename { text, .. } => text == f,
                _ => false,
            });
            made || lowered.text.contains(&format!("{f}("))
        };
        let put = shapes::put_together(&lowered.program, here);
        if !put.is_empty() {
            resolutions.push(typeck::Resolution::Insert {
                at: lowered.text.len(),
                text: put,
            });
        }
    } else {
        // Every check stays: the ones the checker would have left out too.
        resolutions.extend(out.kept);
    }
    let applied = crate::phases::phase("typeck", || resolve::apply(&lowered.text, &resolutions));
    let mut text = applied.text.clone();
    if env.audit {
        // After everything else, so no place in the text moves.
        text.push_str(LEFT_OUT);
        // The checks that were left out come back, and one of a value that may
        // have no end goes by its name.
        for name in shapes::endless(&lowered.program) {
            let is = match lowered.program.records.contains_key(name) {
                true => "_cg_is_record",
                false => "_cg_is_enum",
            };
            let head = |of: &str| format!("pull _cg_{of}_{name}(v, a) {{");
            text = text.replace(&head("in"), &head("no"));
            text.push_str(&format!("{} snuff {is}(v, \"{name}\") }}\n", head("in")));
        }
    }

    // The value of each `stick` and `roll` of the text that will run, by
    // its statement: read from cig's own tree of it, below.
    let mut declared_values = std::collections::HashMap::new();

    // 5. cig's own check, of what will run.
    let back = |p: usize| lowered.original(applied.original(p));
    let appended = |p: usize| applied.original(p) >= lowered.appended_at();
    let open = crate::phases::begin();
    let parsed = cigscript::syntax::parse(&text);
    open.end("cig");
    match parsed {
        Err(d) => {
            let at = d.span.map(|s| s.start).unwrap_or(0);
            let d = mapped(d, &back);
            errors.push(if appended(at) { internal(d) } else { d });
        }
        Ok(ast2) => {
            declared_values = typeck::known::values(&ast2);
            let rep: Report = crate::phases::phase("cig", || cigscript::check::check(&ast2, &[]));
            let modules_failed = env.modules.borrow().values().any(|m| !m.errors.is_empty());
            for d in rep.errors {
                let at = d.span.map(|s| s.start);
                match at {
                    // In the appended text: a module's (reported as its
                    // own), or the lowering's, which is a bug.
                    Some(p) if appended(p) => {
                        // A file the checker refused already (two `impl`s
                        // of one name, `E1231`) can make cig refuse what was
                        // appended for it: that is the same fault, not a bug.
                        if !modules_failed && errors.is_empty() {
                            errors.push(internal(mapped(d, &back)));
                        }
                    }
                    _ => {
                        let d = mapped(d, &back);
                        // cig and CigarScript can see the same fault (an
                        // assignment to a stick): report it once, as ours.
                        let start = d.span.map(|s| s.start);
                        if !errors
                            .iter()
                            .any(|e| e.span.map(|s| s.start) == start && start.is_some())
                        {
                            errors.push(d);
                        }
                    }
                }
            }
            for w in rep.warnings {
                // A warning about text the lowering wrote is CigarScript's
                // to give (it gives its own, where it applies).
                let generated = w.span.is_some_and(|s| {
                    appended(s.start)
                        || !applied.copied(s.start)
                        || !lowered.copied(applied.original(s.start))
                });
                if !generated {
                    warnings.push(mapped(w, &back));
                }
            }
        }
    }
    let mut errors = placed(errors, source);
    let mut warnings = placed(warnings, source);
    warnings.extend(gate_warnings);
    if env.deny.warnings {
        // `--deny warnings`: what would only be said is an error.
        for mut w in warnings.drain(..) {
            let note = "an error because of --deny warnings";
            w.hint = Some(match w.hint.take() {
                Some(h) => format!("{h} ({note})"),
                None => note.to_string(),
            });
            errors.push(w);
        }
    }
    warnings.sort_by_key(|d: &Diagnostic| (d.line.unwrap_or(0), d.col.unwrap_or(0)));
    // What the checker knows, where the text that runs still has it. A
    // check that was still widening a `roll` when it stopped is not sure.
    let types = if out.settled {
        type_rows(&out.known, &lowered.text, &applied, &declared_values)
    } else {
        Vec::new()
    };
    let map = SourceMap {
        lowered,
        resolved: applied,
        layers: out.layers,
        keeps_checks,
        open: opened,
        proven: out.proven,
        types,
    };
    done(effective, text, errors, warnings, program, Some(map))
}

/// The type a value's tag says, for the types that have one.
fn tag_of(t: &types::Ty) -> Option<crate::prepare::Tag> {
    use crate::prepare::Tag;
    use types::Ty;
    match t {
        Ty::Int | Ty::Sized(_) => Some(Tag::Int),
        Ty::Float => Some(Tag::Float),
        Ty::Bool => Some(Tag::Bool),
        Ty::Text | Ty::Path => Some(Tag::Text),
        Ty::List(_) => Some(Tag::List),
        Ty::Map(_) | Ty::Record(..) => Some(Tag::Map),
        _ => None,
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word that starts at `at`.
fn word_at(text: &str, at: usize) -> Option<(usize, usize)> {
    let rest = text.get(at..)?;
    let len = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
    (len > 0).then_some((at, at + len))
}

/// The first place at or after `at` that is not blank.
fn past_blank(text: &str, at: usize) -> Option<usize> {
    let rest = text.get(at..)?;
    Some(
        at + rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len()),
    )
}

/// The name a statement that starts with `keyword` at `at` declares:
/// the word after it.
fn name_after(text: &str, at: usize, keyword: &str) -> Option<(usize, usize)> {
    let (_, end) = word_at(text, at).filter(|(s, e)| &text[*s..*e] == keyword)?;
    let from = past_blank(text, end).filter(|from| *from > end)?;
    word_at(text, from)
}

/// Parameter `index` of the function that starts at `at` (`pull name(a,
/// b)`, `pack(a, b)`): a word between the commas of its first parentheses.
fn param_at(text: &str, at: usize, index: usize) -> Option<(usize, usize)> {
    let (_, mut end) =
        word_at(text, at).filter(|(s, e)| matches!(&text[*s..*e], "pull" | "pack"))?;
    if &text[at..end] == "pull" {
        let from = past_blank(text, end)?;
        end = word_at(text, from)?.1;
    }
    let mut at = past_blank(text, end)?;
    if !text[at..].starts_with('(') {
        return None;
    }
    at += 1;
    for n in 0.. {
        let from = past_blank(text, at)?;
        let (s, e) = word_at(text, from)?;
        if n == index {
            return Some((s, e));
        }
        let next = past_blank(text, e)?;
        if !text[next..].starts_with(',') {
            return None;
        }
        at = next + 1;
    }
    None
}

/// What the checker knows the type of ([`typeck::known`]), as rows in the
/// offsets of the text that runs. The checker read `read`, the lowered
/// text, and `applied` is that text with the rewrites the types decided.
/// A row is kept where its text was copied from one to the other whole:
/// the same bytes, at the place its first and its last byte moved to.
/// Anything else is left out, never guessed at.
///
/// `values` is the value of each `stick` and `roll` of the text that runs,
/// by where its statement starts ([`typeck::known::values`]): a declared
/// name's row says where its value is, and has none where the statement
/// is not found there.
fn type_rows(
    known: &typeck::known::Known,
    read: &str,
    applied: &crate::lower::edits::Applied,
    values: &std::collections::HashMap<usize, (usize, usize)>,
) -> Vec<crate::prepare::TypeRow> {
    use crate::prepare::{TypeRow, What};
    use typeck::known::Name;
    let moved = |start: usize, end: usize| -> Option<(usize, usize)> {
        let text = read.get(start..end).filter(|t| !t.is_empty())?;
        let to = applied.lowered(start)?;
        let last = applied.lowered(end - 1)?;
        (last + 1 == to + text.len() && applied.text.get(to..last + 1) == Some(text))
            .then_some((to, last + 1))
    };
    // A statement or a function is named by where it starts.
    let starts = |at: usize| applied.lowered(at);
    let declared = |at: usize| {
        let at = starts(at)?;
        Some((at, *values.get(&at)?))
    };
    let mut rows = Vec::new();
    for ((start, end), ty) in known.exprs() {
        if let (Some(tag), Some((start, end))) = (tag_of(ty), moved(start, end)) {
            rows.push(TypeRow {
                start,
                end,
                what: What::Expr,
                tag,
            });
        }
    }
    for (what, name, ty) in known.names() {
        let Some(tag) = tag_of(ty) else {
            continue;
        };
        let found = match what {
            Name::Param { function, index } => param_at(read, function, index).and_then(|at| {
                Some((
                    at,
                    What::Param {
                        function: starts(function)?,
                        index,
                    },
                ))
            }),
            Name::Stick { at } => name_after(read, at, "stick").and_then(|n| {
                let (at, value) = declared(at)?;
                Some((n, What::Stick { at, value }))
            }),
            Name::Roll { at } => name_after(read, at, "roll").and_then(|n| {
                let (at, value) = declared(at)?;
                Some((n, What::Roll { at, value }))
            }),
            Name::Loop { at } => {
                name_after(read, at, "for").and_then(|n| Some((n, What::Loop { at: starts(at)? })))
            }
        };
        let Some(((start, end), what)) = found else {
            continue;
        };
        if read.get(start..end) != Some(name) {
            continue;
        }
        if let Some((start, end)) = moved(start, end) {
            rows.push(TypeRow {
                start,
                end,
                what,
                tag,
            });
        }
    }
    rows.sort();
    rows.dedup();
    rows
}

/// What the checker infers of a mild file, in the offsets of `text`, the
/// mild text that runs. A mild file is not lowered, so the checker never
/// reads it; for a compiler it is checked once more as medium, as a
/// `.cig` file is for its hints. Where that check has no error, each row
/// of it whose text is the file's own, unchanged, is kept at its place in
/// the file. With an error, or for a file that uses modules, there are
/// none.
pub fn inferred_of_mild(text: &str, file: &Path) -> Vec<crate::prepare::TypeRow> {
    use crate::prepare::{TypeRow, What};
    let deeper = check_file_source(Kind::Cigar, text, Some(Strength::Medium), Some(file));
    let (true, Some(map)) = (deeper.ok(), deeper.map.as_ref()) else {
        return Vec::new();
    };
    let lowered = &deeper.source_as_cigscript_saw_it;
    // A place of the lowered text, in the file: only where the lowering
    // copied it.
    let back = |p: usize| map.original(p).filter(|_| map.written(p));
    let moved = |start: usize, end: usize| -> Option<(usize, usize)> {
        let t = lowered.get(start..end).filter(|t| !t.is_empty())?;
        let to = back(start)?;
        let last = back(end - 1)?;
        (last + 1 == to + t.len() && text.get(to..last + 1) == Some(t)).then_some((to, last + 1))
    };
    let mut rows: Vec<TypeRow> = map
        .types
        .iter()
        .filter_map(|r| {
            let (start, end) = moved(r.start, r.end)?;
            let what = match r.what {
                What::Expr => What::Expr,
                What::Param { function, index } => What::Param {
                    function: back(function)?,
                    index,
                },
                What::Stick { at, value } => What::Stick {
                    at: back(at)?,
                    value: moved(value.0, value.1)?,
                },
                What::Roll { at, value } => What::Roll {
                    at: back(at)?,
                    value: moved(value.0, value.1)?,
                },
                What::Loop { at } => What::Loop { at: back(at)? },
            };
            Some(TypeRow {
                start,
                end,
                what,
                tag: r.tag,
            })
        })
        .collect();
    rows.sort();
    rows.dedup();
    rows
}

/// Is this the gate's finding for the word `use`? A mild file may write
/// it (modules mix across strengths), so the finding is not an error there.
fn is_modules_finding(d: &Diagnostic) -> bool {
    use crate::features::{Detect, FEATURES};
    d.code == "E1101"
        && FEATURES
            .iter()
            .filter(|f| matches!(f.detect, Detect::Word("use")))
            .any(|f| d.message.starts_with(&format!("using {} needs", f.name)))
}

/// Compile a module: what `use` needs from it. Its errors are its own,
/// measured against its own file.
fn compile_module(path: &Path, name: &str, src: &str, opts: &lower::Options) -> Module {
    let env = Env {
        file: Some(path),
        root: opts.root,
        stack: opts.stack.clone(),
        modules: opts.modules,
        name: name.to_string(),
        deny: Deny::default(),
        module: true,
        audit: opts.audit,
        open: opts.open,
    };
    let c = check_cigar(src, None, &env);
    let text = &c.source_as_cigscript_saw_it;
    let (body, decls) = match (
        text.find(lower::APPENDED_MARK),
        text.find(lower::PROGRAM_MARK),
    ) {
        (Some(a), Some(p)) if a <= p => (
            text[..a].to_string(),
            text[a + lower::APPENDED_MARK.len()..p].to_string(),
        ),
        _ => (text.clone(), String::new()),
    };
    let (mut exports, declared) = lower::module_names(src, &c.program);
    for (name, export) in &mut exports {
        let map = c.map.as_ref();
        if let lower::Export::Function(sig) = export {
            sig.proven = map
                .and_then(|m| m.proven.get(name))
                .cloned()
                .unwrap_or_default();
            sig.proven.endless = map
                .and_then(|m| m.open.as_deref())
                .is_some_and(|text| shapes::door_is_endless(&c.program, text, name));
        }
    }
    let parts = |text: &str| match (
        text.find(lower::APPENDED_MARK),
        text.find(lower::PROGRAM_MARK),
    ) {
        (Some(a), Some(p)) if a <= p => (
            text[..a].to_string(),
            text[a + lower::APPENDED_MARK.len()..p].to_string(),
        ),
        _ => (text.to_string(), String::new()),
    };
    let open = c
        .map
        .as_ref()
        .and_then(|m| m.open.as_deref())
        .filter(|_| c.errors.is_empty())
        .map(parts);
    Module {
        name: name.to_string(),
        path: path.to_path_buf(),
        body,
        decls,
        program: c.program,
        exports,
        declared,
        errors: c.errors,
        mild: c.strength == Strength::Mild,
        keeps_checks: c.map.as_ref().is_none_or(|m| m.keeps_checks),
        open,
    }
}

fn parse_and_check(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    match cigscript::syntax::parse(source) {
        Ok(program) => {
            let rep: Report = cigscript::check::check(&program, &[]);
            (rep.errors, rep.warnings)
        }
        Err(d) => (vec![d], Vec::new()),
    }
}

/// A diagnostic's span moved from the text cig read to the file as written.
fn mapped(mut d: Diagnostic, back: &dyn Fn(usize) -> usize) -> Diagnostic {
    if let Some(s) = d.span {
        let (a, b) = (back(s.start), back(s.end));
        d.span = Some(Span::new(a, b.max(a), s.line, s.col));
    }
    d
}

/// Where a bug in cigar is reported. When `ciginstaller` has a `bug`
/// command, `ciginstaller bug cigar` becomes the way and this stays the
/// fallback.
pub const ISSUES_URL: &str = "https://github.com/otmof-ops/cigar-script/issues";

/// cig refused CigScript the lowering made: a bug in CigarScript, said so.
fn internal(d: Diagnostic) -> Diagnostic {
    let mut i = Diagnostic::new(
        DK::Internal,
        format!(
            "CigarScript lowered this file into CigScript that cig refuses ({} {}): a bug in cigar, please report it at {ISSUES_URL}",
            d.code, d.message
        ),
    )
    .with_hint("report it at the issues page above, with the file and this message");
    i.code = "E1104";
    i.span = d.span;
    i.line = d.line;
    i.col = d.col;
    i
}

/// Every diagnostic's line and column, from its span in the file as written.
fn placed(mut ds: Vec<Diagnostic>, source: &str) -> Vec<Diagnostic> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    for d in ds.iter_mut() {
        if let Some(s) = d.span {
            let start = s.start.min(source.len());
            let line = starts.partition_point(|&b| b <= start);
            let from = starts[line - 1];
            let col = source
                .get(from..start)
                .map(|t| t.chars().count())
                .unwrap_or(0)
                + 1;
            d.span = Some(Span::new(
                start,
                s.end.min(source.len()).max(start),
                line as u32,
                col as u32,
            ));
            d.line = Some(line as u32);
            d.col = Some(col as u32);
        }
    }
    ds
}

#[cfg(test)]
mod type_row_tests {
    use super::*;
    use crate::lower::edits::Edits;
    use crate::prepare::{Tag, What};
    use crate::typeck::known::Known;

    /// A row is kept where its text was copied whole, at the place it
    /// moved to; text an edit changed, in whole or at one end, has no row.
    #[test]
    fn a_row_follows_copied_text_and_is_dropped_where_an_edit_changed_it() {
        let read = "exhale xs[0] + y\n";
        let place = |needle: &str| {
            let s = read.find(needle).unwrap();
            (s, s + needle.len())
        };
        let mut known = Known::default();
        for needle in ["xs[0]", "y", "xs[0] + y", "xs"] {
            let (s, e) = place(needle);
            known.expr(s, e, &types::Ty::Int);
        }
        // Nothing changed: every row, where it was.
        let none = std::collections::HashMap::new();
        let same = type_rows(&known, read, &Edits::default().apply(read), &none);
        assert_eq!(same.len(), 4);
        assert!(same
            .iter()
            .all(|r| r.what == What::Expr && r.tag == Tag::Int));
        // A wrapper opened before `xs` and `y` replaced.
        let mut edits = Edits::default();
        let (xs, _) = place("xs[0]");
        let (y, y_end) = place("y");
        edits.open(xs, "_cg_w(");
        edits.replace(y, y_end, "_cg_get(y)");
        let applied = edits.apply(read);
        assert_eq!(applied.text, "exhale _cg_w(xs[0] + _cg_get(y)\n");
        let rows = type_rows(&known, read, &applied, &none);
        let texts: Vec<&str> = rows.iter().map(|r| &applied.text[r.start..r.end]).collect();
        assert_eq!(texts, ["xs", "xs[0]"], "{rows:?}");
        // An expression seen as two types is of neither.
        known.expr(xs, xs + 2, &types::Ty::Float);
        let rows = type_rows(&known, read, &Edits::default().apply(read), &none);
        assert!(
            !rows.iter().any(|r| (r.start, r.end) == (xs, xs + 2)),
            "{rows:?}"
        );
    }

    #[test]
    fn a_declared_name_is_found_in_the_text_or_left_out() {
        let text = "pull add(a, b) { snuff a }\nstick f = pack(x) => x\nstick n = 1\nroll  m = 2\nfor it in [1] { exhale it }\n";
        let word = |s: Option<(usize, usize)>| s.map(|(a, b)| &text[a..b]);
        assert_eq!(word(param_at(text, 0, 0)), Some("a"));
        assert_eq!(word(param_at(text, 0, 1)), Some("b"));
        assert_eq!(param_at(text, 0, 2), None);
        let pack = text.find("pack").unwrap();
        assert_eq!(word(param_at(text, pack, 0)), Some("x"));
        assert_eq!(param_at(text, pack + 1, 0), None);
        let stick = text.find("stick n").unwrap();
        assert_eq!(word(name_after(text, stick, "stick")), Some("n"));
        assert_eq!(name_after(text, stick, "roll"), None);
        let roll = text.find("roll").unwrap();
        assert_eq!(word(name_after(text, roll, "roll")), Some("m"));
        let looped = text.find("for").unwrap();
        assert_eq!(word(name_after(text, looped, "for")), Some("it"));
    }
}
