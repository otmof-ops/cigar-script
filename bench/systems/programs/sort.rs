// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// sort N: N generated whole numbers, sorted by the language's own sort.
// Prints the smallest, the middle one, the largest, and the sum of every thousandth.

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(1000);
    let mut xs: Vec<i64> = Vec::with_capacity(n);
    let mut x: i64 = 42;
    for _ in 0..n {
        x = (x * 1103515245 + 12345) % 2147483648;
        xs.push(x);
    }
    xs.sort_unstable();
    let sum: i64 = xs.iter().step_by(1000).sum();
    println!("{}\n{}\n{}\n{}", xs[0], xs[n / 2], xs[n - 1], sum);
}
