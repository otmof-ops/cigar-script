// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// regex-redux FILE: a FASTA file with its headers and line ends taken out, searched for nine patterns and then
// rewritten by five. The matcher is this program's own, for the patterns the benchmark uses: alternatives of
// letters and sets of letters, a set repeated with `*`. Leftmost match, first alternative, longest repeat.
#include <array>
#include <fstream>
#include <iostream>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

struct Atom {
    std::array<bool, 256> in{};
    bool star = false;
};

using Alternative = std::vector<Atom>;
using Pattern = std::vector<Alternative>;

static Pattern compile(std::string_view source) {
    Pattern pattern(1);
    for (std::size_t i = 0; i < source.size(); i++) {
        char c = source[i];
        Alternative &alt = pattern.back();
        if (c == '|') {
            pattern.emplace_back();
        } else if (c == '*') {
            alt.back().star = true;
        } else if (c == '[') {
            Atom atom;
            bool negated = false;
            i++;
            if (source[i] == '^') {
                negated = true;
                i++;
            }
            for (; source[i] != ']'; i++) atom.in[static_cast<unsigned char>(source[i])] = true;
            if (negated) {
                for (bool &b : atom.in) b = !b;
            }
            alt.push_back(atom);
        } else {
            if (c == '\\') i++;
            Atom atom;
            atom.in[static_cast<unsigned char>(source[i])] = true;
            alt.push_back(atom);
        }
    }
    return pattern;
}

// where a match of alt's atoms from `at` on ends, starting at text[from]; -1 when there is none
static long match_here(const Alternative &alt, std::size_t at, std::string_view text, long from) {
    if (at == alt.size()) return from;
    const Atom &atom = alt[at];
    long len = static_cast<long>(text.size());
    if (atom.star) {
        long end = from;
        while (end < len && atom.in[static_cast<unsigned char>(text[end])]) end++;
        for (; end >= from; end--) {
            long rest = match_here(alt, at + 1, text, end);
            if (rest >= 0) return rest;
        }
        return -1;
    }
    if (from < len && atom.in[static_cast<unsigned char>(text[from])]) return match_here(alt, at + 1, text, from + 1);
    return -1;
}

static long match_at(const Pattern &pattern, std::string_view text, long from) {
    for (const Alternative &alt : pattern) {
        long end = match_here(alt, 0, text, from);
        if (end > from) return end;
    }
    return -1;
}

static long count_matches(std::string_view source, std::string_view text) {
    Pattern pattern = compile(source);
    long count = 0;
    long at = 0;
    long len = static_cast<long>(text.size());
    while (at < len) {
        long end = match_at(pattern, text, at);
        if (end < 0) {
            at++;
        } else {
            count++;
            at = end;
        }
    }
    return count;
}

static std::string replace_all(std::string_view source, std::string_view with, std::string_view text) {
    Pattern pattern = compile(source);
    std::string out;
    long at = 0;
    long kept = 0;
    long len = static_cast<long>(text.size());
    while (at < len) {
        long end = match_at(pattern, text, at);
        if (end < 0) {
            at++;
        } else {
            out.append(text.substr(kept, at - kept));
            out.append(with);
            at = end;
            kept = end;
        }
    }
    out.append(text.substr(kept));
    return out;
}

int main(int argc, char **argv) {
    static const std::array<std::string_view, 9> variants = {
        "agggtaaa|tttaccct",         "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t",
        "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct",
        "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct",
    };
    static const std::array<std::pair<std::string_view, std::string_view>, 5> rewrites = {{
        {"tHa[Nt]", "<4>"}, {"aND|caN|Ha[DS]|WaS", "<3>"}, {"a[NSt]|BY", "<2>"},
        {"<[^>]*>", "|"},   {"\\|[^|][^|]*\\|", "-"},
    }};
    if (argc < 2) return 1;
    std::ifstream in(argv[1], std::ios::binary);
    if (!in) return 1;
    std::string text;
    std::string line;
    std::size_t size = 0;
    while (std::getline(in, line)) {
        size += line.size() + 1;
        if (line.empty() || line[0] != '>') text += line;
    }
    std::size_t cleaned = text.size();
    for (std::string_view variant : variants) std::cout << variant << " " << count_matches(variant, text) << "\n";
    for (const auto &[from, to] : rewrites) text = replace_all(from, to, text);
    std::cout << "\n" << size << "\n" << cleaned << "\n" << text.size() << "\n";
    return 0;
}
