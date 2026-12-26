// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! The medium and full corpus (tests/corpus/README.md): programs that run
//! and print exactly what they should, files that fail `cigar check` with
//! the error they name first, and files that check and then fail when run.
//!
//! Runs go through the real `cigar run`, with cig's state and cigar's cache
//! in a folder of their own, so a test run leaves nothing behind.

use std::path::{Path, PathBuf};
use std::process::Command;

use cigarscript::check::{check_file_source, Kind};

#[path = "common/as_written.rs"]
mod as_written;

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

/// Every case in a folder: `NAME.cigar`, and `NAME/main.cigar` for a case
/// with modules.
fn cases(folder: &str) -> Vec<PathBuf> {
    let dir = corpus().join(folder);
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "cigar") {
            out.push(p);
        } else if p.is_dir() && p.join("main.cigar").is_file() {
            out.push(p.join("main.cigar"));
        }
    }
    out.sort();
    assert!(!out.is_empty(), "no cases in {}", dir.display());
    out
}

/// The `.out` or `.err` beside a case.
fn beside(case: &Path, ext: &str) -> String {
    std::fs::read_to_string(case.with_extension(ext))
        .unwrap_or_else(|e| panic!("{}: {e}", case.with_extension(ext).display()))
}

fn shown(case: &Path) -> String {
    case.strip_prefix(corpus())
        .unwrap_or(case)
        .display()
        .to_string()
}

/// `cigar run` on a case, from its folder: (exit code, stdout, stderr).
fn run(case: &Path, state: &Path) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cigar"))
        .arg("--plain")
        .arg("run")
        .arg(case.file_name().unwrap())
        .current_dir(case.parent().unwrap())
        .env("XDG_CACHE_HOME", state.join("cache"))
        .env("CIGSCRIPT_HOME", state.join("cig"))
        .env("NO_COLOR", "1")
        .output()
        .expect("cigar runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn check(case: &Path) -> cigarscript::check::Checked {
    let src = std::fs::read_to_string(case).unwrap();
    check_file_source(Kind::Cigar, &src, None, Some(case))
}

#[test]
fn every_program_runs_and_prints_what_it_should() {
    let state = tempfile::tempdir().unwrap();
    let mut wrong = Vec::new();
    for case in cases("run") {
        let (code, out, err) = run(&case, state.path());
        let want = beside(&case, "out");
        if code != 0 || out != want {
            wrong.push(format!(
                "{}: exit {code}\n--- want\n{want}--- got\n{out}--- stderr\n{err}",
                shown(&case)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Each ran on cig's VM: the program that was built for it carries its
    // bytecode. The cache keeps the newest of them.
    let kept = std::fs::read_dir(state.path().join("cache/cigar/run")).unwrap();
    let kept: Vec<PathBuf> = kept.flatten().map(|e| e.path()).collect();
    assert!(!kept.is_empty(), "no program was built");
    for path in kept {
        let mut file = std::fs::File::open(&path).unwrap();
        let program = cigscript::program::read(&mut file).unwrap().unwrap();
        assert!(program.stage().on_the_vm(), "{}", path.display());
    }
}

#[test]
fn every_check_case_fails_first_with_its_error() {
    let mut wrong = Vec::new();
    for case in cases("check") {
        let err = beside(&case, "err");
        let mut lines = err.lines();
        let (code, part) = (lines.next().unwrap_or(""), lines.next().unwrap_or(""));
        let checked = check(&case);
        // A file with a mistake in it is the user's: never cigar's own.
        for d in &checked.errors {
            if d.kind == cigscript::diagnostics::Kind::Internal {
                wrong.push(format!(
                    "{}: an internal error too: {}",
                    shown(&case),
                    d.message
                ));
            }
        }
        match checked.errors.first() {
            Some(d) if d.code == code && d.message.contains(part) => {}
            Some(d) => wrong.push(format!(
                "{}: want {code} containing `{part}`, got {} {}",
                shown(&case),
                d.code,
                d.message
            )),
            None => wrong.push(format!("{}: want {code}, and it checks", shown(&case))),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_runtime_case_checks_then_fails_with_its_error() {
    let state = tempfile::tempdir().unwrap();
    let mut wrong = Vec::new();
    for case in cases("runtime") {
        let err = beside(&case, "err");
        let mut lines = err.lines();
        let (code, part) = (lines.next().unwrap_or(""), lines.next().unwrap_or(""));
        let checked = check(&case);
        if let Some(d) = checked.errors.first() {
            wrong.push(format!(
                "{}: should check, and gives {} {}",
                shown(&case),
                d.code,
                d.message
            ));
            continue;
        }
        let (status, _, stderr) = run(&case, state.path());
        if status == 0 || !stderr.contains(code) || !stderr.contains(part) {
            wrong.push(format!(
                "{}: want a failed run with {code} and `{part}`, got exit {status}\n{stderr}",
                shown(&case)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A boundary check coughs on the line of the binding, not inside the
/// helpers appended after the file.
#[test]
fn a_boundary_error_points_at_its_own_line() {
    let state = tempfile::tempdir().unwrap();
    let case = corpus().join("runtime/e1210-untyped-result-into-stick.cigar");
    let (_, _, stderr) = run(&case, state.path());
    let line = std::fs::read_to_string(&case)
        .unwrap()
        .lines()
        .position(|l| l.contains("stick n: Int"))
        .unwrap()
        + 1;
    let at = format!("e1210-untyped-result-into-stick.cigar:{line}:");
    assert!(stderr.contains(&at), "want {at} in\n{stderr}");
}

/// An expression inside a text that fails when it runs is shown where it was
/// written, as one outside a text is: its line, its column, and as wide as it is.
#[test]
fn an_error_inside_a_text_is_shown_where_it_was_written() {
    let head = "record P { xs: List<Int> }\n\npull at(p: P, i: Int) -> Int {\n  snuff p.xs[i]\n}\n\nstick p = P { xs: [1, 2, 3] }\nroll n = 2\nn += 5\n";
    let ends = [
        ("outside", "exhale p.xs[n]\n"),
        ("inside", "exhale \"one ${p.xs[n]}\"\n"),
        ("deep", "exhale \"é ${at(p, 0)} ${\"in ${p.xs[n]}\"}\"\n"),
        (
            "later",
            "exhale \"${at(p, 1)}\"\nexhale \"${n} and ${ p.xs[n] } end\"\n",
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    for strength in ["medium", "full"] {
        for (name, end) in ends {
            let src = format!("strength {strength}\n{head}{end}");
            let case = dir.path().join(format!("{strength}-{name}.cigar"));
            std::fs::write(&case, &src).unwrap();
            let (code, _, stderr) = run(&case, dir.path());
            let at = src.find("p.xs[n]").unwrap();
            let line = src[..at].matches('\n').count() + 1;
            let col = src[..at].lines().last().unwrap().chars().count() + 1;
            let place = format!("{strength}-{name}.cigar:{line}:{col}\n");
            let caret = format!("| {}{}\n", " ".repeat(col - 1), "^".repeat(7));
            assert_eq!(code, 1, "{strength} {name}:\n{stderr}");
            assert!(stderr.contains(&place), "want {place} in\n{stderr}");
            assert!(stderr.contains(&caret), "want {caret} in\n{stderr}");
        }
    }
}

/// The one program in a run's own cache: what `cigar run` built for a case.
fn built_in(state: &Path, case: &Path) -> PathBuf {
    std::fs::read_dir(state.join("cache/cigar/run"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.is_file()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .unwrap_or_else(|| panic!("{}: cigar run kept no program", shown(case)))
}

/// What a program says on standard error, started by itself from the
/// case's folder.
fn said_alone(program: &Path, case: &Path, state: &Path) -> String {
    let mut c = Command::new(program);
    c.args(["--plain", "--no-color", "--"])
        .current_dir(case.parent().unwrap())
        .env("XDG_CACHE_HOME", state.join("cache"))
        .env("CIGSCRIPT_HOME", state.join("cig"))
        .env("NO_COLOR", "1");
    // ETXTBSY: another test's fork can still hold a program just written.
    let mut tries = 0;
    let out = loop {
        match c.output() {
            Err(e) if cfg!(unix) && e.raw_os_error() == Some(26) && tries < 80 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            other => break other.expect("the program runs"),
        }
    };
    String::from_utf8_lossy(&out.stderr).to_string()
}

/// A program shows its run-time errors where the file was written, by
/// itself: it carries the file and the lowering's map (cig's decision
/// 0021), and `cigar run` passes its output on as it is. For every runtime
/// case, three things are held:
///
/// - what `cigar run` said ends with what its program says alone;
/// - a file that was lowered has a program with section `written`;
/// - what the program says is what the reader of error output `cigar run`
///   used before ([`as_written`]) makes of the same program built without
///   the section, which shows its places in the lowered text.
#[test]
fn a_program_shows_its_errors_as_written_by_itself() {
    use cigscript::program;
    let mut wrong = Vec::new();
    let mut moved = 0;
    for case in cases("runtime") {
        let state = tempfile::tempdir().unwrap();
        let (_, _, said) = run(&case, state.path());
        let built = built_in(state.path(), &case);
        let alone = said_alone(&built, &case, state.path());
        // `cigar run` says what its check said (warnings, the notice about
        // full) and then what the program said.
        if !said.ends_with(&alone) || alone.is_empty() {
            wrong.push(format!(
                "{}:\n--- cigar run\n{said}--- its program, alone\n{alone}",
                shown(&case)
            ));
            continue;
        }
        let checked = check(&case);
        let bytes = std::fs::read(&built).unwrap();
        let loaded = program::read(&mut std::io::Cursor::new(&bytes))
            .unwrap()
            .unwrap_or_else(|| panic!("{}: not a program", shown(&case)));
        let carries = loaded.entry(cigscript::written::SECTION).is_some();
        if carries != checked.map.is_some() {
            wrong.push(format!(
                "{}: lowered: {}, and its program carries section `written`: {carries}",
                shown(&case),
                checked.map.is_some()
            ));
            continue;
        }
        let Some(map) = checked.map.as_ref() else {
            continue;
        };
        // The same program without the section, on the same runtime.
        let r = loaded.record().expect("a format 2 program");
        let bare = program::Build::new(
            &r.name,
            &r.file,
            &checked.source_as_cigscript_saw_it,
            &r.compiler,
            &r.target,
        );
        let bare = program::append2(&bytes[..loaded.start as usize], &bare).unwrap();
        let path = state
            .path()
            .join(format!("bare{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&path, bare).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let lowered = said_alone(&path, &case, state.path());
        let mut places = as_written::AsWritten::new(
            &r.file,
            map,
            &checked.source_as_cigscript_saw_it,
            &checked.source_as_written,
        );
        let read = as_written::read(&mut places, &lowered);
        if alone != read {
            wrong.push(format!(
                "{}:\n--- the program\n{alone}--- without its map, read as written\n{read}--- without its map\n{lowered}",
                shown(&case)
            ));
        }
        moved += usize::from(lowered != alone);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Without a case whose place the lowering moved, this held nothing.
    assert!(
        moved > 0,
        "no runtime case shows a place the lowering moved"
    );
}
