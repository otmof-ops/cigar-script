// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! A `.cigar` file, ready for a compiler (#7, otmof-ops/cig-compile#7).
//!
//! `cigcompile build x.cigar` checks the file as `cigar check` does and
//! compiles the CigScript it lowers to. This is the one call it makes: the
//! file in, the CigScript out, every error and warning rendered here the
//! way `cig check` renders them. It takes and returns plain types (strings,
//! booleans, [`Strength`]) so the compiler's own cigscript version does not
//! have to be the one cigar was built on.

use std::path::Path;

use cigscript::cli::Ctx;

use crate::check::{check_file_source, Kind};
use crate::features::Strength;

/// How diagnostics are shown: the flags `cigcompile` was given.
#[derive(Clone, Copy, Debug, Default)]
pub struct Render {
    pub json: bool,
    pub plain: bool,
    pub color: bool,
}

/// What a value is, as far as its tag at run time says: the types a
/// compiler can compare a value against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tag {
    /// `Int`, and every sized integer.
    Int,
    Float,
    Bool,
    /// `Text` and `Path`.
    Text,
    /// `List<T>`.
    List,
    /// `Map<V>`, and a record.
    Map,
}

/// What a [`TypeRow`] is the type of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum What {
    /// The value of the expression at the row's place.
    Expr,
    /// The parameter named at the row's place: parameter `index` of the
    /// function (`pull` or `pack`) that starts at `function`.
    Param { function: usize, index: usize },
    /// The `stick` named at the row's place, declared by the statement
    /// at `at`, whose value is the expression at `value` (its start and
    /// its end): what the name is, its value is.
    Stick { at: usize, value: (usize, usize) },
    /// The `roll` named at the row's place, declared by the statement
    /// at `at` with the value at `value`. A later assignment is not said
    /// here.
    Roll { at: usize, value: (usize, usize) },
    /// The variable of the `for` at `at`, named at the row's place.
    Loop { at: usize },
}

/// One thing the checker knows the type of: `start..end` are byte offsets
/// in [`Prepared::source`], and so is every offset in `what`.
///
/// A row is what the checker found, not a promise. Mild code, a value
/// that came through an `Any`, and a checker that is wrong can each put
/// another type there when the program runs, so a compiler takes a row as
/// a guess and compares the value's tag where the value is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeRow {
    pub start: usize,
    pub end: usize,
    pub what: What,
    pub tag: Tag,
}

/// A `.cigar` file that checked.
#[derive(Debug)]
pub struct Prepared {
    /// The CigScript to compile: what `cigar run` runs for this file.
    pub source: String,
    /// The strength it was checked at: the declaration, or `--strength`.
    pub strength: Strength,
    /// Each warning, rendered, for the caller to say (or keep to say again).
    pub warnings: Vec<String>,
    /// For a medium or full file, the body of the program's section
    /// `written` (cig's decision 0021): the file as written and where each
    /// place of `source` was written in it. A program that carries it
    /// shows a run-time error where the file was written, as `cigar run`
    /// does, whose programs carry the same section. `None` for a mild
    /// file, which is its own text.
    pub places: Option<Vec<u8>>,
    /// What the checker knows the type of in `source` (cig-script#339,
    /// step C3), in the order of their places: each expression, and each
    /// declared name (a parameter, a `stick`, a `roll`, a loop's variable),
    /// whose type is one a value's tag says ([`Tag`]). A `T?`, an `Any`
    /// and a type parameter have no row, and neither has anything whose
    /// text the lowering changed after the checker read it. For a mild
    /// file these are what the checker infers of it at medium, where that
    /// check has no error; none otherwise.
    pub types: Vec<TypeRow>,
}

/// Check the `.cigar` file at `path` (its text is `text`; `shown` is the
/// name to print) at `strength` (the declaration's, when none). On a check
/// that fails, every error is reported here and `Err(())` comes back.
#[allow(clippy::result_unit_err)]
pub fn prepare(
    path: &Path,
    shown: &str,
    text: &str,
    strength: Option<Strength>,
    render: Render,
) -> Result<Prepared, ()> {
    let checked = check_file_source(Kind::Cigar, text, strength, Some(path));
    if !checked.ok() {
        let ctx = Ctx {
            json: render.json,
            color: render.color,
            doctor: false,
            plain: render.plain || cigscript::cli::plain_by_env(),
        };
        if ctx.json {
            for d in &checked.errors {
                cigscript::cli::report(&ctx, d, Some(shown), Some(&checked.source_as_written));
            }
        } else {
            cigscript::cli::report_all(&ctx, &checked.errors, shown, &checked.source_as_written);
        }
        return Err(());
    }
    let warnings = checked
        .warnings
        .iter()
        .map(|w| {
            w.render(Some(shown), Some(&checked.source_as_written))
                .replacen("error[", "warning[", 1)
        })
        .collect();
    let places = checked.places();
    let types = match &checked.map {
        Some(map) => map.types.clone(),
        None => crate::check::inferred_of_mild(&checked.source_as_cigscript_saw_it, path),
    };
    Ok(Prepared {
        source: checked.source_as_cigscript_saw_it,
        strength: checked.strength,
        warnings,
        places,
        types,
    })
}
