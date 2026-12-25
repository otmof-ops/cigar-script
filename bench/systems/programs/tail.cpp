// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// tail N: N equal small requests. Each builds a list of 32 texts, reads them back into a checksum, writes one
// line of answer and lets the list go. The harness times the gap between one answer and the next.
#include <cstdlib>
#include <string>
#include <unistd.h>
#include <vector>

constexpr long ITEMS = 32;

int main(int argc, char **argv) {
    long n = argc > 1 ? std::atol(argv[1]) : 1000;
    long check = 0;
    for (long i = 0; i < n; i++) {
        std::vector<std::string> items;
        for (long j = 0; j < ITEMS; j++) {
            items.push_back("item-" + std::to_string(i * 31 + j));
        }
        for (long j = 0; j < ITEMS; j++) {
            check = (check * 31 + static_cast<long>(items[j].size()) + (i * 31 + j) % 97) % 1000000007;
        }
        std::string answer = std::to_string(i) + " " + std::to_string(check) + "\n";
        if (write(1, answer.data(), answer.size()) != static_cast<ssize_t>(answer.size())) return 1;
    }
    return 0;
}
