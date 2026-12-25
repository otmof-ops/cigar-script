// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// reverse-complement FILE: each sequence of a FASTA file written backwards with every letter's complement,
// in capitals, 60 letters a line, under its own header.
#include <algorithm>
#include <array>
#include <fstream>
#include <iostream>
#include <string>
#include <string_view>

constexpr std::size_t WIDTH = 60;

static std::array<char, 256> complement;

static void flush_sequence(const std::string &seq) {
    std::string line;
    std::size_t left = seq.size();
    while (left > 0) {
        std::size_t width = std::min(left, WIDTH);
        line.clear();
        for (std::size_t i = 0; i < width; i++) {
            left--;
            line.push_back(complement[static_cast<unsigned char>(seq[left])]);
        }
        line.push_back('\n');
        std::cout << line;
    }
}

int main(int argc, char **argv) {
    std::ios::sync_with_stdio(false);
    if (argc < 2) return 1;
    std::ifstream in(argv[1], std::ios::binary);
    if (!in) return 1;
    constexpr std::string_view from = "ACGTUMRWSYKVHDBN";
    constexpr std::string_view to = "TGCAAKYWSRMBDHVN";
    for (int i = 0; i < 256; i++) complement[i] = static_cast<char>(i);
    for (std::size_t i = 0; i < from.size(); i++) {
        complement[static_cast<unsigned char>(from[i])] = to[i];
        complement[static_cast<unsigned char>(from[i] + 32)] = to[i];
    }
    std::string seq;
    std::string line;
    while (std::getline(in, line)) {
        if (!line.empty() && line[0] == '>') {
            flush_sequence(seq);
            seq.clear();
            std::cout << line << "\n";
        } else {
            seq += line;
        }
    }
    flush_sequence(seq);
    return 0;
}
