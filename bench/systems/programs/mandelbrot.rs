// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// mandelbrot N: the set on an N by N grid over [-1.5, 0.5] x [-1, 1], 50 turns a point, packed 8 points a byte
// as a portable bitmap's rows are. Prints N, the points inside, and a checksum of the bytes in order.

fn main() {
    let n: i64 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(200);
    let mut inside: i64 = 0;
    let mut sum: i64 = 0;
    for y in 0..n {
        let ci = 2.0 * y as f64 / n as f64 - 1.0;
        let mut byte: i64 = 0;
        let mut bits = 0;
        for x in 0..n {
            let cr = 2.0 * x as f64 / n as f64 - 1.5;
            let (mut zr, mut zi) = (0.0f64, 0.0f64);
            let mut bit = 1;
            for _ in 0..50 {
                let tr = zr * zr - zi * zi + cr;
                zi = 2.0 * zr * zi + ci;
                zr = tr;
                if zr * zr + zi * zi > 4.0 {
                    bit = 0;
                    break;
                }
            }
            byte = byte * 2 + bit;
            inside += bit;
            bits += 1;
            if bits == 8 {
                sum = (sum * 31 + byte) % 1_000_000_007;
                byte = 0;
                bits = 0;
            }
        }
        if bits > 0 {
            while bits < 8 {
                byte *= 2;
                bits += 1;
            }
            sum = (sum * 31 + byte) % 1_000_000_007;
        }
    }
    println!("{n}\n{inside}\n{sum}");
}
