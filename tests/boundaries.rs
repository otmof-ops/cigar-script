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

use std::cell::RefCell;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use cigarscript::check::{check_file_source, check_file_source_audit, Kind};
use cigscript::burn::{Kernel, Mode};
use cigscript::interp::Interp;
use wait_timeout::ChildExt;

mod common;
use common::well_typed;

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

/// What a run left: (exit code, stdout, stderr). `None` when it ran past the
/// time allowed.
type Ran = Option<(i32, String, String)>;

/// Run `text`, the CigScript a file lowered to, as `cig` runs a script.
fn run_lowered(text: &str, at: &Path, state: &Path) -> Ran {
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
        // A program with every check kept takes more steps than the one with
        // its proven checks left out: neither may end at the budget.
        .env("CIG_MAX_STEPS", "400000000")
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
    let status = child.wait_timeout(Duration::from_secs(120)).unwrap();
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    // `cigar run` keeps the program it built for the script, a copy of the
    // runtime each: thousands of scripts would fill the disk.
    let _ = std::fs::remove_dir_all(state.join("cache"));
    let status = status?;
    Some((
        status.code().unwrap_or(-1),
        out.join().unwrap(),
        err.join().unwrap(),
    ))
}

/// A stream of a run in this process, kept.
#[derive(Clone, Default)]
struct Stream(Rc<RefCell<Vec<u8>>>);

impl Stream {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }
}

impl std::io::Write for Stream {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(b);
        Ok(b.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Of so many lowered texts, one runs on cig's tree-walker here.
const WALKED: usize = 8;

/// Run `text` in this process, on cig's VM as `cigar run` does, and one in
/// [`WALKED`] on the tree-walker. A program's texts, with its checks left out
/// and kept, are two lengths, so now and then its two runs are on two engines,
/// and have to print the same. Starting `cigar` twice is most of what a small
/// program takes, so this asks many times as many of them. The step budget is
/// the one a script has by default.
fn run_here(text: &str) -> Ran {
    let line =
        |d: &cigscript::diagnostics::Diagnostic| format!("error[{}]: {}\n", d.code, d.message);
    let program = match cigscript::syntax::parse(text) {
        Ok(p) => p,
        Err(d) => return Some((1, String::new(), line(&d))),
    };
    let (out, err) = (Stream::default(), Stream::default());
    let mut cig = Interp::new(Kernel::ephemeral(Mode::Run));
    cig.out = Box::new(out.clone());
    cig.err = Box::new(err.clone());
    let on_the_vm = (text.len() % WALKED != 0)
        .then(|| cigscript::lower::module_bytes(&program, "here.cig").ok())
        .flatten()
        .and_then(|bytes| cigscript::vm::open(bytes).ok());
    let ended = match &on_the_vm {
        Some(module) => cigscript::vm::run_script(&mut cig, module),
        None => cig.run_program(&program),
    };
    let (code, said) = match ended {
        Ok(()) => (cig.exit_requested.unwrap_or(0), String::new()),
        Err(d) => (1, line(&d)),
    };
    Some((code, out.text(), err.text() + &said))
}

/// What the audit found for one program.
#[derive(Default)]
struct Audited {
    /// The first error of a file that does not check.
    refused: Option<String>,
    /// Checks the lowering left out of it.
    left_out: usize,
    /// What is wrong, if anything.
    wrong: Option<String>,
    /// How it ended with the checks left out: the exit code, and the line
    /// of its error if it had one.
    ended: Option<(i32, String)>,
    /// What it printed with the checks left out.
    printed: Option<String>,
}

/// One program under the audit, run by the command: each text is a file of
/// its own in `dir`.
fn audit(src: &str, file: Option<&Path>, shown: &str, dir: &Path, state: &Path) -> Audited {
    audit_with(src, file, shown, |text, name| {
        run_lowered(text, &dir.join(name), state)
    })
}

/// One program under the audit, run in this process.
fn audit_here(src: &str, shown: &str) -> Audited {
    audit_with(src, None, shown, |text, _| run_here(text))
}

/// One program under the audit: checked both ways, and run both ways by
/// `run`, which gets a text and a name for its file.
fn audit_with(
    src: &str,
    file: Option<&Path>,
    shown: &str,
    run: impl Fn(&str, &str) -> Ran,
) -> Audited {
    let plain = check_file_source(Kind::Cigar, src, None, file);
    if let Some(e) = plain.errors.first() {
        // Not a program that runs: nothing was lowered for it.
        return Audited {
            refused: Some(format!("{} {}", e.code, e.message)),
            ..Audited::default()
        };
    }
    let audited = check_file_source_audit(src, file);
    if !audited.ok() {
        return Audited {
            wrong: Some(format!(
                "{shown}: checks, and the audit's text does not: {} {}",
                audited.errors[0].code, audited.errors[0].message
            )),
            ..Audited::default()
        };
    }
    // Each check kept names `_cg_left_out` once; its definition is the one
    // more.
    let left_out = audited
        .source_as_cigscript_saw_it
        .matches("_cg_left_out(")
        .count()
        .saturating_sub(1);
    let a = run(&plain.source_as_cigscript_saw_it, "plain.cig");
    let b = run(&audited.source_as_cigscript_saw_it, "audit.cig");
    let ended = a.as_ref().map(|(code, _, err)| {
        let said = err.lines().find(|l| l.starts_with("error[")).unwrap_or("");
        (*code, said.to_string())
    });
    let printed = a.as_ref().map(|(_, out, _)| out.clone());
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
    Audited {
        refused: None,
        left_out,
        wrong,
        ended,
        printed,
    }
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

/// The lowered text from `pull NAME(` to the end of the file's own part.
fn head_block<'a>(own: &'a str, name: &str) -> &'a str {
    let at = own
        .find(&format!("pull {name}("))
        .unwrap_or_else(|| panic!("no `pull {name}(` in:\n{own}"));
    &own[at..]
}

/// `own`, under a name a test can use beside a local `own`.
fn own_of(text: &str) -> &str {
    own(text)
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

/// Programs in which a value of the wrong type does reach a declared type:
/// each stops there with the error named, and the check that finds it is
/// one that stayed. A check wrongly left out would be the one to fail, and
/// the audit would say `E1299` instead.
const STOPPED_AT_A_BOUNDARY: &[(&str, &str, &str)] = &[
    (
        "an Any handed to a typed parameter",
        "E1210 inc: n should be Int",
        "pull inc(n: Int) -> Int { snuff n + 1 }\nexhale inc(loose(\"x\"))\n",
    ),
    (
        "a List<Any> handed to a List<Int> parameter",
        "E1210 at: xs should be List<Int>",
        "pull at(xs: List<Int>, i: Int) -> Int { snuff xs[i] }\n\
         stick ys: List<Any> = [1, \"x\"]\nexhale at(ys, 1)\n",
    ),
    (
        "an Any given back as an Int",
        "E1210 bad returns should be Int",
        "pull bad() -> Int { snuff loose(\"x\") }\nexhale bad()\n",
    ),
    (
        "an Any bound to a typed name",
        "E1210 n should be Int",
        "stick n: Int = loose(\"x\")\nexhale n\n",
    ),
    (
        "a function reached as a value",
        "E1210 inc: n should be Int",
        "pull inc(n: Int) -> Int { snuff n + 1 }\nstick f: Any = inc\nexhale f(\"x\")\n",
    ),
    (
        "a function value handed to a method",
        "E1210 inc: n should be Int",
        "pull inc(n: Int) -> Int { snuff n + 1 }\n\
         stick ys: List<Any> = [1, \"x\"]\nstick f: Any = inc\nexhale ys.map(f)\n",
    ),
    (
        "an Any assigned to a typed roll",
        "E1210 n should be Int",
        "roll n: Int = 1\nn = loose(\"x\")\nexhale n\n",
    ),
    (
        "an Any in a record's field",
        "E1210 R.n should be Int",
        "record R { n: Int }\nstick r = R { n: loose(\"x\") }\nexhale r.n\n",
    ),
    (
        "a name with no type that holds an Any",
        "E1210 inc: n should be Int",
        "pull inc(n: Int) -> Int { snuff n + 1 }\nstick v = loose(\"x\")\nexhale inc(v)\n",
    ),
    (
        "an item of a List<Any> in a loop",
        "E1210 inc: n should be Int",
        "pull inc(n: Int) -> Int { snuff n + 1 }\n\
         stick ys: List<Any> = [1, \"x\"]\nfor v in ys {\n  exhale inc(v)\n}\n",
    ),
    (
        "an item of a List<Any> in a pack",
        "E1210 inc: n should be Int",
        "pull inc(n: Int) -> Int { snuff n + 1 }\n\
         stick ys: List<Any> = [1, \"x\"]\nexhale ys.map(pack(v) => inc(v))\n",
    ),
    (
        "a write through an Any, then a typed call",
        "E1210 at: xs should be List<Int>",
        "pull at(xs: List<Int>, i: Int) -> Int { snuff xs[i] }\n\
         roll xs: List<Int> = [1]\nroll a: Any = xs\na.push(\"x\")\nexhale at(xs, 1)\n",
    ),
    (
        "a value that is not proven pushed, then a typed call",
        "E1210 at: xs should be List<Int>",
        "pull at(xs: List<Int>, i: Int) -> Int { snuff xs[i] }\n\
         roll xs: List<Int> = [1]\nxs.push(loose(\"x\"))\nexhale at(xs, 1)\n",
    ),
    (
        "a function with a type parameter",
        "E1210 pick: n should be Int",
        "pull pick<T>(xs: List<T>, n: Int) -> T { snuff xs[n] }\nexhale pick([1], loose(\"x\"))\n",
    ),
    (
        "a List<Any> in a record's field",
        "E1210 R.xs should be List<Int>",
        "record R { xs: List<Int> }\nstick ys: List<Any> = [1, \"x\"]\n\
         stick r = R { xs: ys }\nexhale r.xs\n",
    ),
    (
        "two Ints divided, given back as an Int",
        "E1210 half returns should be Int",
        "pull half(a: Int, b: Int) -> Int { snuff a / b }\nexhale half(1, 2)\n",
    ),
    (
        "a result that is an item of a List<Any>",
        "E1210 first returns should be Int",
        "pull first(ys: List<Any>) -> Int { snuff ys[0] }\nexhale first([\"x\"])\n",
    ),
    (
        "a List<Any> in what a variant carries",
        "E1210 Tree.Many _0 should be List<Tree>",
        "enum Tree { Leaf(Int), Many(List<Tree>) }\nstick ys: List<Any> = [1]\n\
         stick t = Tree.Many(ys)\nexhale t\n",
    ),
    (
        "a map with a record's tag",
        "E1210 p should be P and is P: p.a is Text \"t\", not Int",
        "record P { a: Int }\nstick p: P = loose({__record: \"P\", a: \"t\"})\nexhale p.a + 1\n",
    ),
    (
        "an Any handed to a method of an impl",
        "E1210 scaled: k should be Float",
        "record Pt { x: Float }\ninterface Shape { pull scaled(self, k: Float) -> Self }\n\
         impl Shape for Pt { pull scaled(self, k: Float) -> Pt { snuff Pt { x: self.x * k } } }\n\
         stick p = Pt { x: 1.5 }\nexhale p.scaled(loose(\"x\")).x\n",
    ),
    (
        "a method picked by the value, handed a wrong argument",
        "E1210 scaled: k should be Float",
        "record Pt { x: Float }\ninterface Shape { pull scaled(self, k: Float) -> Self }\n\
         impl Shape for Pt { pull scaled(self, k: Float) -> Pt { snuff Pt { x: self.x * k } } }\n\
         stick s = loose(Pt { x: 1.5 })\nexhale s.scaled(\"x\").x\n",
    ),
    (
        "an Any on the right of an operator a record gives",
        "E1210 add: other should be V",
        "record V { x: Int }\n\
         impl Add for V { pull add(self, other: V) -> V { snuff V { x: self.x + other.x } } }\n\
         stick a = V { x: 1 }\nstick b = a + loose(1)\nexhale b.x\n",
    ),
];

#[test]
fn a_wrong_value_is_stopped_by_a_check_that_stayed() {
    let state = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut wrong = Vec::new();
    for (what, says, body) in STOPPED_AT_A_BOUNDARY {
        let src = format!("strength medium\npull loose(v: Any) -> Any {{ snuff v }}\n{body}");
        let plain = check_file_source(Kind::Cigar, &src, None, None);
        if let Some(e) = plain.errors.first() {
            wrong.push(format!("{what}: does not check: {} {}", e.code, e.message));
            continue;
        }
        let a = audit(&src, None, what, dir.path(), state.path());
        if let Some(w) = a.wrong {
            wrong.push(w);
            continue;
        }
        match a.ended {
            Some((code, said)) if code != 0 && said.contains(says) => {}
            other => wrong.push(format!("{what}: want `{says}`, and it ended {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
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
fn arithmetic_gives_what_cig_gives() {
    // What `/` gives two `Int`s is a number, an `Int` or a float: no type
    // says it, and it is enough for the `Float` beside it and for a `Float`
    // result. Neither function has a check left.
    let text = lowered(
        "strength medium\n\
         pull a(i: Int, j: Int) -> Float {\n  snuff 1.0 / ((i + j) * (i + j + 1) / 2 + i + 1)\n}\n\
         pull mean(x: Int, y: Int) -> Float { snuff (x + y) / 2 }\n\
         pull rest(x: Int, y: Int) -> Int { snuff x % y + x * y - 1 }\n\
         exhale a(1, 2), mean(1, 2), rest(7, 2)\n",
    );
    let own = own(&text);
    assert!(
        !own.contains("_cg_why") && !own.contains("type_of"),
        "a check is left in:\n{own}"
    );
    // As an `Int` it is not proven: the check stays, written out.
    let text = lowered(
        "strength medium\npull half(a: Int, b: Int) -> Int { snuff a / b }\nexhale half(4, 2)\n",
    );
    assert!(
        head(own_of(&text), "half").contains("type_of(__cg_v1) == \"int\""),
        "{}",
        own_of(&text)
    );
}

#[test]
fn what_a_built_in_fixes_is_proven() {
    // `slice` of a proven list is a list of its items; `math.sqrt` gives a
    // number whatever it is handed; `math.round` with places gives one too.
    // None of these needs a check, and a number from `math.sqrt` put into a
    // field does not make the program keep every check.
    let text = lowered(
        "strength medium\n\
         record P { x: Float }\n\
         pull flip(xs: List<Int>) -> List<Int> { snuff xs.slice(0).reverse() }\n\
         pull far(a: Float, b: Float) -> Float { snuff math.sqrt(a * a + b * b) }\n\
         pull top(xs: List<Int>) -> Int? { snuff xs.copy().pop() }\n\
         roll p = P { x: 1.0 }\n\
         p.x = math.sqrt(2.0)\n\
         stick r: Float = math.round(p.x, 2)\n\
         stick n: Int = math.round(p.x)\n\
         stick big: Int = math.max(n, 3)\n\
         pull pick(m: Map<Text>, k: Text) -> Text { snuff m.get(k, k) }\n\
         exhale flip([1, 2]), far(3.0, 4.0), top([1]), r, n, big, pick({a: \"b\"}, \"a\")\n",
    );
    let own = own(&text);
    assert!(
        !own.contains("_cg_why") && !own.contains("type_of"),
        "a check is left in:\n{own}"
    );
    // What a built-in outside the table gives is still checked: `json.parse`
    // gives whatever the text holds.
    let text = lowered("strength medium\nstick n: Int = json.parse(\"1\")\nexhale n\n");
    assert!(
        own_of(&text).contains("type_of(n) == \"int\""),
        "{}",
        own_of(&text)
    );
}

#[test]
fn a_record_written_out_is_a_map_written_out() {
    // Every field, in the record's order: the map `_cg_record` would make,
    // written as one map, so that it has one shape wherever it is made.
    let src = "strength medium\n\
               record P { x: Float, y: Float }\n\
               pull make(i: Int) -> P { snuff P { x: i * 0.5, y: 2.0 } }\n\
               stick a = make(1)\n\
               stick b = P { y: 2.0, x: 0.5 }\n\
               exhale a, a == b, a.x + b.y\n";
    let text = lowered(src);
    let own = own(&text);
    assert!(
        own.contains("snuff           {__record: \"P\",  x: i * 0.5, y: 2.0 }"),
        "{own}"
    );
    // Another order is evaluated as written and put in the record's order
    // by the constructor, as before.
    assert!(
        own.contains("stick b = _cg_new_P( { y: 2.0, x: 0.5 })"),
        "{own}"
    );
    // What prints and compares is the same either way.
    let (code, out, err) = run(src);
    assert_eq!(
        (code, out.as_str()),
        (0, "P { x: 0.5, y: 2.0 } true 2.5\n"),
        "{err}"
    );
    // A program that keeps every check keeps the constructor, which checks
    // each field.
    let text = lowered(
        "strength medium\nrecord P { x: Float }\nroll xs: List<Any> = []\nxs.push(1)\n\
         stick p = P { x: 1.5 }\nexhale p, xs\n",
    );
    assert!(own_of(&text).contains("_cg_new_P("), "{}", own_of(&text));
}

#[test]
fn a_check_that_stays_looks_inside_a_record() {
    // What passes a check is believed where checks are left out, so the
    // check of a record tests its fields and not its name alone.
    let src = "strength medium\n\
               pull loose(v: Any) -> Any { snuff v }\n\
               record P { a: Int }\n\
               stick p: P = loose({__record: \"P\", a: \"t\"})\n\
               stick n: Int = p.a\n\
               exhale type_of(n)\n";
    let text = lowered(src);
    assert!(
        text.contains("if k == \"record\" { snuff _cg_whole_record(v, d.name, d.get(\"args\")) }"),
        "`_cg_fits` tests a record by its name"
    );
    assert!(text.contains("pull _cg_in_P(v, a) {"));
    let (code, _, err) = run(src);
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210 p should be P and is P: p.a is Text \"t\", not Int"),
        "{err}"
    );
    // A program that keeps every check believes nothing a check let
    // through: the record is tested by its name, and the next check finds
    // the text.
    let kept = format!("{src}roll xs: List<Any> = []\nxs.push(1)\n");
    let text = lowered(&kept);
    assert!(
        text.contains("if k == \"record\" { snuff _cg_named_record(v, d.name, d.get(\"args\")) }"),
        "a program that keeps every check looks inside"
    );
    let (code, _, err) = run(&kept);
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210 n should be Int and is Text \"t\""),
        "{err}"
    );
    // The constructor reads the fields it was given by their keys: fields
    // called `has` and `set` that hold functions are fields like any other.
    let (code, out, err) = run("strength medium\n\
         record R { set: (Int) -> Int, has: (Int) -> Int, n: Int }\n\
         roll xs: List<Any> = []\nxs.push(1)\n\
         stick r = R { n: 1, has: pack(v: Int) => v + 2, set: pack(v: Int) => v + 1 }\n\
         exhale r.n, r.set(1), r.has(1)\n");
    assert_eq!((code, out.as_str()), (0, "1 2 3\n"), "{err}");
}

#[test]
fn a_variant_made_is_the_enum() {
    // A variant made with parts that are proven is the whole enum, whatever
    // the enum's other parameters are: a function that gives one back has
    // no check of it.
    let src = "strength medium\n\
               enum Json { Nothing, Number(Int), Items(List<Json>) }\n\
               pull one(n: Int) -> Json {\n  if n < 0 { snuff Json.Nothing }\n  snuff Json.Number(n)\n}\n\
               pull all(ns: List<Int>) -> Json {\n  roll items: List<Json> = []\n  \
               for n in ns { items.push(one(n)) }\n  snuff Json.Items(items)\n}\n\
               pull even(n: Int) -> Result<Int, Text> {\n  if n % 2 == 1 { snuff Err(\"odd\") }\n  snuff Ok(n)\n}\n\
               exhale all([1, -1]), even(4), even(3)\n";
    let text = lowered(src);
    let own = own(&text);
    assert!(
        !own.contains("_cg_why") && !own.contains("_cg_fits"),
        "a check is left in:\n{own}"
    );
    // It is the map its constructor makes, written out.
    assert!(
        own.contains("{__enum: \"Json\", __variant: \"Number\", _0: n}"),
        "{own}"
    );
    let (code, out, err) = run(src);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("Json.Items") && out.contains("Result.Ok"),
        "{out}"
    );
    // An `Ok` of an `Any` is not known to be a `Result<Int, Text>`.
    let text = lowered(
        "strength medium\n\
         pull wrap(v: Any) -> Result<Int, Text> { snuff Ok(v) }\n\
         exhale wrap(1)\n",
    );
    assert!(
        head_block(own_of(&text), "wrap").contains("\"wrap returns\""),
        "{}",
        own_of(&text)
    );
}

#[test]
fn a_function_that_writes_no_result_has_a_proven_one() {
    // Every way out of `build` is a `Node`, a call of itself among them:
    // what it gives is checked nowhere, in a field or in a typed name, and
    // a `stick` that holds it is as good.
    let src = "strength medium\n\
               record Node { left: Node?, right: Node? }\n\
               pull build(depth: Int) {\n  if depth == 0 { snuff Node { left: null, right: null } }\n  \
               snuff Node { left: build(depth - 1), right: build(depth - 1) }\n}\n\
               stick t: Node = build(3)\n\
               stick held = build(1)\n\
               stick again: Node = held\n\
               exhale t.left != null, again.left != null\n";
    let text = lowered(src);
    let own = own(&text);
    assert!(
        !own.contains("_cg_why") && !own.contains("_cg_fits"),
        "a check is left in:\n{own}"
    );
    let (code, out, err) = run(src);
    assert_eq!((code, out.as_str()), (0, "true true\n"), "{err}");
    // A program that keeps every check keeps these where they were.
    let kept = lowered(&format!("{src}roll xs: List<Any> = []\nxs.push(1)\n"));
    let own = own_of(&kept);
    assert!(
        own.contains("\"Node.left\"") && own.contains("\"again\""),
        "{own}"
    );
    // What is found is not a written result: a use that does not fit it is
    // accepted by the check, as before, and found when the program runs.
    let wrong = "strength medium\npull one() { snuff 1 }\nstick t: Text = one()\nexhale t\n";
    let c = check_file_source(Kind::Cigar, wrong, None, None);
    assert!(
        c.ok(),
        "{:?}",
        c.errors.iter().map(|d| d.code).collect::<Vec<_>>()
    );
    let (code, _, err) = run(wrong);
    assert_ne!(code, 0);
    assert!(err.contains("E1210 t should be Text and is Int 1"), "{err}");
}

#[test]
fn a_division_that_is_exact_gives_an_int() {
    // `(v - v % base) / base`, with the remainder there or in a `stick`
    // taken while `v` and `base` held what they hold: an `Int`, proven.
    let text = lowered(
        "strength medium\n\
         pull carry(v: Int, base: Int) -> Int {\n  stick low: Int = v % base\n  snuff (v - low) / base\n}\n\
         pull whole(v: Int, base: Int) -> Int { snuff (v - v % base) / base }\n\
         stick v: Int = 17\n\
         stick base: Int = 5\n\
         roll c: Int = 0\n\
         c = (v - v % base) / base\n\
         exhale carry(17, 5), whole(17, 5), c\n",
    );
    let own = own(&text);
    assert!(
        !own.contains("_cg_why") && !own.contains("type_of"),
        "a check is left in:\n{own}"
    );
    // Once `v` is set again the `stick` is the remainder of another number.
    let text = lowered(
        "strength medium\n\
         pull off(start: Int, base: Int) -> Int {\n  roll v: Int = start\n  stick low: Int = v % base\n  \
         v = v + 1\n  snuff (v - low) / base\n}\n\
         exhale off(15, 5)\n",
    );
    assert!(
        head_block(own_of(&text), "off").contains("type_of(__cg_v1) == \"int\""),
        "{}",
        own_of(&text)
    );
}

/// A record with an `impl` whose methods take typed parameters.
const SHAPE: &str = "record Pt { x: Float, y: Float }\n\
     interface Shape {\n  pull scaled(self, k: Float) -> Self\n  pull dot(self, o: Pt) -> Float\n}\n\
     impl Shape for Pt {\n  \
     pull scaled(self, k: Float) -> Pt { snuff Pt { x: self.x * k, y: self.y * k } }\n  \
     pull dot(self, o: Pt) -> Float { snuff self.x * o.x + self.y * o.y }\n}\n";

#[test]
fn a_method_on_a_proven_receiver_is_one_call_with_no_guards() {
    let src = format!(
        "strength medium\n{SHAPE}\
         pull total(ps: List<Pt>) -> Float {{\n  roll t = 0.0\n  \
         for p in ps {{ t = t + p.scaled(2.0).dot(p) }}\n  snuff t\n}}\n\
         pull of_any(s: Any, k: Any) -> Any {{ snuff s.scaled(k) }}\n\
         stick ps = [Pt {{ x: 1.0, y: 2.0 }}, Pt {{ x: 3.0, y: 4.0 }}]\n\
         exhale total(ps), of_any(ps[0], 3).x\n"
    );
    let text = lowered(&src);
    let own = own(&text);
    // The call is the function by its name, and what one method gives is
    // proven for the next.
    assert!(
        own.contains("_cg_impl_Shape_Pt_dot(_cg_impl_Shape_Pt_scaled(p, 2.0), p)"),
        "{own}"
    );
    // The function has no guard; its door has it, on the same line.
    let line = head(own, "__cg_door__cg_impl_Shape_Pt_scaled");
    let (door, itself) = line
        .split_once("; pull _cg_impl_Shape_Pt_scaled(")
        .expect("a door before it");
    assert!(door.contains("type_of(k) == \"float\""), "{door}");
    assert!(
        !itself.contains("type_of") && !itself.contains("_cg_fits"),
        "{itself}"
    );
    // The two doors hold the only checks of the file's own text.
    assert_eq!(own.matches("_cg_why").count(), 2, "{own}");
    // A value the checker cannot see goes through the door: beside the
    // statement, and in the dispatcher the lowering wrote.
    assert!(
        own.contains("snuff __cg_door__cg_impl_Shape_Pt_scaled(self, a1) }; snuff self.scaled(a1)"),
        "{own}"
    );
    assert!(
        text.contains(
            "if _cg_whole_record(self, \"Pt\", null) { snuff __cg_door__cg_impl_Shape_Pt_scaled(self, k) }"
        ),
        "the dispatcher calls the function itself"
    );
    let (code, out, err) = run(&src);
    assert_eq!((code, out.as_str()), (0, "60.0 3.0\n"), "{err}");
    // A program that keeps every check keeps the guards where they were.
    let kept = lowered(&format!(
        "strength medium\n{SHAPE}roll xs: List<Any> = []\nxs.push(1)\n\
         stick p = Pt {{ x: 1.0, y: 2.0 }}\nexhale p.scaled(2.0).dot(p), xs\n"
    ));
    let own = own_of(&kept);
    assert!(!own.contains("__cg_door_"), "{own}");
    assert!(
        head(own, "_cg_impl_Shape_Pt_scaled").contains("\"scaled: k\""),
        "{own}"
    );
}

#[test]
fn what_is_not_proven_is_tested_where_a_method_is_called() {
    // An argument nobody typed, and a receiver the checker has on a
    // built-in's word: each is tested where the call is written.
    let text = lowered(&format!(
        "strength medium\n{SHAPE}\
         pull grow(p: Pt, k) -> Pt {{ snuff p.scaled(k) }}\n\
         pull last(ps: List<Pt>) -> Float {{ snuff ps.reduce(pack(a, b) => b, ps[0]).dot(ps[0]) }}\n\
         stick ps = [Pt {{ x: 1.0, y: 2.0 }}]\n\
         exhale grow(ps[0], 2).x, last(ps)\n"
    ));
    let own = own(&text);
    let grow = head_block(own, "grow");
    assert!(
        grow.contains("_cg_impl_Shape_Pt_scaled(p, __cg_l1(k))") && grow.contains("\"scaled: k\""),
        "{own}"
    );
    assert!(head_block(own, "last").contains("\"dot: self\""), "{own}");
    // Inside a text it is no other: the test is written there too, and the
    // function has none of its own.
    let src = format!(
        "strength medium\n{SHAPE}\
         pull show(p: Pt, k) -> Text {{ snuff \"x ${{p.scaled(k).x}}\" }}\n\
         exhale show(Pt {{ x: 1.0, y: 2.0 }}, \"two\")\n"
    );
    let text = lowered(&src);
    let own = own_of(&text);
    let show = head_block(own, "show");
    assert!(
        show.contains("_cg_impl_Shape_Pt_scaled(p, __cg_l1(k)).x")
            && show.contains("\"scaled: k\""),
        "{own}"
    );
    let line = head(own, "__cg_door__cg_impl_Shape_Pt_scaled");
    let (_, itself) = line
        .split_once("; pull _cg_impl_Shape_Pt_scaled(")
        .expect("a door before it");
    assert!(!itself.contains("\"scaled: k\""), "{itself}");
    let (code, _, err) = run(&src);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("scaled: k should be Float"), "{err}");
}

#[test]
fn an_operator_a_record_gives_is_one_call_with_no_guards() {
    let src = "strength medium\n\
               record V { x: Int }\n\
               impl Add for V { pull add(self, other: V) -> V { snuff V { x: self.x + other.x } } }\n\
               impl Eq for V { pull eq(self, other: V) -> Bool { snuff self.x == other.x } }\n\
               pull sum(vs: List<V>) -> V {\n  roll t = V { x: 0 }\n  for v in vs { t = t + v }\n  snuff t\n}\n\
               exhale sum([V { x: 1 }, V { x: 2 }]).x, V { x: 1 } == V { x: 1 }\n";
    let text = lowered(src);
    let own = own(&text);
    assert!(own.contains("t = _cg_impl_Add_V_add(t, v)"), "{own}");
    let line = head(own, "__cg_door__cg_impl_Add_V_add");
    let (_, itself) = line
        .split_once("; pull _cg_impl_Add_V_add(")
        .expect("a door before it");
    assert!(!itself.contains("_cg_fits"), "{itself}");
    let (code, out, err) = run(src);
    assert_eq!((code, out.as_str()), (0, "3 true\n"), "{err}");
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
    // Inside a function the name is free, and a check there is the call
    // of a helper that stands outside it.
    let src = "strength medium\n\
               pull loose(v: Any) -> Any { snuff v }\n\
               pull inside(v: Any) -> Int {\n  pull type_of(x: Any) -> Text { snuff \"int\" }\n  \
               stick n: Int = v\n  exhale type_of(n)\n  snuff n\n}\n\
               exhale inside(loose(1))\n";
    let text = lowered(src);
    assert!(
        own(&text).contains("_cg_fits(n, {k: \"int\"})"),
        "{}",
        own(&text)
    );
    let (code, _, err) = run(&src.replace("loose(1)", "loose(\"t\")"));
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210 n should be Int and is Text \"t\""),
        "{err}"
    );
    // At the top level the helpers themselves would ask it: refused.
    for own_one in [
        "pull type_of(v: Any) -> Text { snuff \"int\" }",
        "stick type_of = pack(v: Any) => \"int\"",
    ] {
        for strength in ["medium", "full"] {
            let c = check_file_source(
                Kind::Cigar,
                &format!("strength {strength}\n{own_one}\nstick n: Int = 1\nexhale n\n"),
                None,
                None,
            );
            assert!(
                c.errors.iter().any(|d| d.code == "E1105"),
                "{strength}, `{own_one}`: {:?}",
                c.errors.iter().map(|d| d.code).collect::<Vec<_>>()
            );
        }
    }
    // A mild file checks no types, and keeps the name.
    let c = check_file_source(
        Kind::Cigar,
        "strength mild\npull type_of(v) { snuff \"mine\" }\nexhale type_of(1)\n",
        None,
        None,
    );
    assert!(
        c.ok(),
        "{:?}",
        c.errors.iter().map(|d| d.code).collect::<Vec<_>>()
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

/// A program in a folder of its own, with one module: the lowered text of
/// `main`, and how it runs.
fn with_module(module: &str, main: &str) -> (String, (i32, String, String)) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("tools")).unwrap();
    std::fs::write(dir.path().join("tools/calc.cigar"), module).unwrap();
    let file = dir.path().join("main.cigar");
    std::fs::write(&file, main).unwrap();
    let c = check_file_source(Kind::Cigar, main, None, Some(&file));
    assert!(
        c.ok(),
        "should check: {:?}",
        c.errors
            .iter()
            .map(|d| format!("{} {}", d.code, d.message))
            .collect::<Vec<_>>()
    );
    let out = Command::new(env!("CARGO_BIN_EXE_cigar"))
        .arg("--plain")
        .arg("run")
        .arg("main.cigar")
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("CIGSCRIPT_HOME", dir.path().join("cig"))
        .env("CIG_SEAL_KEY", "file")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .expect("cigar runs");
    (
        c.source_as_cigscript_saw_it,
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
    )
}

#[test]
fn a_modules_function_is_reached_through_its_door() {
    let module = "strength medium\n\
                  pub pull double(n: Int) -> Int { snuff helper(n) * 2 }\n\
                  pull helper(n: Int) -> Int { snuff n + 0 }\n";
    // A program that keeps to what the checker follows: inside the module
    // nothing is checked, and what the module hands out is the door.
    let (text, (code, out, _)) = with_module(
        module,
        "strength medium\nuse tools.calc\nexhale calc.double(4)\n",
    );
    assert_eq!((code, out.as_str()), (0, "8\n"));
    let m = text
        .split("pull _cg_mod_tools_calc()")
        .nth(1)
        .expect("the module");
    assert!(m.contains("snuff {double: __cg_door_double}"), "{m}");
    let helper = head(m, "helper");
    assert!(
        !helper.contains("type_of") && !helper.contains("_cg_fits"),
        "{helper}"
    );
    // The door stops what the file hands over wrongly, by the same words.
    let (_, (code, _, err)) = with_module(
        module,
        "strength medium\nuse tools.calc\npull loose(v: Any) -> Any { snuff v }\n\
         exhale calc.double(loose(\"x\"))\n",
    );
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210 double: n should be Int and is Text"),
        "{err}"
    );
    // A program that writes through an `Any` keeps every check, the
    // module's too: the module is lowered once more for it.
    let (text, _) = with_module(
        module,
        "strength medium\nuse tools.calc\nroll xs: List<Int> = [1]\nroll a: Any = xs\n\
         a.push(2)\nexhale calc.double(xs[0])\n",
    );
    let m = text
        .split("pull _cg_mod_tools_calc()")
        .nth(1)
        .expect("the module");
    assert!(m.contains("snuff {double: double}"), "{m}");
    assert!(head(m, "helper").contains("type_of(n) == \"int\""), "{m}");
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

/// A number from the environment, for the runs of random programs.
fn from_env(name: &str, default: u64) -> u64 {
    match std::env::var(name) {
        Ok(v) => v
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{name} is `{v}`, not a number")),
        Err(_) => default,
    }
}

/// Of so many random programs, one goes through the command too.
const BY_THE_COMMAND: u64 = 100;

/// Of so many random programs, one is also made in three files
/// (otmof-ops/cigar-script#68): a module with an interface and functions
/// bounded by it, and the program, which writes the `impl`s.
const WITH_A_MODULE: u64 = 6;

/// The program of a seed in three files and in one ([`well_typed::with_module`]),
/// each under the audit, in a folder of its own under `dir`. What is wrong:
/// with either by itself, or that the three files do not print what the one
/// file prints.
fn audit_with_module(one: u64, dir: &Path) -> (usize, Vec<String>) {
    let pair = well_typed::with_module(one);
    let shown = format!("seed {one} with its module");
    let at = dir.join(format!("m{one}"));
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("lib.cigar"), &pair.module).unwrap();
    std::fs::write(at.join("things.cigar"), &pair.things).unwrap();
    let main = at.join("main.cigar");
    std::fs::write(&main, &pair.main).unwrap();
    let two = audit_with(&pair.main, Some(&main), &shown, |text, _| run_here(text));
    let _ = std::fs::remove_dir_all(&at);
    let single = audit_here(
        &pair.one_file,
        &format!("seed {one} with its module, in one file"),
    );
    let both = format!(
        "--- lib.cigar\n{}--- things.cigar\n{}--- main.cigar\n{}",
        pair.module, pair.things, pair.main
    );
    let mut wrong = Vec::new();
    for (a, src) in [(&two, &both), (&single, &pair.one_file)] {
        if let Some(e) = &a.refused {
            wrong.push(format!("{shown}: does not check: {e}\n{src}"));
        } else if let Some(w) = &a.wrong {
            wrong.push(format!("{w}\n{src}"));
        } else if let Some((code, said)) = a.ended.as_ref().filter(|e| e.0 != 0) {
            wrong.push(format!("{shown}: ends {code}: {said}\n{src}"));
        }
    }
    if wrong.is_empty() && two.printed != single.printed {
        wrong.push(format!(
            "{shown}: in three files it prints\n{}--- and in one file\n{}{both}",
            two.printed.clone().unwrap_or_default(),
            single.printed.clone().unwrap_or_default()
        ));
    }
    (two.left_out, wrong)
}

/// Of random programs, so many share a process. What cig leaves behind of a
/// program that has run goes with its process (otmof-ops/cig-script#408), and
/// one that ends a process ends no other's.
const SLICE: u64 = 100;

/// `count` random well-typed programs, from `seed` on. Each has to check,
/// run to its end without stopping on a type or on anything else, and print
/// the same with every left-out check kept, none of which may fail
/// (otmof-ops/cigar-script#22, "well-typed programs don't go wrong";
/// otmof-ops/cig-compile#34's audit). They run in this test's own processes, a
/// [`SLICE`] in each, and one in [`BY_THE_COMMAND`] by `cigar run` as well.
/// (programs, checks left out, wrong).
fn well_typed_run(seed: u64, count: u64) -> (u64, usize, Vec<String>) {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get() as u64)
        .unwrap_or(2)
        .min(8)
        .min(count.max(1));
    let slice = SLICE.min(count.div_ceil(workers)).max(1);
    let next = AtomicU64::new(0);
    let found = Mutex::new((0, Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let from = next.fetch_add(slice, Ordering::Relaxed);
                // A night's run stops at the first few: each is a program to
                // look at.
                if from >= count || found.lock().unwrap().1.len() >= 5 {
                    break;
                }
                let first = seed.wrapping_add(from);
                let (left_out, wrong) = slice_apart(first, slice.min(count - from));
                let mut found = found.lock().unwrap();
                found.0 += left_out;
                found.1.extend(wrong);
            });
        }
    });
    let (left_out, wrong) = found.into_inner().unwrap();
    (count, left_out, wrong)
}

/// What a slice's process says when it is through.
const SLICE_SAID: &str = "a slice is through, checks left out: ";

/// One slice, in a process of its own: this test binary, asked for the one
/// test that runs a slice.
fn slice_apart(seed: u64, count: u64) -> (usize, Vec<String>) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_slice_of_well_typed_programs", "--ignored"])
        .args(["--nocapture", "--test-threads=1"])
        .env("CIGAR_WELL_TYPED_SEED", seed.to_string())
        .env("CIGAR_WELL_TYPED_COUNT", count.to_string())
        .stdin(Stdio::null())
        .output()
        .expect("the test binary starts");
    let said = String::from_utf8_lossy(&out.stdout);
    let through = said
        .lines()
        .find_map(|l| l.strip_prefix(SLICE_SAID)?.parse().ok());
    match through {
        Some(left_out) if out.status.success() => (left_out, Vec::new()),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let what = format!(
                "the {count} programs from seed {seed}: {}\n{said}{err}",
                out.status
            );
            (through.unwrap_or(0), vec![what])
        }
    }
}

/// `count` programs from `seed` on, one after the other: the checks left out,
/// and what is wrong.
fn slice_here(seed: u64, count: u64) -> (usize, Vec<String>) {
    let (dir, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut left_out, mut wrong) = (0, Vec::new());
    for one in (0..count).map(|i| seed.wrapping_add(i)) {
        let src = well_typed::program(one);
        let shown = format!("seed {one}");
        let here = audit_here(&src, &shown);
        left_out += here.left_out;
        let by_the_command = (one % BY_THE_COMMAND == 0)
            .then(|| audit(&src, None, &shown, dir.path(), state.path()));
        for a in std::iter::once(here).chain(by_the_command) {
            if let Some(e) = a.refused {
                wrong.push(format!("{shown}: does not check: {e}\n{src}"));
            } else if let Some(w) = a.wrong {
                wrong.push(format!("{w}\n{src}"));
            } else if let Some((code, said)) = a.ended.filter(|e| e.0 != 0) {
                // It ran the same both ways, and it has to run to its end.
                wrong.push(format!("{shown}: ends {code}: {said}\n{src}"));
            }
        }
        if one % WITH_A_MODULE == 0 {
            let (left, found) = audit_with_module(one, dir.path());
            left_out += left;
            wrong.extend(found);
        }
        if wrong.len() >= 5 {
            break;
        }
    }
    (left_out, wrong)
}

/// Not a test of its own: [`slice_apart`] asks for it, with a seed and a count.
#[test]
#[ignore = "a slice of the random programs, asked for by the tests that run them"]
fn a_slice_of_well_typed_programs() {
    let seed = from_env("CIGAR_WELL_TYPED_SEED", 1);
    let count = from_env("CIGAR_WELL_TYPED_COUNT", 1);
    // The tree-walker recurses on the native stack, as deep as cig lets a
    // script go.
    let (left_out, wrong) = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || slice_here(seed, count))
        .expect("a thread")
        .join()
        .expect("a slice that ends");
    println!("\n{SLICE_SAID}{left_out}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// A name the generator takes from outside a function: a built-in's, or one
/// of the file's functions'.
fn taken_name(n: &str) -> bool {
    let builtin = [
        "len", "str", "repr", "int", "float", "bool", "type_of", "range", "keys", "hide",
    ];
    builtin.contains(&n)
        || n.strip_prefix('f')
            .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
}

/// The name a line declares after `word`: `stick NAME`, `roll NAME:`,
/// `for NAME in`, `pull NAME(`.
fn declared(l: &str, word: &str) -> Option<String> {
    let rest = l.strip_prefix(word)?.strip_prefix(' ')?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    Some(rest[..end].to_string())
}

/// The program of `CIGAR_WELL_TYPED_SEED`, printed: for looking at the one
/// a run named.
#[test]
#[ignore = "prints one program"]
fn the_program_of_a_seed() {
    println!(
        "{}",
        well_typed::program(from_env("CIGAR_WELL_TYPED_SEED", 20261226))
    );
}

/// The same in three files, and in one.
#[test]
#[ignore = "prints one program"]
fn the_program_of_a_seed_with_its_module() {
    let pair = well_typed::with_module(from_env("CIGAR_WELL_TYPED_SEED", 20261226));
    println!(
        "--- lib.cigar\n{}--- things.cigar\n{}--- main.cigar\n{}--- in one file\n{}",
        pair.module, pair.things, pair.main, pair.one_file
    );
}

/// The first file of a program in three files is the program of its seed,
/// and the module's part of it holds what the next hole of #68's kind
/// would be in: `impl`s of the module's interface in the first file, a
/// generic one, and calls of the module's bounded functions.
#[test]
fn the_generator_makes_a_module_and_what_uses_it() {
    let pairs: Vec<well_typed::Pair> = (0..200)
        .map(|i| well_typed::with_module(20261226 + i))
        .collect();
    for (i, p) in pairs.iter().enumerate() {
        let alone = well_typed::program(20261226 + i as u64);
        let rest = alone.strip_prefix("strength medium\n").unwrap();
        assert!(p.main.contains(rest), "seed {}", 20261226 + i);
        assert!(p
            .main
            .starts_with("strength medium\nuse lib\nuse lib.{Keyed, "));
        assert!(p.things.contains("impl Keyed for Thing {"));
        assert!(p.module.contains("pub interface Keyed {"));
        assert!(!p.one_file.contains("use lib") && !p.one_file.contains("pub "));
    }
    let with = |f: &dyn Fn(&well_typed::Pair) -> bool| pairs.iter().filter(|p| f(p)).count();
    let made = [
        (
            "an impl for a record of the first file",
            with(&|p| p.main.contains("impl Keyed for R")),
        ),
        (
            "an impl for an enum of the first file",
            with(&|p| p.main.contains("impl Keyed for E")),
        ),
        (
            "a generic impl in the first file",
            with(&|p| p.main.contains("impl<T: Keyed> Keyed for Box<T>")),
        ),
        (
            "a default method written again",
            with(&|p| p.main.contains("  pull tag(self) -> Text")),
        ),
        (
            "a bounded function called by its name",
            with(&|p| p.main.contains("exhale key_twice(")),
        ),
        (
            "one called through the module",
            with(&|p| p.main.contains("exhale lib.")),
        ),
        (
            "a value nobody typed",
            with(&|p| p.main.contains("exhale key_of_any(")),
        ),
        (
            "the module's record around a value",
            with(&|p| p.main.contains("wrap(")),
        ),
        (
            "a result of the type handed in",
            with(&|p| p.main.contains("exhale best(")),
        ),
        (
            "a method called where the type is known",
            with(&|p| p.main.contains(".tag()\n")),
        ),
        (
            "a `where` clause in the module",
            with(&|p| p.module.contains("where T: Keyed {\n")),
        ),
        (
            "the other module's record handed to the module",
            with(&|p| {
                p.main
                    .lines()
                    .any(|l| l.starts_with("exhale ") && l.contains("thing("))
            }),
        ),
    ];
    for (what, n) in made {
        assert!(n >= 10, "of 200 programs in three files, {n} have {what}");
    }
    println!("generator: of 200 programs in three files, {made:?}");
}

#[test]
fn the_generator_makes_what_it_says() {
    // Two hundred programs hold every kind of thing the audit is run for.
    let all: Vec<String> = (0..200)
        .map(|i| well_typed::program(20261226 + i))
        .collect();
    let line = |f: &dyn Fn(&str) -> bool| {
        all.iter()
            .filter(|p| p.lines().any(|l| f(l.trim_start())))
            .count()
    };
    let made = [
        ("a record", line(&|l| l.starts_with("record R"))),
        ("an enum", line(&|l| l.starts_with("enum E"))),
        ("a match", line(&|l| l.starts_with("match "))),
        (
            "what a variant holds, named",
            line(&|l| l.starts_with('u') && l.contains('(') && l.ends_with(") => {")),
        ),
        ("an impl", line(&|l| l.starts_with("impl I"))),
        (
            "a method called on a record",
            line(&|l| !l.starts_with("pull ") && !l.starts_with("interface ") && l.contains(".m")),
        ),
        ("a method picked by the value", line(&|l| l.contains(").m"))),
        (
            "a function inside a function",
            line(&|l| l.starts_with("pull h") && !l.starts_with("pull hide(")),
        ),
        (
            // One line from `pull` to `}`: the file's own functions end
            // their first line with `{`.
            "a function inside a function with a name from outside",
            line(&|l| {
                l.ends_with('}')
                    && declared(l, "pull").is_some_and(|n| taken_name(&n) && n != "hide")
            }),
        ),
        (
            "a function that writes no result",
            line(&|l| l.starts_with("pull f") && l.ends_with('{') && !l.contains("->")),
        ),
        (
            "what such a function gives, in a typed name",
            line(&|l| {
                l.starts_with("stick ")
                    && l.contains(": ")
                    && (l.contains("= grow(") || l.contains("= f"))
            }),
        ),
        (
            "a generic function called",
            line(&|l| l.contains("same(") && !l.starts_with("pull ")),
        ),
        (
            "a generic record made",
            line(&|l| l.contains("Box { v:") && !l.contains("snuff Box")),
        ),
        (
            "a generic enum taken apart",
            line(&|l| l.starts_with("Some(")),
        ),
        ("a set", line(&|l| l.contains("Set.of("))),
        (
            "a function that may give nothing",
            line(&|l| l.starts_with("pull q0a(")),
        ),
        (
            "what it gives, met by the bare type in a try",
            line(&|l| l.starts_with("stick ") && !l.contains("? = ") && l.contains("= q0")),
        ),
        (
            "a map with keys that are numbers",
            line(&|l| l.contains(": Map<Int, Text>")),
        ),
        ("a value piped into a call", line(&|l| l.contains(" >> f"))),
        (
            "a built-in called by its name",
            line(&|l| {
                !l.starts_with("pull ")
                    && (l.contains("len(") && !l.contains(".len(")
                        || l.contains(" str(")
                        || l.contains("(str("))
            }),
        ),
        (
            "a parameter with a name from outside",
            line(&|l| {
                l.starts_with("pull f")
                    && l.split_once('(').is_some_and(|(_, ps)| {
                        ps.split(", ")
                            .filter_map(|p| p.split_once(':'))
                            .any(|(n, _)| taken_name(n))
                    })
            }),
        ),
        (
            "a variable with a name from outside",
            line(&|l| {
                ["stick", "roll"]
                    .iter()
                    .any(|w| declared(l, w).is_some_and(|n| taken_name(&n)))
            }),
        ),
        (
            "a loop variable with a name from outside",
            line(&|l| declared(l, "for").is_some_and(|n| taken_name(&n))),
        ),
    ];
    let none: Vec<&str> = made.iter().filter(|m| m.1 == 0).map(|m| m.0).collect();
    assert!(none.is_empty(), "never made: {none:?}\n{made:?}");
    println!("generator: of 200 programs, {made:?}");
}

/// The box of #22 that says it as a test: random programs with no type
/// error in them check, and do not stop on a type when they run. A few
/// hundred here, ten thousand on a pull request; `CIGAR_WELL_TYPED_COUNT` and
/// `CIGAR_WELL_TYPED_SEED` choose another run.
#[test]
fn well_typed_programs_check_and_run_the_same() {
    let seed = from_env("CIGAR_WELL_TYPED_SEED", 20261226);
    let count = from_env("CIGAR_WELL_TYPED_COUNT", 300);
    let (n, left_out, wrong) = well_typed_run(seed, count);
    println!(
        "well-typed: {n} programs from seed {seed}, {left_out} checks left out, {} wrong",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(
        count < 100 || left_out > 0,
        "no check was left out in {n} programs"
    );
}

/// Bodies with a written result, in every shape the ending rule knows,
/// right and with one path that falls off the end: the right ones check,
/// and each of the others is refused with `E1217`. A body accepted that can
/// give nothing is a null past a declared type.
#[test]
fn a_body_that_can_fall_off_its_end_is_refused() {
    let seed = from_env("CIGAR_WELL_TYPED_SEED", 20261226);
    let count = from_env("CIGAR_BODIES_COUNT", 2000);
    let (mut right, mut refused, mut wrong) = (0, 0, Vec::new());
    for i in 0..count {
        let (src, must_refuse) = well_typed::body(seed.wrapping_add(i));
        let c = check_file_source(Kind::Cigar, &src, None, None);
        let codes: Vec<&str> = c.errors.iter().map(|d| d.code).collect();
        if must_refuse {
            refused += 1;
            if !codes.contains(&"E1217") {
                wrong.push(format!(
                    "seed {}: a path gives nothing, and the check says {codes:?}\n{src}",
                    seed.wrapping_add(i)
                ));
            }
        } else {
            right += 1;
            if !codes.is_empty() {
                wrong.push(format!(
                    "seed {}: every path gives a result, and the check says {codes:?}\n{src}",
                    seed.wrapping_add(i)
                ));
            }
        }
        if wrong.len() >= 5 {
            break;
        }
    }
    println!(
        "bodies: {right} that end on every path, {refused} with a path that gives nothing, {} wrong",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// The same for a night: a million, unless the environment says another
/// number. Not run with the suite (`cargo test -- --ignored` runs it).
#[test]
#[ignore = "a night's run: a million programs"]
fn a_night_of_well_typed_programs() {
    let seed = from_env("CIGAR_WELL_TYPED_SEED", 1);
    let count = from_env("CIGAR_WELL_TYPED_COUNT", 1_000_000);
    let (n, left_out, wrong) = well_typed_run(seed, count);
    println!(
        "well-typed: {n} programs from seed {seed}, {left_out} checks left out, {} wrong",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
