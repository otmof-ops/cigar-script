// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! `cigar run`: check a file, then run what it lowers to as a cig program.
//!
//! A cig program (cig's docs/PROGRAMS.md) is cig's runtime with a script
//! appended, the way cigcompile builds one: it runs exactly as `cig run`
//! would run the script, with plans, journals, rollback and run records,
//! and a run-time error names the file and line it came from. `cigar`
//! carries cig's runtime, so the program is `cigar` itself with the lowered
//! script appended; it is kept in cigar's cache, named by its content, so
//! running the same file again starts at once.
//!
//! A medium or full file is lowered, and its program carries the file as
//! written with the lowering's map (the program's section `written`): the
//! program itself shows a run-time error where the file was written, and
//! its output goes to the terminal as it is.

use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use cigscript::cli::Ctx;
use cigscript::diagnostics::usage;
use cigscript::program::{Build, Encoding, Section, Stage};

use crate::check::{check_file_source, Kind as FileKind};
use crate::cli::exit;
use crate::features::Strength;

/// What `cigar run` was asked for, besides the file.
#[derive(Default)]
pub struct RunFlags {
    pub dry_run: bool,
    pub no_rollback: bool,
    pub max_steps: Option<u64>,
    pub strength: Option<Strength>,
    /// The script's own arguments (`args` in the script).
    pub args: Vec<String>,
}

/// How many built programs the cache keeps.
const KEEP: usize = 12;

/// Check `path`; when it checks, run it.
pub fn run_file(ctx: &Ctx, path: &Path, f: &RunFlags) -> i32 {
    let Some(kind) = FileKind::from_path(path) else {
        let d = usage(format!("{}: not a .cig or .cigar file", path.display()))
            .code("E800")
            .with_hint("name a .cig script or a .cigar file");
        cigscript::cli::report(ctx, &d, None, None);
        return exit::USAGE;
    };
    let source = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            let d = usage(format!("cannot read {}: {e}", path.display()))
                .code("E801")
                .with_hint("name a file you can read");
            cigscript::cli::report(ctx, &d, None, None);
            return exit::USAGE;
        }
    };
    let strength = if kind == FileKind::Cig {
        None
    } else {
        f.strength
    };
    let checked = check_file_source(kind, &source, strength, Some(path));
    let name = path.to_string_lossy().to_string();
    if !checked.ok() {
        if ctx.json {
            for d in &checked.errors {
                cigscript::cli::report(ctx, d, Some(&name), Some(&checked.source_as_written));
            }
        } else {
            cigscript::cli::report_all(ctx, &checked.errors, &name, &checked.source_as_written);
        }
        return exit::CHECK;
    }
    if !ctx.json {
        for w in &checked.warnings {
            eprint!(
                "{}",
                ctx.yellow(
                    &w.render(Some(&name), Some(&checked.source_as_written))
                        .replacen("error[", "warning[", 1)
                )
            );
        }
    }
    if !ctx.json {
        // Under --json the program's own output owns stdout.
        crate::cli::report_hints(ctx, &name, &checked);
    }
    if kind == FileKind::Cigar && checked.strength == Strength::Full {
        let root = crate::experience::project_root(path);
        let said = crate::experience::confirm_full(
            &crate::experience::Dirs::from_env(),
            &root,
            crate::experience::interactive(),
            &mut io::stdin().lock(),
            &mut io::stderr(),
        );
        if said == crate::experience::Outcome::Declined {
            return exit::USAGE;
        }
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| cigscript::program::good_name(s))
        .unwrap_or_else(|| "script".to_string());
    let mut program = Build::new(
        &stem,
        &name,
        &checked.source_as_cigscript_saw_it,
        &format!("cigar {}", env!("CARGO_PKG_VERSION")),
        env!("CIGAR_TARGET"),
    );
    // Where each place of the lowered text was written: the program shows
    // its errors there by itself.
    if let Some(places) = checked.places() {
        program
            .sections
            .push(cigscript::written::section_of(places));
    }
    let exe = match built(&mut program) {
        Ok(p) => p,
        Err(e) => {
            let d = usage(format!("cannot build the program to run {name}: {e}"))
                .code("E802")
                .with_hint(
                    "cigar keeps built programs in its cache folder; check it can be written",
                );
            cigscript::cli::report(ctx, &d, None, None);
            return exit::USAGE;
        }
    };
    let mut cmd = Command::new(&exe);
    if f.dry_run {
        cmd.arg("--dry-run");
    }
    if f.no_rollback {
        cmd.arg("--no-rollback");
    }
    if let Some(n) = f.max_steps {
        cmd.arg("--max-steps").arg(n.to_string());
    }
    if ctx.json {
        cmd.arg("--json");
    }
    if ctx.plain {
        cmd.arg("--plain");
    }
    if !ctx.color && !io::stderr().is_terminal() {
        cmd.arg("--no-color");
    }
    cmd.arg("--").args(&f.args);
    let _ = io::stdout().flush();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let d = usage(format!("cannot start the program built from {name}: {e}")).code("E802");
            cigscript::cli::report(ctx, &d, None, None);
            return exit::USAGE;
        }
    };
    let waited = crate::phases::phase("run", || child.wait());
    match waited {
        Ok(s) => s.code().unwrap_or(1),
        Err(_) => 1,
    }
}

/// Where built programs are kept.
pub fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            if cfg!(windows) {
                std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
            } else {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))
            }
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("cigar").join("run")
}

/// The script's bytecode beside it, as `cigcompile build --stage b` puts it
/// there: the program then runs on cig's VM, where `cig run` runs a script,
/// and not on the tree-walker. A script the lowering does not take stays as
/// it is, and the program runs from its text.
fn with_bytecode(program: &mut Build) {
    let Ok(script) = cigscript::syntax::parse(&program.source) else {
        return;
    };
    let Ok(bytes) = cigscript::lower::module_bytes(&script, &program.file) else {
        return;
    };
    program.stage = Stage::B;
    program.sections.insert(
        0,
        Section {
            id: "bytecode".to_string(),
            version: cigscript::cig_bytecode::FORMAT_VERSION,
            encoding: Encoding::Stored,
            required: true,
            bytes,
        },
    );
}

/// The program's executable: cigar with the script appended, built once
/// per script and cigar.
fn built(program: &mut Build) -> io::Result<PathBuf> {
    let me = std::env::current_exe()?;
    let meta = fs::metadata(&me)?;
    let stamp = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // What the program is made of, in one hash: the script, and every
    // other section with its id (the file as written and its map, for a
    // file that was lowered). Two files that lower to the same script are
    // two programs: each shows its errors in its own text.
    let mut content = program.source.as_bytes().to_vec();
    for s in &program.sections {
        content.push(0);
        content.extend_from_slice(s.id.as_bytes());
        content.push(0);
        content.extend_from_slice(&s.bytes);
    }
    // That hash, the file it names in errors and records, what built it,
    // and which cigar it is appended to.
    let key = format!(
        "{}-{:016x}-{:x}-{:x}",
        cigscript::program::sha256_hex(&content),
        fnv(format!("{}\0{}", program.file, program.compiler).as_bytes()),
        meta.len(),
        stamp
    );
    let dir = cache_dir();
    private_dir(&dir)?;
    let path = dir.join(format!(
        "{}-{key}{}",
        program.name,
        std::env::consts::EXE_SUFFIX
    ));
    if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        // Used now: the newest, so the cache keeps it.
        if let Ok(f) = fs::File::options().append(true).open(&path) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
        return Ok(path);
    }
    with_bytecode(program);
    let runtime = fs::read(&me)?;
    let bytes = cigscript::program::append2(&runtime, program).map_err(io::Error::other)?;
    let tmp = dir.join(format!(".{}-{key}.{}", program.name, std::process::id()));
    // A new file, never one already there (nor what a link there points at).
    let mut open = fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(0o700);
    }
    let mut f = open.open(&tmp)?;
    f.write_all(&bytes)?;
    drop(f);
    fs::rename(&tmp, &path)?;
    prune(&dir, &path);
    Ok(path)
}

/// The folder built programs are kept in, made if need be: a real folder
/// only its owner can write to, so nothing else can put a program there for
/// cigar to start.
fn private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let m = fs::symlink_metadata(dir)?;
    if !m.is_dir() {
        return Err(io::Error::other(format!(
            "{} is not a folder",
            dir.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Only its owner can change its mode: this fails on a folder that
        // is someone else's.
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// FNV-1a, 64 bits: tells apart two files whose scripts are the same.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Keep the newest built programs, and the one about to run.
fn prune(dir: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        // Not a program another cigar is still writing (`.name-key.pid`).
        .filter(|p| p.is_file() && p != keep)
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .filter_map(|p| {
            fs::metadata(&p)
                .and_then(|m| m.modified())
                .ok()
                .map(|t| (t, p))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, p) in files.into_iter().skip(KEEP.saturating_sub(1)) {
        let _ = fs::remove_file(p);
    }
}

/// Does this executable carry a program (it is one `cigar run` built)?
/// Only the end of the file is read.
pub fn carries_program() -> bool {
    let Ok(me) = std::env::current_exe() else {
        return false;
    };
    let Ok(mut f) = fs::File::open(me) else {
        return false;
    };
    !matches!(cigscript::program::read(&mut f), Ok(None))
}
