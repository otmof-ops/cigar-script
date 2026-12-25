// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// binary-trees N: build and count complete binary trees, one node an allocation: a stretch tree of depth N + 1,
// one tree of depth N kept to the end, and for each depth 4, 6, ... N, 2^(N - depth + 4) trees built and let go.
#include <stdio.h>
#include <stdlib.h>

typedef struct Node {
    struct Node *left, *right;
} Node;

static Node *build(int depth) {
    Node *node = malloc(sizeof(Node));
    if (!node) exit(1);
    if (depth == 0) {
        node->left = NULL;
        node->right = NULL;
    } else {
        node->left = build(depth - 1);
        node->right = build(depth - 1);
    }
    return node;
}

static long count(const Node *node) {
    if (!node->left) return 1;
    return 1 + count(node->left) + count(node->right);
}

static void drop(Node *node) {
    if (node->left) {
        drop(node->left);
        drop(node->right);
    }
    free(node);
}

int main(int argc, char **argv) {
    int n = argc > 1 ? atoi(argv[1]) : 6;
    int max = n < 6 ? 6 : n;
    Node *stretch = build(max + 1);
    printf("stretch tree of depth %d\t check: %ld\n", max + 1, count(stretch));
    drop(stretch);
    Node *kept = build(max);
    for (int depth = 4; depth <= max; depth += 2) {
        long trees = 1;
        for (int i = 0; i < max - depth + 4; i++) trees *= 2;
        long check = 0;
        for (long i = 0; i < trees; i++) {
            Node *tree = build(depth);
            check += count(tree);
            drop(tree);
        }
        printf("%ld\t trees of depth %d\t check: %ld\n", trees, depth, check);
    }
    printf("long lived tree of depth %d\t check: %ld\n", max, count(kept));
    drop(kept);
    return 0;
}
