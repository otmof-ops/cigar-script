// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fannkuch-redux N: every permutation of 1..N in the benchmark's order, each flipped until 1 leads.
// Prints the checksum (flips added for even-numbered permutations, taken off for odd) and the most flips.

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(7);
    let mut perm: Vec<usize> = (0..n).collect();
    let mut work = vec![0usize; n];
    let mut count = vec![0usize; n];
    let mut r = n;
    let mut checksum: i64 = 0;
    let mut most: i64 = 0;
    let mut index: u64 = 0;
    loop {
        while r != 1 {
            count[r - 1] = r;
            r -= 1;
        }
        work.copy_from_slice(&perm);
        let mut flips: i64 = 0;
        let mut k = work[0];
        while k != 0 {
            work[..=k].reverse();
            flips += 1;
            k = work[0];
        }
        most = most.max(flips);
        checksum += if index % 2 == 0 { flips } else { -flips };
        index += 1;
        loop {
            if r == n {
                println!("{checksum}\nPfannkuchen({n}) = {most}");
                return;
            }
            perm[..=r].rotate_left(1);
            count[r] -= 1;
            if count[r] > 0 {
                break;
            }
            r += 1;
        }
    }
}
