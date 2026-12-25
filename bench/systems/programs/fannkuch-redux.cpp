// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fannkuch-redux N: every permutation of 1..N in the benchmark's order, each flipped until 1 leads.
// Prints the checksum (flips added for even-numbered permutations, taken off for odd) and the most flips.
#include <algorithm>
#include <cstdlib>
#include <iostream>
#include <vector>

int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 7;
    std::vector<int> perm(n), work(n), count(n);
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
        work = perm;
        int flips = 0;
        int k = work[0];
        while (k != 0) {
            std::reverse(work.begin(), work.begin() + k + 1);
            flips++;
            k = work[0];
        }
        most = std::max(most, flips);
        checksum += index % 2 == 0 ? flips : -flips;
        index++;
        for (;;) {
            if (r == n) {
                std::cout << checksum << "\nPfannkuchen(" << n << ") = " << most << "\n";
                return 0;
            }
            std::rotate(perm.begin(), perm.begin() + 1, perm.begin() + r + 1);
            count[r]--;
            if (count[r] > 0) break;
            r++;
        }
    }
}
