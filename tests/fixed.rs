// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
//! The table of what cig fixes about a built-in's result
//! (`src/typeck/fixed.rs`) is a list of claims about cig. This asks cig:
//! every row is called a few hundred times with arguments of every kind its
//! signature takes, and what comes back has to be what the row says, unless
//! the call raised. A row cig never answers for (every call raised) fails
//! too: what the test cannot call is not in the table.

use std::collections::BTreeMap;
use std::process::{Command, Stdio};

use cigarscript::typeck::fixed::{params, Gives, On, Row, ROWS};
use cigarscript::types::Ty;

/// xorshift64*.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n.max(1)
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len())]
    }
}

/// A value of one kind, written out. The kind is what cig's `type_of`
/// says of it.
fn of_kind(rng: &mut Rng, kind: &str) -> String {
    match kind {
        "int" => rng
            .pick(&[
                "0",
                "1",
                "-1",
                "2",
                "7",
                "42",
                "-1000",
                "65536",
                "2147483648",
            ])
            .to_string(),
        "float" => rng
            .pick(&["0.0", "1.5", "-2.25", "0.1", "3.0", "1e10", "-0.5"])
            .to_string(),
        "string" => rng
            .pick(&[
                "\"\"",
                "\"a\"",
                "\"abc def\"",
                "\"12\"",
                "\"3.5\"",
                "\"A,b,c\"",
                "\"  x \"",
                "\"x\\ny\"",
            ])
            .to_string(),
        "bool" => rng.pick(&["true", "false"]).to_string(),
        "null" => "null".to_string(),
        "list" => {
            let n = rng.below(3);
            let items: Vec<String> = (0..n).map(|_| of_kind(rng, "int")).collect();
            format!("[{}]", items.join(", "))
        }
        "map" => format!("{{a: {}}}", of_kind(rng, "int")),
        other => panic!("no values of kind {other}"),
    }
}

const ANYTHING: &[&str] = &["int", "float", "string", "bool", "null", "list", "map"];

/// An argument for a parameter of type `t`, with its kind. `item` is the
/// kind of what the list or map the method is called on holds.
fn argument(rng: &mut Rng, t: &Ty, item: &str) -> (String, String) {
    let scalar = |rng: &mut Rng, k: &str| (of_kind(rng, k), k.to_string());
    match t {
        Ty::Int => scalar(rng, "int"),
        // A whole number fits a `Float`.
        Ty::Float => {
            let k = rng.pick(&["float", "float", "int"]);
            scalar(rng, k)
        }
        Ty::Text | Ty::Path => scalar(rng, "string"),
        Ty::Bool => scalar(rng, "bool"),
        Ty::Null => scalar(rng, "null"),
        Ty::Opt(inner) => {
            if rng.below(3) == 0 {
                scalar(rng, "null")
            } else {
                argument(rng, inner, item)
            }
        }
        Ty::Param(p) if p == "T" || p == "V" => scalar(rng, item),
        Ty::List(inner) | Ty::ListView(inner) => {
            let n = rng.below(4);
            let items: Vec<String> = (0..n).map(|_| argument(rng, inner, item).0).collect();
            (format!("[{}]", items.join(", ")), "list".to_string())
        }
        Ty::Map(inner) => {
            let v = argument(rng, inner, item).0;
            (format!("{{a: {v}, b: {v}}}"), "map".to_string())
        }
        Ty::Fn(ps, _) => {
            let names = ["a", "b", "c"];
            let head = names[..ps.len().min(3)].join(", ");
            let body = match rng.below(4) {
                0 => "true".to_string(),
                1 => "false".to_string(),
                2 if !ps.is_empty() => "a".to_string(),
                _ => "1".to_string(),
            };
            (format!("pack({head}) => {body}"), "function".to_string())
        }
        // `Any`, or a type parameter of the function's own: every kind.
        _ => {
            let k = rng.pick(ANYTHING);
            scalar(rng, k)
        }
    }
}

/// What one call must give back.
enum Want {
    /// One of these kinds.
    Kind(Vec<String>),
    /// A list whose items are of these kinds.
    ListOf(Vec<String>),
    /// The row says nothing of a call with these arguments.
    Unsaid,
}

struct Call {
    row: usize,
    text: String,
    want: Want,
}

/// One call of a row, with arguments of kinds its signature takes.
fn call(rng: &mut Rng, i: usize, r: &Row) -> Call {
    let (ps, optional, rest) =
        params(r).unwrap_or_else(|| panic!("no signature for {:?} {}", r.on, r.name));
    // What the list or map it is called on holds.
    let item = match r.on {
        On::List => rng.pick(&["int", "float", "string", "bool", "list"]),
        On::Map => rng.pick(&["int", "string", "float"]),
        _ => "int",
    };
    let count = match r.args {
        Some(n) => n,
        None => {
            let least = ps.len() - optional;
            let most = if rest.is_some() {
                ps.len() + 2
            } else {
                ps.len()
            };
            least + rng.below(most - least + 1)
        }
    };
    let mut args = Vec::new();
    let mut kinds = Vec::new();
    for k in 0..count {
        let t = ps.get(k).or(rest.as_ref()).unwrap_or(&Ty::Any);
        let (text, kind) = argument(rng, t, item);
        args.push(text);
        kinds.push(kind);
    }
    let args = args.join(", ");
    let name = r.name;
    let text = match r.on {
        On::Global => format!("{name}({args})"),
        On::Module(m) => format!("{m}.{name}({args})"),
        On::Text => format!("{}.{name}({args})", of_kind(rng, "string")),
        On::List => {
            let n = rng.below(5);
            let items: Vec<String> = (0..n).map(|_| of_kind(rng, item)).collect();
            format!("[{}].{name}({args})", items.join(", "))
        }
        On::Map => {
            let entries: Vec<String> = ["a", "b", "12"][..rng.below(4).min(3)]
                .iter()
                .map(|k| format!("\"{k}\": {}", of_kind(rng, item)))
                .collect();
            format!("{{{}}}.{name}({args})", entries.join(", "))
        }
    };
    let one = |k: &str| Want::Kind(vec![k.to_string()]);
    let item = item.to_string();
    let want = match r.gives {
        Gives::Int => one("int"),
        Gives::Number => Want::Kind(vec!["int".into(), "float".into()]),
        Gives::Text => one("string"),
        Gives::Bool => one("bool"),
        Gives::Null => one("null"),
        Gives::Texts => Want::ListOf(vec!["string".into()]),
        Gives::Ints => Want::ListOf(vec!["int".into()]),
        Gives::TextOrNull => Want::Kind(vec!["string".into(), "null".into()]),
        Gives::ItsItems | Gives::ItsValues => Want::ListOf(vec![item]),
        Gives::AnItemOrNull | Gives::AValueOrNull => Want::Kind(vec![item, "null".into()]),
        Gives::AnItem => Want::Kind(vec![item]),
        Gives::HeldOrDefault => Want::Kind(vec![item, kinds.last().cloned().unwrap_or_default()]),
        // Said of numbers only: `math.min` of one list gives an item of it.
        Gives::AnArgument if kinds.iter().all(|k| k == "int" || k == "float") => Want::Kind(kinds),
        Gives::AnArgument => Want::Unsaid,
    };
    Call { row: i, text, want }
}

const CALLS_A_ROW: usize = 300;

#[test]
fn every_row_is_what_cig_gives() {
    let mut rng = Rng(0x5EED_F1ED);
    let mut calls = Vec::new();
    for (i, r) in ROWS.iter().enumerate() {
        for _ in 0..CALLS_A_ROW {
            calls.push(call(&mut rng, i, r));
        }
    }
    // One script: each call says its number and the kind of what it gave,
    // or that it raised.
    let mut script = String::from(
        "pull kind_of(r) {\n  if type_of(r) != \"list\" { snuff type_of(r) }\n  roll ks = []\n  \
         for x in r {\n    if not ks.contains(type_of(x)) { ks.push(type_of(x)) }\n  }\n  \
         snuff \"list:\" + ks.join(\",\")\n}\n",
    );
    for (n, c) in calls.iter().enumerate() {
        script.push_str(&format!(
            "try {{ exhale \"{n} \" + kind_of({}) }} ashtray e {{ exhale \"{n} raised\" }}\n",
            c.text
        ));
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("rows.cig"), &script).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cigar"))
        .arg("--plain")
        .arg("run")
        .arg("--max-steps")
        .arg("0")
        .arg("rows.cig")
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("CIGSCRIPT_HOME", dir.path().join("cig"))
        .env("CIG_SEAL_KEY", "file")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .expect("cigar runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let said: BTreeMap<usize, &str> = stdout
        .lines()
        .filter_map(|l| {
            let (n, k) = l.split_once(' ')?;
            Some((n.parse().ok()?, k))
        })
        .collect();
    assert_eq!(
        said.len(),
        calls.len(),
        "the script stopped early: {}",
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .find(|l| l.starts_with("error"))
            .unwrap_or("no error line")
    );
    let mut answered = vec![0usize; ROWS.len()];
    let mut wrong: BTreeMap<usize, String> = BTreeMap::new();
    for (n, c) in calls.iter().enumerate() {
        let k = said[&n];
        if k == "raised" {
            continue;
        }
        if !matches!(c.want, Want::Unsaid) {
            answered[c.row] += 1;
        }
        // A list says `list:` and the kinds of its items.
        let top = k.split(':').next().unwrap_or(k);
        let ok = match &c.want {
            Want::Kind(ks) => ks.iter().any(|w| w == top),
            Want::ListOf(ks) => k.strip_prefix("list:").is_some_and(|items| {
                items.is_empty() || items.split(',').all(|i| ks.iter().any(|w| w == i))
            }),
            Want::Unsaid => true,
        };
        if !ok {
            wrong
                .entry(c.row)
                .or_insert_with(|| format!("`{}` gave {k}", c.text));
        }
    }
    let mut failures = Vec::new();
    for (i, r) in ROWS.iter().enumerate() {
        if let Some(w) = wrong.get(&i) {
            failures.push(format!("{:?} {} is not {:?}: {w}", r.on, r.name, r.gives));
        } else if answered[i] == 0 {
            failures.push(format!(
                "{:?} {}: every call raised, so the test cannot say what it gives",
                r.on, r.name
            ));
        }
    }
    let total: usize = answered.iter().sum();
    println!(
        "fixed: {} rows, {} calls, {total} answered, {} raised, {} rows wrong",
        ROWS.len(),
        calls.len(),
        calls.len() - total,
        failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// What the checker takes `op=` for (`stays_a` in `src/typeck/mod.rs`), asked of cig: what
/// a place holds stays what it was, or cig raises an error.
#[test]
fn what_a_place_holds_stays_what_it_was() {
    // What it holds, the signs, what is given, and what it may hold then.
    type Claim = (
        &'static [&'static str],
        &'static [&'static str],
        &'static [&'static str],
        &'static [&'static str],
    );
    let claims: &[Claim] = &[
        // A `Float` holds a whole number too. (`2 * "ab"` is a text.)
        (
            &["int", "float"],
            &["+", "-", "/"],
            ANYTHING,
            &["int", "float"],
        ),
        (
            &["int", "float"],
            &["*"],
            &["int", "float"],
            &["int", "float"],
        ),
        (&["string"], &["+"], ANYTHING, &["string"]),
        (&["int"], &["+", "-", "*"], &["int"], &["int"]),
        (&["list"], &["+"], &["list"], &["list"]),
    ];
    let mut rng = Rng(0x0F0F_1E1D);
    let (mut script, mut wants) = (String::new(), Vec::new());
    for claim in claims {
        let (held, signs, given, may) = *claim;
        for _ in 0..CALLS_A_ROW {
            let held = rng.pick(held);
            let (kind, sign) = (rng.pick(given), rng.pick(signs));
            let (x, v) = (of_kind(&mut rng, held), of_kind(&mut rng, kind));
            let n = wants.len();
            script.push_str(&format!(
                "try {{ roll x = {x}; x {sign}= {v}; exhale \"{n} \" + type_of(x) }} \
                 ashtray e {{ exhale \"{n} raised\" }}\n"
            ));
            wants.push((format!("{x} {sign}= {v}"), may));
        }
    }
    let (said, stderr) = lines_of(&script);
    assert_eq!(
        said.len(),
        wants.len(),
        "the script stopped early: {stderr}"
    );
    let mut held = 0;
    for (n, (text, may)) in wants.iter().enumerate() {
        let got = said[&n].as_str();
        assert!(
            got == "raised" || may.contains(&got),
            "`{text}` leaves {got}"
        );
        held += usize::from(got != "raised");
    }
    assert!(
        held > wants.len() / 3,
        "cig answered {held} of {}",
        wants.len()
    );
    println!("op=: {} asked, {held} answered", wants.len());
}

/// Runs `script`, each line of whose output is a number and what is said of it.
fn lines_of(script: &str) -> (BTreeMap<usize, String>, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("rows.cig"), script).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cigar"))
        .arg("--plain")
        .arg("run")
        .arg("--max-steps")
        .arg("0")
        .arg("rows.cig")
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("CIGSCRIPT_HOME", dir.path().join("cig"))
        .env("CIG_SEAL_KEY", "file")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .expect("cigar runs");
    let of = |l: &str| {
        let (n, said) = l.split_once(' ')?;
        Some((n.parse().ok()?, said.to_string()))
    };
    let said = String::from_utf8_lossy(&out.stdout);
    let said = said.lines().filter_map(of).collect();
    (said, String::from_utf8_lossy(&out.stderr).into_owned())
}

/// How much of cig's registry the table speaks for: said, not required.
#[test]
fn the_table_names_only_what_cig_has() {
    use cigscript::value::Value;
    let has = |on: On, name: &str| match on {
        On::Global => cigscript::stdlib::is_prelude_name(name),
        On::Module(m) => cigscript::stdlib::members(m).contains(&name),
        On::Text => cigscript::stdlib::method(&Value::str(""), name).is_some(),
        On::List => cigscript::stdlib::method(&Value::list(Vec::new()), name).is_some(),
        On::Map => cigscript::stdlib::method(&Value::map(Default::default()), name).is_some(),
    };
    let missing: Vec<String> = ROWS
        .iter()
        .filter(|r| !has(r.on, r.name))
        .map(|r| format!("{:?} {}", r.on, r.name))
        .collect();
    assert!(missing.is_empty(), "cig has no {}", missing.join(", "));
    let methods = |v: &Value| cigscript::stdlib::method_names(v).count();
    let of = |on: On| {
        ROWS.iter()
            .filter(|r| r.on == on && r.args.is_none_or(|n| n == 1))
            .count()
    };
    println!(
        "fixed: text {} of {} methods, list {} of {}, map {} of {}, math {} of {}",
        of(On::Text),
        methods(&Value::str("")),
        of(On::List),
        methods(&Value::list(Vec::new())),
        of(On::Map),
        methods(&Value::map(Default::default())),
        of(On::Module("math")),
        cigscript::stdlib::members("math").len(),
    );
}
