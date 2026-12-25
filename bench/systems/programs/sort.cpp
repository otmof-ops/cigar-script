// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// sort N: N generated whole numbers, sorted by the language's own sort.
// Prints the smallest, the middle one, the largest, and the sum of every thousandth.
#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <iostream>
#include <vector>

int main(int argc, char **argv) {
    long n = argc > 1 ? std::atol(argv[1]) : 1000;
    std::vector<std::int64_t> xs;
    xs.reserve(static_cast<std::size_t>(n));
    std::int64_t x = 42;
    for (long i = 0; i < n; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        xs.push_back(x);
    }
    std::sort(xs.begin(), xs.end());
    std::int64_t sum = 0;
    for (long i = 0; i < n; i += 1000) sum += xs[i];
    std::cout << xs[0] << "\n" << xs[n / 2] << "\n" << xs[n - 1] << "\n" << sum << "\n";
    return 0;
}
