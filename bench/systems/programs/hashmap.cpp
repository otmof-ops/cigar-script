// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// hashmap N: N inserts of generated keys, N lookups that hit and N that miss, then every other key removed.
// Prints the size after the inserts, the sum of the values found, the misses that hit, and the size at the end.
#include <cstdint>
#include <cstdlib>
#include <iostream>
#include <unordered_map>

static std::int64_t next_key(std::int64_t x) {
    return (x * 1103515245 + 12345) % 2147483648;
}

int main(int argc, char **argv) {
    long n = argc > 1 ? std::atol(argv[1]) : 1000;
    std::unordered_map<std::int64_t, std::int64_t> m;
    std::int64_t x = 42;
    for (long i = 0; i < n; i++) {
        x = next_key(x);
        m[x] = i;
    }
    std::cout << m.size() << "\n";
    std::int64_t sum = 0;
    long wrong = 0;
    x = 42;
    for (long i = 0; i < n; i++) {
        x = next_key(x);
        auto hit = m.find(x);
        if (hit != m.end()) sum += hit->second;
        if (m.find(x + 2147483648) != m.end()) wrong++;
    }
    std::cout << sum << "\n" << wrong << "\n";
    x = 42;
    for (long i = 0; i < n; i++) {
        x = next_key(x);
        if (i % 2 == 0) m.erase(x);
    }
    std::cout << m.size() << "\n";
    return 0;
}
