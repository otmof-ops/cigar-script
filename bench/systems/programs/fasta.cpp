// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fasta N: three DNA sequences in FASTA form, 60 letters a line: 2N letters of one repeated string, then 3N and
// 5N letters drawn by a linear congruential generator from two tables of cumulative probabilities.
#include <algorithm>
#include <cstdlib>
#include <iostream>
#include <string>
#include <string_view>
#include <vector>

constexpr long WIDTH = 60;

constexpr std::string_view ALU =
    "GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGA"
    "CCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCA"
    "GCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCC"
    "AGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA";

struct Letter {
    char letter;
    double weight;
};

static const std::vector<Letter> IUB = {
    {'a', 0.27}, {'c', 0.12}, {'g', 0.12}, {'t', 0.27}, {'B', 0.02}, {'D', 0.02}, {'H', 0.02}, {'K', 0.02},
    {'M', 0.02}, {'N', 0.02}, {'R', 0.02}, {'S', 0.02}, {'V', 0.02}, {'W', 0.02}, {'Y', 0.02},
};
static const std::vector<Letter> HOMO = {
    {'a', 0.3029549426680}, {'c', 0.1979883004921}, {'g', 0.1975473066391}, {'t', 0.3015094502008},
};

static long seed = 42;

static double next_random() {
    seed = (seed * 3877 + 29573) % 139968;
    return static_cast<double>(seed) / 139968.0;
}

static void repeat(std::string_view header, std::string_view text, long count) {
    std::size_t at = 0;
    std::string line;
    std::cout << header;
    while (count > 0) {
        long width = std::min(count, WIDTH);
        line.clear();
        for (long i = 0; i < width; i++) {
            line.push_back(text[at]);
            at++;
            if (at == text.size()) at = 0;
        }
        line.push_back('\n');
        std::cout << line;
        count -= width;
    }
}

static void draw(std::string_view header, const std::vector<Letter> &table, long count) {
    std::vector<double> cumulative;
    double total = 0.0;
    for (const Letter &entry : table) {
        total += entry.weight;
        cumulative.push_back(total);
    }
    std::size_t kinds = table.size();
    std::string line;
    std::cout << header;
    while (count > 0) {
        long width = std::min(count, WIDTH);
        line.clear();
        for (long i = 0; i < width; i++) {
            double r = next_random();
            std::size_t pick = kinds - 1;
            for (std::size_t k = 0; k + 1 < kinds; k++) {
                if (r < cumulative[k]) {
                    pick = k;
                    break;
                }
            }
            line.push_back(table[pick].letter);
        }
        line.push_back('\n');
        std::cout << line;
        count -= width;
    }
}

int main(int argc, char **argv) {
    std::ios::sync_with_stdio(false);
    long n = argc > 1 ? std::atol(argv[1]) : 1000;
    repeat(">ONE Homo sapiens alu\n", ALU, n * 2);
    draw(">TWO IUB ambiguity codes\n", IUB, n * 3);
    draw(">THREE Homo sapiens frequency\n", HOMO, n * 5);
    return 0;
}
