// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// k-nucleotide FILE: the sequence named THREE of a FASTA file, in capitals. Every window of 1 and of 2 letters is
// counted in a hash table and printed, most frequent first; then the count of five given strings, each found by
// counting every window of its length.

use std::collections::HashMap;
use std::io::{self, BufWriter, Write};

fn count_windows(seq: &[u8], width: usize) -> HashMap<&[u8], u64> {
    let mut counts = HashMap::new();
    if width <= seq.len() {
        for window in seq.windows(width) {
            *counts.entry(window).or_insert(0) += 1;
        }
    }
    counts
}

fn print_all(out: &mut impl Write, seq: &[u8], width: usize) -> io::Result<()> {
    let mut found: Vec<(&[u8], u64)> = count_windows(seq, width).into_iter().collect();
    found.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(y.0)));
    for (key, count) in found {
        writeln!(out, "{} {}", String::from_utf8_lossy(key), count)?;
    }
    writeln!(out)
}

fn print_one(out: &mut impl Write, seq: &[u8], wanted: &str) -> io::Result<()> {
    let counts = count_windows(seq, wanted.len());
    writeln!(
        out,
        "{}\t{}",
        counts.get(wanted.as_bytes()).copied().unwrap_or(0),
        wanted
    )
}

fn main() -> io::Result<()> {
    let path = std::env::args().nth(1).expect("k-nucleotide FILE");
    let file = std::fs::read(path)?;
    let mut seq = Vec::new();
    let mut wanted = false;
    for line in file.split(|&b| b == b'\n') {
        if line.first() == Some(&b'>') {
            wanted = line.starts_with(b">THREE");
        } else if wanted {
            seq.extend(line.iter().map(u8::to_ascii_uppercase));
        }
    }
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    print_all(&mut out, &seq, 1)?;
    print_all(&mut out, &seq, 2)?;
    for wanted in [
        "GGT",
        "GGTA",
        "GGTATT",
        "GGTATTTTAATT",
        "GGTATTTTAATTTATAGT",
    ] {
        print_one(&mut out, &seq, wanted)?;
    }
    out.flush()
}
