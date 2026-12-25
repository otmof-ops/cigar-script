// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// reverse-complement FILE: each sequence of a FASTA file written backwards with every letter's complement,
// in capitals, 60 letters a line, under its own header.

use std::io::{self, BufWriter, Write};

const WIDTH: usize = 60;

fn flush_sequence(out: &mut impl Write, seq: &[u8], complement: &[u8; 256]) -> io::Result<()> {
    let mut line = Vec::with_capacity(WIDTH + 1);
    let mut left = seq.len();
    while left > 0 {
        let width = left.min(WIDTH);
        line.clear();
        for _ in 0..width {
            left -= 1;
            line.push(complement[seq[left] as usize]);
        }
        line.push(b'\n');
        out.write_all(&line)?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let path = std::env::args().nth(1).expect("reverse-complement FILE");
    let file = std::fs::read(path)?;
    let mut complement = [0u8; 256];
    for (i, slot) in complement.iter_mut().enumerate() {
        *slot = i as u8;
    }
    for (from, to) in b"ACGTUMRWSYKVHDBN".iter().zip(b"TGCAAKYWSRMBDHVN") {
        complement[*from as usize] = *to;
        complement[from.to_ascii_lowercase() as usize] = *to;
    }
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let mut seq = Vec::new();
    let text = file.strip_suffix(b"\n").unwrap_or(&file);
    for line in text.split(|&b| b == b'\n') {
        if line.first() == Some(&b'>') {
            flush_sequence(&mut out, &seq, &complement)?;
            seq.clear();
            out.write_all(line)?;
            out.write_all(b"\n")?;
        } else {
            seq.extend_from_slice(line);
        }
    }
    flush_sequence(&mut out, &seq, &complement)?;
    out.flush()
}
