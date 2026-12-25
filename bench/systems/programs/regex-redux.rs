// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// regex-redux FILE: a FASTA file with its headers and line ends taken out, searched for nine patterns and then
// rewritten by five. The matcher is this program's own, for the patterns the benchmark uses: alternatives of
// letters and sets of letters, a set repeated with `*`. Leftmost match, first alternative, longest repeat.

struct Atom {
    takes: [bool; 256],
    star: bool,
}

type Alternative = Vec<Atom>;
type Pattern = Vec<Alternative>;

fn compile(source: &str) -> Pattern {
    let src = source.as_bytes();
    let mut pattern: Pattern = vec![Vec::new()];
    let mut i = 0;
    while i < src.len() {
        let c = src[i];
        let alt = pattern.last_mut().expect("a pattern has an alternative");
        if c == b'|' {
            pattern.push(Vec::new());
        } else if c == b'*' {
            alt.last_mut().expect("`*` follows an atom").star = true;
        } else if c == b'[' {
            let mut atom = Atom {
                takes: [false; 256],
                star: false,
            };
            let mut negated = false;
            i += 1;
            if src[i] == b'^' {
                negated = true;
                i += 1;
            }
            while src[i] != b']' {
                atom.takes[src[i] as usize] = true;
                i += 1;
            }
            if negated {
                for slot in atom.takes.iter_mut() {
                    *slot = !*slot;
                }
            }
            alt.push(atom);
        } else {
            if c == b'\\' {
                i += 1;
            }
            let mut atom = Atom {
                takes: [false; 256],
                star: false,
            };
            atom.takes[src[i] as usize] = true;
            alt.push(atom);
        }
        i += 1;
    }
    pattern
}

// where a match of alt's atoms from `at` on ends, starting at text[from]; None when there is none
fn match_here(alt: &[Atom], at: usize, text: &[u8], from: usize) -> Option<usize> {
    if at == alt.len() {
        return Some(from);
    }
    let atom = &alt[at];
    if atom.star {
        let mut end = from;
        while end < text.len() && atom.takes[text[end] as usize] {
            end += 1;
        }
        loop {
            if let Some(rest) = match_here(alt, at + 1, text, end) {
                return Some(rest);
            }
            if end == from {
                return None;
            }
            end -= 1;
        }
    }
    if from < text.len() && atom.takes[text[from] as usize] {
        return match_here(alt, at + 1, text, from + 1);
    }
    None
}

fn match_at(pattern: &Pattern, text: &[u8], from: usize) -> Option<usize> {
    pattern
        .iter()
        .filter_map(|alt| match_here(alt, 0, text, from))
        .find(|&end| end > from)
}

fn count_matches(source: &str, text: &[u8]) -> usize {
    let pattern = compile(source);
    let mut count = 0;
    let mut at = 0;
    while at < text.len() {
        match match_at(&pattern, text, at) {
            None => at += 1,
            Some(end) => {
                count += 1;
                at = end;
            }
        }
    }
    count
}

fn replace_all(source: &str, with: &str, text: &[u8]) -> Vec<u8> {
    let pattern = compile(source);
    let mut out = Vec::new();
    let mut at = 0;
    let mut kept = 0;
    while at < text.len() {
        match match_at(&pattern, text, at) {
            None => at += 1,
            Some(end) => {
                out.extend_from_slice(&text[kept..at]);
                out.extend_from_slice(with.as_bytes());
                at = end;
                kept = end;
            }
        }
    }
    out.extend_from_slice(&text[kept..]);
    out
}

fn main() -> std::io::Result<()> {
    const VARIANTS: [&str; 9] = [
        "agggtaaa|tttaccct",
        "[cgt]gggtaaa|tttaccc[acg]",
        "a[act]ggtaaa|tttacc[agt]t",
        "ag[act]gtaaa|tttac[agt]ct",
        "agg[act]taaa|ttta[agt]cct",
        "aggg[acg]aaa|ttt[cgt]ccct",
        "agggt[cgt]aa|tt[acg]accct",
        "agggta[cgt]a|t[acg]taccct",
        "agggtaa[cgt]|[acg]ttaccct",
    ];
    const REWRITES: [(&str, &str); 5] = [
        ("tHa[Nt]", "<4>"),
        ("aND|caN|Ha[DS]|WaS", "<3>"),
        ("a[NSt]|BY", "<2>"),
        ("<[^>]*>", "|"),
        ("\\|[^|][^|]*\\|", "-"),
    ];
    let path = std::env::args().nth(1).expect("regex-redux FILE");
    let file = std::fs::read(path)?;
    let mut text = Vec::with_capacity(file.len());
    for line in file.split(|&b| b == b'\n') {
        if line.first() != Some(&b'>') {
            text.extend_from_slice(line);
        }
    }
    let cleaned = text.len();
    for variant in VARIANTS {
        println!("{variant} {}", count_matches(variant, &text));
    }
    for (from, to) in REWRITES {
        text = replace_all(from, to, &text);
    }
    println!("\n{}\n{}\n{}", file.len(), cleaned, text.len());
    Ok(())
}
