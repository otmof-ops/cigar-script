// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// pidigits N: the first N digits of pi by the unbounded spigot, ten a line. The whole numbers are this
// program's own: limbs of nine decimal digits, lowest first, in a vector. The state is three of them:
// n (the numerator), d (the denominator) and b, which stands for accumulator + 3n so that nothing is ever
// negative. A digit q = b / d is safe when (b mod d) + n < d.

use std::cmp::Ordering;

const BASE: i64 = 1_000_000_000;

type Big = Vec<i64>;

// a = a * m, m a small number
fn scale(a: &mut Big, m: i64) {
    if m == 0 {
        a.clear();
        return;
    }
    let mut carry = 0;
    for limb in a.iter_mut() {
        let v = *limb * m + carry;
        *limb = v % BASE;
        carry = v / BASE;
    }
    if carry > 0 {
        a.push(carry);
    }
}

// a = a * m + c * k, m and k small numbers
fn scale_add(a: &mut Big, m: i64, c: &Big, k: i64) {
    let mut carry = 0;
    let len = a.len().max(c.len());
    for i in 0..len {
        let mut v = carry;
        if i < a.len() {
            v += a[i] * m;
        }
        if i < c.len() {
            v += c[i] * k;
        }
        if i < a.len() {
            a[i] = v % BASE;
        } else {
            a.push(v % BASE);
        }
        carry = v / BASE;
    }
    if carry > 0 {
        a.push(carry);
    }
    while a.last() == Some(&0) {
        a.pop();
    }
}

fn compare(a: &Big, b: &Big) -> Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

// a - b * q, for a >= b * q
fn take(a: &Big, b: &Big, q: i64) -> Big {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0;
    for i in 0..a.len() {
        let mut v = a[i] - borrow;
        if i < b.len() {
            v -= b[i] * q;
        }
        borrow = 0;
        if v < 0 {
            borrow = (-v + BASE - 1) / BASE;
            v += borrow * BASE;
        }
        out.push(v);
    }
    while out.last() == Some(&0) {
        out.pop();
    }
    out
}

// a + b
fn sum(a: &Big, b: &Big) -> Big {
    let len = a.len().max(b.len());
    let mut out = Vec::with_capacity(len + 1);
    let mut carry = 0;
    for i in 0..len {
        let mut v = carry;
        if i < a.len() {
            v += a[i];
        }
        if i < b.len() {
            v += b[i];
        }
        out.push(v % BASE);
        carry = v / BASE;
    }
    if carry > 0 {
        out.push(carry);
    }
    out
}

// the top of a as a floating-point number, scaled as if it had `len` limbs
fn top(a: &Big, len: usize) -> f64 {
    let mut value = 0.0;
    let mut i = len;
    while i > 0 && i + 3 > len {
        value = value * BASE as f64 + if i <= a.len() { a[i - 1] as f64 } else { 0.0 };
        i -= 1;
    }
    value
}

// a / b and a mod b, for a quotient that fits a small number
fn divide(a: &Big, b: &Big) -> (i64, Big) {
    if compare(a, b) == Ordering::Less {
        return (0, a.clone());
    }
    let mut q = (top(a, a.len()) / top(b, a.len())) as i64;
    // the guess is within one of the answer: step it down until b * q fits under a, then up while it can
    loop {
        let mut product = b.clone();
        scale(&mut product, q);
        if compare(&product, a) != Ordering::Greater {
            break;
        }
        q -= 1;
    }
    let mut rest = take(a, b, q);
    while compare(&rest, b) != Ordering::Less {
        rest = take(&rest, b, 1);
        q += 1;
    }
    (q, rest)
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(30);
    let (mut num, mut den, mut b): (Big, Big, Big) = (vec![1], vec![1], vec![3]);
    let mut printed = 0;
    let mut k: i64 = 0;
    let mut line = String::new();
    while printed < n {
        k += 1;
        let k2 = 2 * k + 1;
        scale_add(&mut b, k2, &num, k - 1);
        scale(&mut den, k2);
        scale(&mut num, k);
        let (q, rest) = divide(&b, &den);
        if compare(&sum(&rest, &num), &den) != Ordering::Less {
            continue;
        }
        line.push((b'0' + q as u8) as char);
        printed += 1;
        if printed % 10 == 0 {
            println!("{line}\t:{printed}");
            line.clear();
        }
        b = rest;
        scale(&mut b, 10);
        scale(&mut num, 10);
    }
    if printed % 10 != 0 {
        println!("{line:<10}\t:{printed}");
    }
}
