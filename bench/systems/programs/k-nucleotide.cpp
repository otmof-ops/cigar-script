// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// k-nucleotide FILE: the sequence named THREE of a FASTA file, in capitals. Every window of 1 and of 2 letters is
// counted in a hash table and printed, most frequent first; then the count of five given strings, each found by
// counting every window of its length.
#include <algorithm>
#include <cctype>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

using Counts = std::unordered_map<std::string_view, long>;

static Counts count_windows(std::string_view seq, std::size_t width) {
    Counts counts;
    for (std::size_t i = 0; i + width <= seq.size(); i++) {
        counts[seq.substr(i, width)]++;
    }
    return counts;
}

static void print_all(std::string_view seq, std::size_t width) {
    Counts counts = count_windows(seq, width);
    std::vector<std::pair<std::string_view, long>> found(counts.begin(), counts.end());
    std::sort(found.begin(), found.end(), [](const auto &x, const auto &y) {
        if (x.second != y.second) return x.second > y.second;
        return x.first < y.first;
    });
    for (const auto &[key, count] : found) std::cout << key << " " << count << "\n";
    std::cout << "\n";
}

static void print_one(std::string_view seq, std::string_view wanted) {
    Counts counts = count_windows(seq, wanted.size());
    auto hit = counts.find(wanted);
    std::cout << (hit == counts.end() ? 0 : hit->second) << "\t" << wanted << "\n";
}

int main(int argc, char **argv) {
    if (argc < 2) return 1;
    std::ifstream in(argv[1], std::ios::binary);
    if (!in) return 1;
    std::string seq;
    std::string line;
    bool wanted = false;
    while (std::getline(in, line)) {
        if (!line.empty() && line[0] == '>') {
            wanted = line.rfind(">THREE", 0) == 0;
        } else if (wanted) {
            for (char c : line) seq.push_back(static_cast<char>(std::toupper(static_cast<unsigned char>(c))));
        }
    }
    print_all(seq, 1);
    print_all(seq, 2);
    print_one(seq, "GGT");
    print_one(seq, "GGTA");
    print_one(seq, "GGTATT");
    print_one(seq, "GGTATTTTAATT");
    print_one(seq, "GGTATTTTAATTTATAGT");
    return 0;
}
