// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// binary-trees N: build and count complete binary trees, one node an allocation: a stretch tree of depth N + 1,
// one tree of depth N kept to the end, and for each depth 4, 6, ... N, 2^(N - depth + 4) trees built and let go.
#include <algorithm>
#include <cstdlib>
#include <iostream>
#include <memory>

struct Node {
    std::unique_ptr<Node> left, right;
};

static std::unique_ptr<Node> build(int depth) {
    auto node = std::make_unique<Node>();
    if (depth > 0) {
        node->left = build(depth - 1);
        node->right = build(depth - 1);
    }
    return node;
}

static long count(const Node &node) {
    if (!node.left) return 1;
    return 1 + count(*node.left) + count(*node.right);
}

int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 6;
    int max = std::max(n, 6);
    {
        auto stretch = build(max + 1);
        std::cout << "stretch tree of depth " << max + 1 << "\t check: " << count(*stretch) << "\n";
    }
    auto kept = build(max);
    for (int depth = 4; depth <= max; depth += 2) {
        long trees = 1;
        for (int i = 0; i < max - depth + 4; i++) trees *= 2;
        long check = 0;
        for (long i = 0; i < trees; i++) {
            auto tree = build(depth);
            check += count(*tree);
        }
        std::cout << trees << "\t trees of depth " << depth << "\t check: " << check << "\n";
    }
    std::cout << "long lived tree of depth " << max << "\t check: " << count(*kept) << "\n";
    return 0;
}
