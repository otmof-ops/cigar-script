// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! What a module declares, in the program that uses it (#68, #69, #70).
//! The programs themselves are in tests/corpus (`run/modules-*`, and the
//! `check/` cases beside them); these tests hold what a corpus case cannot:
//! the text a file is lowered to, a hint, a warning that must not be given,
//! and a program that keeps every check.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cigarscript::check::{check_file_source, check_file_source_deny, Checked, Deny, Kind};

/// A folder with `files` in it (name, text): the folder, and the first
/// file's path.
fn program(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let main = dir.path().join(files[0].0);
    (dir, main)
}

fn check(main: &Path) -> Checked {
    let src = std::fs::read_to_string(main).unwrap();
    check_file_source(Kind::Cigar, &src, None, Some(main))
}

fn said(c: &Checked) -> Vec<String> {
    c.errors
        .iter()
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

/// `cigar run` on `main`, from its folder: (exit code, stdout, stderr).
fn run(main: &Path) -> (i32, String, String) {
    let dir = main.parent().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cigar"))
        .arg("--plain")
        .arg("run")
        .arg(main.file_name().unwrap())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("CIGSCRIPT_HOME", dir.join("cig"))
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

/// The text of the function `name` in lowered text: from its `pull` to the
/// end of that line.
fn line_of<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text
        .find(&format!("pull {name}("))
        .unwrap_or_else(|| panic!("no `pull {name}(` in\n{text}"));
    text[at..].lines().next().unwrap()
}

const NAMED: &str = "strength full\n\
pub interface Named {\n  pull id(self) -> Int\n}\n\
pub pull id_twice<T: Named>(x: T) -> Int { snuff x.id() * 2 }\n";

const USES_NAMED: &str = "strength full\n\
use lib.{Named, id_twice}\n\
record N { n: Int }\n\
impl Named for N {\n  pull id(self) -> Int { snuff self.n }\n}\n\
exhale id_twice(N { n: 21 })\n";

/// #68 as the issue has it: the module's bounded function finds the `impl`
/// the program writes.
#[test]
fn a_modules_bounded_function_finds_the_programs_impl() {
    let (_dir, main) = program(&[("s.cigar", USES_NAMED), ("lib.cigar", NAMED)]);
    let c = check(&main);
    assert!(c.ok(), "{:?}", said(&c));
    let (code, out, err) = run(&main);
    assert_eq!((code, out.as_str()), (0, "42\n"), "{err}");
}

/// Where a module's dispatcher beside a statement ends: in the program's
/// dispatcher, which is written once, over the `impl`s of every file.
#[test]
fn a_module_goes_on_to_the_programs_dispatcher() {
    let (_dir, main) = program(&[("s.cigar", USES_NAMED), ("lib.cigar", NAMED)]);
    let text = check(&main).source_as_cigscript_saw_it;
    let module = &text[text.find("pull _cg_mod_lib()").expect("the module")..];
    assert!(
        module.contains("snuff _cg_dispatch_Named_id(self) }"),
        "{module}"
    );
    assert_eq!(
        text.matches("pull _cg_dispatch_Named_id(").count(),
        1,
        "{text}"
    );
    let at = text.find("pull _cg_dispatch_Named_id(").unwrap();
    let dispatcher: String = text[at..].lines().take(3).collect::<Vec<_>>().join("\n");
    assert!(
        dispatcher.contains("\"N\", null) { snuff")
            && dispatcher.contains("_cg_impl_Named_N_id(self)"),
        "{dispatcher}"
    );
    // After everything the file wrote: with the program, not with the file.
    assert!(at > text.find(cigarscript::lower::PROGRAM_MARK).unwrap());
}

/// A call through a bound costs in one file what it did: the dispatcher
/// beside the statement tests the file's own `impl`s and ends in the
/// value's own method. Nothing of the program's stands on the way, and a
/// file with no module has no table of `impl` functions.
#[test]
fn a_call_through_a_bound_is_no_dearer_in_one_file() {
    let one = "strength full\n\
interface Named {\n  pull id(self) -> Int\n}\n\
pull id_twice<T: Named>(x: T) -> Int { snuff x.id() * 2 }\n\
record N { n: Int }\n\
impl Named for N {\n  pull id(self) -> Int { snuff self.n }\n}\n\
exhale id_twice(N { n: 21 })\n";
    let (_dir, main) = program(&[("one.cigar", one)]);
    let c = check(&main);
    assert!(c.ok(), "{:?}", said(&c));
    let text = c.source_as_cigscript_saw_it;
    let own = &text[..text.find(cigarscript::lower::APPENDED_MARK).unwrap()];
    assert!(
        own.contains(
            "pull __cg_l1(self) { if _cg_whole_record(self, \"N\", null) { snuff _cg_impl_Named_N_id(self) }; snuff self.id() }"
        ),
        "{own}"
    );
    assert!(!own.contains("_cg_dispatch_"), "{own}");
    assert!(
        !text.contains("_cg_impls") && !text.contains("_cg_impl_put"),
        "{text}"
    );
    // The file's first line is the file's: nothing in front of it.
    assert!(
        text.starts_with(&" ".repeat("strength full".len())),
        "{text}"
    );
}

/// A module's `impl` functions stand inside the module's function: the
/// module puts them in the program's table where the `impl` stands, and the
/// program has a function of each one's name that calls what the table
/// holds.
#[test]
fn a_modules_impl_is_reached_through_the_programs_table() {
    let lib = "strength medium\n\
pub interface Shown {\n  pull show2(self) -> Text\n}\n\
pub record P { n: Int }\n\
impl Shown for P {\n  pull show2(self) -> Text { snuff \"P\" + str(self.n) }\n}\n\
pub pull mk(n: Int) -> P { snuff P { n: n } }\n";
    let main = "strength medium\n\
use lib.{P, Shown, mk}\n\
pull both<T: Shown>(x: T) -> Text { snuff x.show2() + \"!\" }\n\
stick p = mk(3)\n\
exhale p.show2()\n\
exhale both(p)\n\
stick a: Any = p\n\
exhale a.show2()\n";
    let (_dir, path) = program(&[("s.cigar", main), ("lib.cigar", lib)]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    let text = &c.source_as_cigscript_saw_it;
    assert!(
        text.starts_with("roll _cg_impls = _cg_impls_start(); "),
        "{text}"
    );
    assert_eq!(
        line_of(text, "_cg_impl_Shown_P_show2"),
        "pull _cg_impl_Shown_P_show2(self) { snuff _cg_impls._cg_impl_Shown_P_show2(self) }"
    );
    let module = &text[text.find("pull _cg_mod_lib()").unwrap()..];
    assert!(
        module.contains("_cg_impl_put({_cg_impl_Shown_P_show2: "),
        "{module}"
    );
    let (code, out, err) = run(&path);
    assert_eq!((code, out.as_str()), (0, "P3\nP3!\nP3\n"), "{err}");
}

/// A method of a module's `impl` is there once the `use` of the module has
/// run, as the module's functions are: called before, it says so (`E1305`)
/// in words about the module, not about the table.
#[test]
fn a_modules_impl_called_before_its_use_says_so() {
    let lib = "strength medium\n\
pub interface Shown {\n  pull show2(self) -> Text\n}\n\
impl Shown for Int {\n  pull show2(self) -> Text { snuff \"int\" }\n}\n\
pub pull hello() -> Text { snuff \"hello\" }\n";
    let early = "strength medium\n\
pull shown() -> Text { snuff 5.show2() }\n\
exhale shown()\n\
use lib.{Shown, hello}\n\
exhale hello()\n";
    let (_dir, path) = program(&[("s.cigar", early), ("lib.cigar", lib)]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    let (code, out, err) = run(&path);
    assert_ne!(code, 0);
    assert_eq!(out, "");
    assert!(
        err.contains("E1305 an `impl` of module `lib` is called before the module has run as far as the `impl`"),
        "{err}"
    );
    // The same function, called once the `use` has run.
    let later = "strength medium\n\
pull shown() -> Text { snuff 5.show2() }\n\
use lib.{Shown, hello}\n\
exhale shown()\n\
exhale hello()\n";
    let (_dir, path) = program(&[("s.cigar", later), ("lib.cigar", lib)]);
    let (code, out, err) = run(&path);
    assert_eq!((code, out.as_str()), (0, "int\nhello\n"), "{err}");
}

/// A program that writes where the checker cannot follow keeps every
/// check, its modules' too: the same `impl`s are found.
#[test]
fn a_program_that_keeps_every_check_finds_the_same_impls() {
    let lib = "strength medium\n\
pub interface Sized2 {\n  pull size(self) -> Int\n  pull scaled(self, k: Int) -> Int { snuff self.size() * k }\n}\n\
pub record P { n: Int }\n\
impl Sized2 for P {\n  pull size(self) -> Int { snuff self.n }\n}\n\
pub pull size_twice<T: Sized2>(x: T) -> Int { snuff x.scaled(2) }\n";
    let main = "strength medium\n\
use lib.{P, Sized2, size_twice}\n\
record Q { m: Int }\n\
impl Sized2 for Q {\n  pull size(self) -> Int { snuff self.m + 1 }\n}\n\
roll xs: List<Int> = [1]\n\
stick loose: Any = xs\n\
loose.push(2)\n\
exhale size_twice(Q { m: 4 })\n\
exhale size_twice(P { n: 4 })\n\
exhale P { n: 5 }.scaled(xs.len())\n";
    let (_dir, path) = program(&[("s.cigar", main), ("lib.cigar", lib)]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    assert!(c.map.as_ref().unwrap().keeps_checks);
    let (code, out, err) = run(&path);
    assert_eq!((code, out.as_str()), (0, "10\n8\n10\n"), "{err}");
}

/// What a wrong value meets at a module's `impl`, reached from another
/// file: the function's own check of its parameter, in the method's words.
#[test]
fn a_modules_impl_tests_what_another_file_hands_it() {
    let lib = "strength medium\n\
pub interface Sized2 {\n  pull scaled(self, k: Int) -> Int\n}\n\
pub record P { n: Int }\n\
impl Sized2 for P {\n  pull scaled(self, k: Int) -> Int { snuff self.n * k }\n}\n";
    let main = "strength medium\n\
use lib.{P, Sized2}\n\
stick a: Any = P { n: 2 }\n\
stick k: Any = \"three\"\n\
exhale a.scaled(3)\n\
exhale a.scaled(k)\n";
    let (_dir, path) = program(&[("s.cigar", main), ("lib.cigar", lib)]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    let (code, out, err) = run(&path);
    assert_eq!(out, "6\n", "{err}");
    assert_ne!(code, 0);
    assert!(
        err.contains("E1210") && err.contains("scaled: k should be Int"),
        "{err}"
    );
}

/// A module's generic function brought in by name is checked against its
/// signature, as `lib.f(x)` is: its arguments, its result and its bounds.
#[test]
fn a_modules_generic_function_by_name_has_its_signature() {
    let lib = "strength medium\n\
pub interface Named {\n  pull id(self) -> Int\n}\n\
pub pull id_twice<T: Named>(x: T) -> Int { snuff x.id() * 2 }\n\
pub pull first<T>(xs: List<T>) -> T { snuff xs[0] }\n";
    for (line, code, part) in [
        (
            "exhale id_twice(Plain { n: 1 })",
            "E1230",
            "`Plain` doesn't implement `Named`",
        ),
        ("exhale first(3)", "E1201", "found `Int`"),
        (
            "stick t: Text = first([1, 2])",
            "E1201",
            "expected `Text`, found `Int`",
        ),
    ] {
        let main = format!(
            "strength medium\nuse lib.{{Named, id_twice, first}}\nrecord Plain {{ n: Int }}\n{line}\n"
        );
        let (_dir, path) = program(&[("s.cigar", &main), ("lib.cigar", lib)]);
        let c = check(&path);
        let first = c
            .errors
            .first()
            .map(|d| format!("{} {}", d.code, d.message));
        assert!(
            first
                .as_ref()
                .is_some_and(|m| m.starts_with(code) && m.contains(part)),
            "{line}: want {code} with `{part}`, got {:?}",
            said(&c)
        );
        // The hint names no line of this file for the module's signature.
        if code == "E1230" {
            let hint = c.errors[0].hint.clone().unwrap_or_default();
            assert!(
                hint.contains("`T: Named`") && !hint.contains("on line"),
                "{hint}"
            );
        }
    }
    // A local of the same name is the local.
    let main = "strength medium\nuse lib.{first}\n\
pull f(first: (Int) -> Int) -> Int { snuff first(3) }\n\
exhale f(pack(n: Int) => n + 1)\nexhale first([7])\n";
    let (_dir, path) = program(&[("s.cigar", main), ("lib.cigar", lib)]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    assert_eq!(run(&path).1, "4\n7\n");
}

/// A module that names a standard interface leaves it the prelude's: the
/// program's own sets, derives and bounds mean what they meant.
#[test]
fn a_standard_interface_a_module_names_is_still_the_preludes() {
    let lib = "strength medium\n\
pub record K derive(Hash, Eq) { n: Int }\n\
pub pull uniq(xs: List<Int>) -> Int {\n  roll s: Set<Int> = Set.new()\n  for x in xs { s.add(x) }\n  snuff s.len()\n}\n";
    let main = "strength medium\n\
use lib.{K, uniq}\n\
record J derive(Hash, Eq) { t: Text }\n\
roll s: Set<J> = Set.new()\n\
s.add(J { t: \"a\" })\n\
s.add(J { t: \"a\" })\n\
roll ks: Set<K> = Set.new()\n\
ks.add(K { n: 1 })\n\
exhale s.len() + ks.len()\n\
exhale uniq([1, 2, 2])\n\
exhale K { n: 1 } == K { n: 1 }\n";
    let (_dir, path) = program(&[("s.cigar", main), ("lib.cigar", lib)]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    let text = &c.source_as_cigscript_saw_it;
    // Once in the program, whichever file asked.
    for once in [
        "pull _cg_impl_Hash_Int_hash(",
        "pull _cg_km_find(",
        "pull _cg_d_eq(",
    ] {
        assert_eq!(text.matches(once).count(), 1, "{once}");
    }
    let (code, out, err) = run(&path);
    assert_eq!((code, out.as_str()), (0, "2\n2\ntrue\n"), "{err}");
}

/// #69: a name that is no type is refused as before, and the hint names the
/// module that has it: one the program already uses, or a file beside it.
#[test]
fn the_hint_names_the_module_that_has_the_type() {
    let boxes = "strength medium\npub record Box<T> { item: T }\nrecord Hidden { n: Int }\n";
    let main = "strength medium\nrecord Holder { b: Box<Int> }\nexhale 1\n";
    let (_dir, path) = program(&[("s.cigar", main), ("tools/boxes.cigar", boxes)]);
    let c = check(&path);
    assert_eq!(c.errors[0].code, "E1202", "{:?}", said(&c));
    assert_eq!(
        c.errors[0].hint.as_deref(),
        Some("module `tools.boxes` has a `Box`: `use tools.boxes.{Box}`")
    );
    // Nothing has it: no hint about a module. A private one is not offered.
    for name in ["Crate", "Hidden"] {
        let main = format!("strength medium\nrecord Holder {{ b: {name} }}\nexhale 1\n");
        let (_dir, path) = program(&[("s.cigar", &main), ("tools/boxes.cigar", boxes)]);
        let c = check(&path);
        assert_eq!(c.errors[0].code, "E1202", "{:?}", said(&c));
        assert!(
            !c.errors[0]
                .hint
                .clone()
                .unwrap_or_default()
                .contains("module"),
            "{:?}",
            c.errors[0].hint
        );
    }
}

/// #69: `use` after the declaration that names the module's record, and a
/// module's record that is a field in the module that uses it.
#[test]
fn a_modules_record_is_a_type_wherever_the_file_declares() {
    let boxes = "strength medium\npub record Box<T> { item: T }\n\
pub pull boxed<T>(item: T) -> Box<T> { snuff Box { item: item } }\n";
    let main = "strength medium\n\
record Holder { b: Box<Int>, c: boxes.Box<Text>? }\n\
use boxes\n\
use boxes.{Box, boxed}\n\
stick h = Holder { b: boxed(7), c: null }\n\
exhale h.b.item\n";
    let (_dir, path) = program(&[("s.cigar", main), ("boxes.cigar", boxes)]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    assert_eq!(run(&path).1, "7\n");
}

/// Two modules of one program that declare one name: said at the second
/// `use`, not as text cig refuses.
#[test]
fn two_modules_with_one_name_are_said_at_the_use() {
    let a =
        "strength medium\nrecord Node { n: Int }\npub pull a1() -> Int { snuff Node { n: 1 }.n }\n";
    let b = "strength medium\nrecord Node { t: Text }\npub pull b1() -> Text { snuff Node { t: \"x\" }.t }\n";
    let main = "strength medium\nuse a\nuse b\nexhale a.a1()\nexhale b.b1()\n";
    let (_dir, path) = program(&[("s.cigar", main), ("a.cigar", a), ("b.cigar", b)]);
    let c = check(&path);
    assert_eq!(c.errors.len(), 1, "{:?}", said(&c));
    let d = &c.errors[0];
    assert_eq!((d.code, d.line), ("E1214", Some(3)), "{:?}", said(&c));
    assert!(
        d.message
            .contains("modules `a` and `b` both declare `Node`"),
        "{}",
        d.message
    );
    // One module through two others is one module.
    let shared = "strength medium\npub record Node { n: Int }\n";
    let a = "strength medium\nuse shared.{Node}\npub pull a1() -> Node { snuff Node { n: 1 } }\n";
    let b = "strength medium\nuse shared.{Node}\npub pull b1(x: Node) -> Int { snuff x.n }\n";
    let main = "strength medium\nuse a\nuse b\nexhale b.b1(a.a1())\n";
    let (_dir, path) = program(&[
        ("s.cigar", main),
        ("a.cigar", a),
        ("b.cigar", b),
        ("shared.cigar", shared),
    ]);
    let c = check(&path);
    assert!(c.ok(), "{:?}", said(&c));
    assert_eq!(run(&path).1, "1\n");
}

/// `pub` is used by definition: a `pub stick` no function of its own module
/// reads gets no W1232, in the module and in the program that uses it. One
/// that is not `pub` still does.
#[test]
fn a_pub_stick_is_not_never_used() {
    let lib = "strength medium\npub stick LIMIT: Int = 10\npub roll count: Int = 0\nstick spare: Int = 1\n";
    let main = "strength medium\nuse lib.{LIMIT}\nexhale LIMIT\n";
    let (_dir, path) = program(&[("s.cigar", main), ("lib.cigar", lib)]);
    let warned = |file: &Path| -> Vec<String> {
        let src = std::fs::read_to_string(file).unwrap();
        let c = check_file_source(Kind::Cigar, &src, None, Some(file));
        assert!(c.ok(), "{:?}", said(&c));
        c.warnings
            .iter()
            .map(|d| format!("{} {}", d.code, d.message))
            .collect()
    };
    assert_eq!(
        warned(&path.with_file_name("lib.cigar")),
        ["W1232 `spare` is never used"]
    );
    assert!(warned(&path).is_empty(), "{:?}", warned(&path));
    // And so `--deny warnings` passes a module that only gives.
    let lib = "strength medium\npub stick LIMIT: Int = 10\n";
    let (_dir, path) = program(&[("lib.cigar", lib)]);
    let deny = Deny {
        warnings: true,
        ..Deny::default()
    };
    let c = check_file_source_deny(Kind::Cigar, lib, None, Some(&path), deny);
    assert!(c.ok(), "{:?}", said(&c));
}
