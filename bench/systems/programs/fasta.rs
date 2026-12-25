// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fasta N: three DNA sequences in FASTA form, 60 letters a line: 2N letters of one repeated string, then 3N and
// 5N letters drawn by a linear congruential generator from two tables of cumulative probabilities.

use std::io::{self, BufWriter, Write};

const WIDTH: usize = 60;

const ALU: &[u8] =
    b"GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGA\
CCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCA\
GCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCC\
AGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA";

const IUB: &[(u8, f64)] = &[
    (b'a', 0.27),
    (b'c', 0.12),
    (b'g', 0.12),
    (b't', 0.27),
    (b'B', 0.02),
    (b'D', 0.02),
    (b'H', 0.02),
    (b'K', 0.02),
    (b'M', 0.02),
    (b'N', 0.02),
    (b'R', 0.02),
    (b'S', 0.02),
    (b'V', 0.02),
    (b'W', 0.02),
    (b'Y', 0.02),
];
const HOMO: &[(u8, f64)] = &[
    (b'a', 0.3029549426680),
    (b'c', 0.1979883004921),
    (b'g', 0.1975473066391),
    (b't', 0.3015094502008),
];

struct Random {
    seed: i64,
}

impl Random {
    fn next(&mut self) -> f64 {
        self.seed = (self.seed * 3877 + 29573) % 139968;
        self.seed as f64 / 139968.0
    }
}

fn repeat(out: &mut impl Write, header: &str, text: &[u8], mut count: usize) -> io::Result<()> {
    let mut at = 0;
    let mut line = Vec::with_capacity(WIDTH + 1);
    out.write_all(header.as_bytes())?;
    while count > 0 {
        let width = count.min(WIDTH);
        line.clear();
        for _ in 0..width {
            line.push(text[at]);
            at += 1;
            if at == text.len() {
                at = 0;
            }
        }
        line.push(b'\n');
        out.write_all(&line)?;
        count -= width;
    }
    Ok(())
}

fn draw(
    out: &mut impl Write,
    header: &str,
    table: &[(u8, f64)],
    mut count: usize,
    random: &mut Random,
) -> io::Result<()> {
    let mut cumulative = Vec::with_capacity(table.len());
    let mut total = 0.0;
    for (_, weight) in table {
        total += weight;
        cumulative.push(total);
    }
    let kinds = table.len();
    let mut line = Vec::with_capacity(WIDTH + 1);
    out.write_all(header.as_bytes())?;
    while count > 0 {
        let width = count.min(WIDTH);
        line.clear();
        for _ in 0..width {
            let r = random.next();
            let mut pick = kinds - 1;
            for (k, limit) in cumulative[..kinds - 1].iter().enumerate() {
                if r < *limit {
                    pick = k;
                    break;
                }
            }
            line.push(table[pick].0);
        }
        line.push(b'\n');
        out.write_all(&line)?;
        count -= width;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(1000);
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let mut random = Random { seed: 42 };
    repeat(&mut out, ">ONE Homo sapiens alu\n", ALU, n * 2)?;
    draw(
        &mut out,
        ">TWO IUB ambiguity codes\n",
        IUB,
        n * 3,
        &mut random,
    )?;
    draw(
        &mut out,
        ">THREE Homo sapiens frequency\n",
        HOMO,
        n * 5,
        &mut random,
    )?;
    out.flush()
}
