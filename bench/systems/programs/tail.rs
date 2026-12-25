// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// tail N: N equal small requests. Each builds a list of 32 texts, reads them back into a checksum, writes one
// line of answer and lets the list go. The harness times the gap between one answer and the next.

use std::io::Write;

const ITEMS: i64 = 32;

fn main() -> std::io::Result<()> {
    let n: i64 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(1000);
    // standard output is flushed at every line end, so each answer is one write
    let mut out = std::io::stdout().lock();
    let mut check: i64 = 0;
    for i in 0..n {
        let mut items: Vec<String> = Vec::new();
        for j in 0..ITEMS {
            items.push(format!("item-{}", i * 31 + j));
        }
        for j in 0..ITEMS {
            check =
                (check * 31 + items[j as usize].len() as i64 + (i * 31 + j) % 97) % 1_000_000_007;
        }
        writeln!(out, "{i} {check}")?;
    }
    Ok(())
}
