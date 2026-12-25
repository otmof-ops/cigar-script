// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// sort N: N generated whole numbers, sorted by the language's own sort.
// Prints the smallest, the middle one, the largest, and the sum of every thousandth.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int ascending(const void *a, const void *b) {
    int64_t x = *(const int64_t *)a, y = *(const int64_t *)b;
    return (x > y) - (x < y);
}

int main(int argc, char **argv) {
    long n = argc > 1 ? atol(argv[1]) : 1000;
    int64_t *xs = malloc(sizeof(int64_t) * (size_t)n);
    if (!xs) return 1;
    int64_t x = 42;
    for (long i = 0; i < n; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        xs[i] = x;
    }
    qsort(xs, (size_t)n, sizeof(int64_t), ascending);
    int64_t sum = 0;
    for (long i = 0; i < n; i += 1000) sum += xs[i];
    printf("%lld\n%lld\n%lld\n%lld\n", (long long)xs[0], (long long)xs[n / 2], (long long)xs[n - 1], (long long)sum);
    free(xs);
    return 0;
}
