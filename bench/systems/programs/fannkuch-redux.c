// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fannkuch-redux N: every permutation of 1..N in the benchmark's order, each flipped until 1 leads.
// Prints the checksum (flips added for even-numbered permutations, taken off for odd) and the most flips.
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    int n = argc > 1 ? atoi(argv[1]) : 7;
    int perm[16], work[16], count[16];
    if (n < 1 || n > 16) return 1;
    for (int i = 0; i < n; i++) perm[i] = i;
    int r = n;
    long checksum = 0;
    int most = 0;
    long index = 0;
    for (;;) {
        while (r != 1) {
            count[r - 1] = r;
            r--;
        }
        for (int i = 0; i < n; i++) work[i] = perm[i];
        int flips = 0;
        int k = work[0];
        while (k != 0) {
            int lo = 0, hi = k;
            while (lo < hi) {
                int t = work[lo];
                work[lo] = work[hi];
                work[hi] = t;
                lo++;
                hi--;
            }
            flips++;
            k = work[0];
        }
        if (flips > most) most = flips;
        checksum += index % 2 == 0 ? flips : -flips;
        index++;
        for (;;) {
            if (r == n) {
                printf("%ld\nPfannkuchen(%d) = %d\n", checksum, n, most);
                return 0;
            }
            int first = perm[0];
            for (int i = 0; i < r; i++) perm[i] = perm[i + 1];
            perm[r] = first;
            count[r]--;
            if (count[r] > 0) break;
            r++;
        }
    }
}
