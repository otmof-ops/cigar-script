// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// hashmap N: N inserts of generated keys, N lookups that hit and N that miss, then every other key removed.
// Prints the size after the inserts, the sum of the values found, the misses that hit, and the size at the end.

use std::collections::HashMap;

fn next_key(x: i64) -> i64 {
    (x * 1103515245 + 12345) % 2147483648
}

fn main() {
    let n: i64 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(1000);
    let mut m: HashMap<i64, i64> = HashMap::new();
    let mut x = 42;
    for i in 0..n {
        x = next_key(x);
        m.insert(x, i);
    }
    println!("{}", m.len());
    let mut sum = 0;
    let mut wrong = 0;
    x = 42;
    for _ in 0..n {
        x = next_key(x);
        if let Some(value) = m.get(&x) {
            sum += value;
        }
        if m.contains_key(&(x + 2147483648)) {
            wrong += 1;
        }
    }
    println!("{sum}\n{wrong}");
    x = 42;
    for i in 0..n {
        x = next_key(x);
        if i % 2 == 0 {
            m.remove(&x);
        }
    }
    println!("{}", m.len());
}
