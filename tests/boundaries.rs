// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! Checks at boundaries (otmof-ops/cig-compile#34, "Declared types"): a
//! declared type is checked where a value the checker cannot prove meets
//! it, and nowhere else.
//!
//! The audit is the proof. `check_file_source_audit` gives the same program
//! with every check that was left out kept, as a check that coughs `E1299 a
//! check that was left out would have failed`. Each program here is run
//! both ways, as the CigScript it lowers to: it has to print the same, end
//! the same, and never cough `E1299`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use cigarscript::check::{check_file_source, check_file_source_audit, Kind};
use wait_timeout::ChildExt;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.cigar` file under `dir` that is a program of its own: a module
/// (`tools/`) is run through the file that uses it.
fn programs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "tools") {
                programs(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "cigar") {
            out.push(p);
        }
    }
}

/// Run `text`, the CigScript a file lowered to, as `cig` runs a script:
/// (exit code, stdout, stderr). `None` when it ran past the time allowed.
fn run_lowered(text: &str, at: &Path, state: &Path) -> Option<(i32, String, String)> {
    std::fs::write(at, text).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_cigar"))
        .arg("--plain")
        .arg("run")
        .arg(at.file_name().unwrap())
        .current_dir(at.parent().unwrap())
        .env("XDG_CACHE_HOME", state.join("cache"))
        .env("CIGSCRIPT_HOME", state.join("cig"))
        .env("CIG_SEAL_KEY", "file")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cigar runs");
    // Read both pipes while it runs, so a program that prints much is not
    // held up by a full pipe.
    let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let out = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = so.read_to_string(&mut s);
        s
    });
    let err = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = se.read_to_string(&mut s);
        s
    });
    let status = match child.wait_timeout(Duration::from_secs(120)).unwrap() {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    Some((
        status.code().unwrap_or(-1),
        out.join().unwrap(),
        err.join().unwrap(),
    ))
}

/// What the audit found for one program.
#[derive(Default)]
struct Audited {
    /// Checks the lowering left out of it.
    left_out: usize,
    /// What is wrong, if anything.
    wrong: Option<String>,
}

/// One program under the audit: checked both ways, run both ways.
fn audit(src: &str, file: Option<&Path>, shown: &str, dir: &Path, state: &Path) -> Audited {
    let plain = check_file_source(Kind::Cigar, src, None, file);
    if !plain.ok() {
        // Not a program that runs: nothing was lowered for it.
        return Audited::default();
    }
    let audited = check_file_source_audit(src, file);
    if !audited.ok() {
        return Audited {
            left_out: 0,
            wrong: Some(format!(
                "{shown}: checks, and the audit's text does not: {} {}",
                audited.errors[0].code, audited.errors[0].message
            )),
        };
    }
    // Each check kept names `_cg_left_out` once; its definition is the one
    // more.
    let left_out = audited
        .source_as_cigscript_saw_it
        .matches("_cg_left_out(")
        .count()
        .saturating_sub(1);
    let a = run_lowered(
        &plain.source_as_cigscript_saw_it,
        &dir.join("plain.cig"),
        state,
    );
    let b = run_lowered(
        &audited.source_as_cigscript_saw_it,
        &dir.join("audit.cig"),
        state,
    );
    let wrong = match (a, b) {
        (None, _) | (_, None) => Some(format!("{shown}: ran past the time allowed")),
        (Some((_, _, _)), Some((_, _, eb))) if coughed_left_out(&eb) => {
            Some(format!("{shown}: a check that was left out failed:\n{eb}"))
        }
        (Some((ca, oa, ea)), Some((cb, ob, eb))) if ca != cb || oa != ob => Some(format!(
            "{shown}: with the checks left out it ends {ca} and prints\n{oa}--- and says\n{ea}\
             --- with every check kept it ends {cb} and prints\n{ob}--- and says\n{eb}"
        )),
        _ => None,
    };
    Audited { left_out, wrong }
}

/// Did the run stop on a check that was left out? Run as a `.cig` file, the
/// text also gets hints that quote its lines, the helper's own among them,
/// so the code alone says nothing: the error's own line does.
fn coughed_left_out(stderr: &str) -> bool {
    stderr
        .lines()
        .any(|l| l.starts_with("error[") && l.contains("E1299 a check that was left out"))
}

/// Audit every program of `files`, a few at a time: (programs that were
/// lowered, checks left out in all, what was wrong).
fn audit_all(files: &[PathBuf]) -> (usize, usize, Vec<String>) {
    let state = tempfile::tempdir().unwrap();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .min(4);
    let per = files.len().div_ceil(workers).max(1);
    let results: Vec<Audited> = std::thread::scope(|s| {
        let handles: Vec<_> = files
            .chunks(per)
            .enumerate()
            .map(|(w, chunk)| {
                let state = state.path().to_path_buf();
                s.spawn(move || {
                    let dir = tempfile::tempdir().unwrap();
                    let own = state.join(format!("w{w}"));
                    chunk
                        .iter()
                        .map(|f| {
                            let src = std::fs::read_to_string(f).unwrap();
                            let shown = f.strip_prefix(root()).unwrap_or(f).display().to_string();
                            audit(&src, Some(f), &shown, dir.path(), &own)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    });
    let lowered = results.iter().filter(|r| r.left_out > 0).count();
    let left_out = results.iter().map(|r| r.left_out).sum();
    let wrong = results.into_iter().filter_map(|r| r.wrong).collect();
    (lowered, left_out, wrong)
}

/// The lowered text of a program, as `cigar run` runs it.
fn lowered(src: &str) -> String {
    let c = check_file_source(Kind::Cigar, src, None, None);
    assert!(
        c.ok(),
        "should check: {:?}",
        c.errors
            .iter()
            .map(|d| format!("{} {}", d.code, d.message))
            .collect::<Vec<_>>()
    );
    c.source_as_cigscript_saw_it
}

/// The line of the lowered text that holds `pull NAME`'s own head.
fn head<'a>(text: &'a str, name: &str) -> &'a str {
    text.lines()
        .find(|l| {
            l.trim_start().starts_with(&format!("pull {name}("))
                || l.contains(&format!("; pull {name}("))
        })
        .unwrap_or_else(|| panic!("no `pull {name}(` in:\n{text}"))
}

/// The file's own part of the lowered text: what comes before the
/// declarations and the helpers the lowering appends.
fn own(text: &str) -> &str {
    text.split("# --- cigar:").next().unwrap_or(text)
}

#[test]
fn every_program_of_the_suites_runs_the_same_with_every_check_kept() {
    let mut files = Vec::new();
    for dir in [
        "tests/corpus/run",
        "tests/corpus/runtime",
        "tests/fixtures",
        "bench",
    ] {
        programs(&root().join(dir), &mut files);
    }
    // Of `tests/strict`, the programs that check: the `ok-` ones.
    let mut strict = Vec::new();
    programs(&root().join("tests/strict"), &mut strict);
    files.extend(strict.into_iter().filter(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("ok-"))
    }));
    files.sort();
    assert!(files.len() > 200, "only {} programs found", files.len());
    let (lowered, left_out, wrong) = audit_all(&files);
    println!(
        "audit: {} programs, {lowered} with checks left out, {left_out} checks left out, {} wrong",
        files.len(),
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    // The audit has to have had something to look at.
    assert!(left_out > 100, "only {left_out} checks were left out");
}

#[test]
fn a_typed_function_called_from_checked_code_has_no_guards() {
    let text = lowered(
        "strength medium\n\
         pull fib(n: Int) -> Int {\n  if n < 2 { snuff n }\n  snuff fib(n - 1) + fib(n - 2)\n}\n\
         exhale fib(10)\n",
    );
    let own = own(&text);
    assert!(
        !own.contains("_cg_fits") && !own.contains("type_of") && !own.contains("_cg_why"),
        "a check is left in:\n{own}"
    );
    assert!(!own.contains("__cg_door_"), "a door nothing needs:\n{own}");
    // The result is given back as written, with no name made for it.
    assert!(own.contains("snuff") && !own.contains("__cg_v"), "{own}");
}

#[test]
fn a_function_named_as_a_value_is_its_door() {
    let text = lowered(
        "strength medium\n\
         pull inc(n: Int) -> Int { snuff n + 1 }\n\
         stick f: Any = inc\n\
         stick g = [inc]\n\
         exhale inc(1), f(2), g[0](3), [1, 2].map(inc)\n",
    );
    let own = own(&text);
    // The function itself has no guard; the door has it, on the same line.
    let line = head(own, "inc");
    let (door, itself) = line.split_once("; pull inc(").expect("a door before it");
    assert!(door.contains("pull __cg_door_inc(n)") && door.contains("type_of(n) == \"int\""));
    assert!(
        !itself.contains("type_of") && !itself.contains("_cg_fits"),
        "{itself}"
    );
    // Each value names the door; the direct call names the function.
    assert!(own.contains("stick f      = __cg_door_inc"), "{own}");
    assert!(own.contains("[__cg_door_inc]") && own.contains(".map(__cg_door_inc)"));
    assert!(own.contains("exhale inc(1), f(2)"), "{own}");
}

#[test]
fn a_plain_type_is_tested_without_a_call() {
    let text = lowered(
        "strength medium\n\
         pull loose(v: Any) -> Any { snuff v }\n\
         stick n: Int = loose(1)\n\
         stick t: Text? = loose(null)\n\
         stick x: Float = loose(1.5)\n\
         stick xs: List<Int> = loose([1])\n\
         exhale n, t, x, xs\n",
    );
    let own = own(&text);
    assert!(
        own.contains("if not (type_of(n) == \"int\") { cough _cg_why(n, {k: \"int\"}, \"n\") }")
    );
    assert!(own.contains("type_of(t) == \"null\" or type_of(t) == \"string\""));
    assert!(own.contains("type_of(x) == \"float\" or type_of(x) == \"int\""));
    // A list from an `Any` is walked: that is what the boundary costs.
    assert!(own.contains("_cg_fits(xs, {k: \"list\", of: {k: \"int\"}})"));
}

#[test]
fn a_file_that_names_something_type_of_keeps_the_call() {
    let text = lowered(
        "strength medium\n\
         pull loose(v: Any) -> Any { snuff v }\n\
         pull type_of(v: Any) -> Text { snuff \"mine\" }\n\
         stick n: Int = loose(1)\n\
         exhale n, type_of(n)\n",
    );
    assert!(
        own(&text).contains("_cg_fits(n, {k: \"int\"})"),
        "{}",
        own(&text)
    );
}

/// Run a `.cigar` program as `cigar run` does: (exit code, stdout, stderr).
fn run(src: &str) -> (i32, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p.cigar");
    std::fs::write(&file, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cigar"))
        .arg("--plain")
        .arg("run")
        .arg("p.cigar")
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("CIGSCRIPT_HOME", dir.path().join("cig"))
        .env("CIG_SEAL_KEY", "file")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .expect("cigar runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn a_wrong_value_from_an_any_is_found_where_it_is_handed_over() {
    // The call's own check names the parameter, as the function's guard did.
    let (code, _, err) = run("strength medium\n\
         pull loose(v: Any) -> Any { snuff v }\n\
         pull inc(n: Int) -> Int { snuff n + 1 }\n\
         exhale inc(loose(\"x\"))\n");
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210 inc: n should be Int and is Text"),
        "{err}"
    );
    // Through a value, the door finds it.
    let (code, _, err) = run("strength medium\n\
         pull inc(n: Int) -> Int { snuff n + 1 }\n\
         stick f: Any = inc\n\
         exhale f(\"x\")\n");
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210 inc: n should be Int and is Text"),
        "{err}"
    );
    // A result that is an `Any` is checked where it is given back.
    let (code, _, err) = run("strength medium\n\
         pull loose(v: Any) -> Any { snuff v }\n\
         pull bad() -> Int { snuff loose(\"x\") }\n\
         exhale bad()\n");
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210 bad returns should be Int and is Text"),
        "{err}"
    );
}

#[test]
fn a_program_that_writes_through_an_any_keeps_every_check() {
    // `a` is the list `xs`, seen as an `Any`: a text goes into a
    // `List<Int>`, and the next typed call finds it, as it always did.
    let src = "strength medium\n\
               pull at(xs: List<Int>, i: Int) -> Int { snuff xs[i] }\n\
               roll xs: List<Int> = [1]\n\
               roll a: Any = xs\n\
               a.push(\"x\")\n\
               exhale at(xs, 0)\n";
    let text = lowered(src);
    assert!(
        head(own(&text), "at").contains("_cg_fits(xs, {k: \"list\", of: {k: \"int\"}})"),
        "the guard of `at` is gone:\n{}",
        own(&text)
    );
    let (code, _, err) = run(src);
    assert_ne!(code, 0);
    assert!(err.contains("E1210 at: xs should be List<Int>"), "{err}");
    // So does one that puts a value it cannot prove into a typed list.
    let text = lowered(
        "strength medium\n\
         pull loose(v: Any) -> Any { snuff v }\n\
         pull at(xs: List<Int>, i: Int) -> Int { snuff xs[i] }\n\
         roll xs: List<Int> = [1]\n\
         xs.push(loose(2))\n\
         exhale at(xs, 1)\n",
    );
    assert!(
        head(own(&text), "at").contains("_cg_fits(xs,"),
        "{}",
        own(&text)
    );
}

#[test]
fn the_audit_finds_a_check_that_was_wrongly_left_out() {
    // What a wrong elimination looks like to the audit: a check that can
    // fail, kept as a check that says it was left out. `_cg_why` renamed in
    // the text is exactly what the audit's lowering does to a check.
    let src = "strength medium\n\
               pull loose(v: Any) -> Any { snuff v }\n\
               stick n: Int = loose(\"x\")\n\
               exhale n\n";
    let audited = check_file_source_audit(src, None);
    assert!(audited.ok());
    let text = audited.source_as_cigscript_saw_it;
    assert!(
        text.contains("cough _cg_why(n, {k: \"int\"}, \"n\")"),
        "{text}"
    );
    let planted = text.replacen("cough _cg_why(n,", "cough _cg_left_out(n,", 1);
    let dir = tempfile::tempdir().unwrap();
    let (code, _, err) =
        run_lowered(&planted, &dir.path().join("planted.cig"), dir.path()).unwrap();
    assert_ne!(code, 0);
    assert!(coughed_left_out(&err), "{err}");
    assert!(
        err.contains("E1299 a check that was left out would have failed: n should be Int"),
        "{err}"
    );
}
