// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// tail N: N equal small requests. Each builds a list of 32 texts, reads them back into a checksum, writes one
// line of answer and lets the list go. The harness times the gap between one answer and the next.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define ITEMS 32

int main(int argc, char **argv) {
    long n = argc > 1 ? atol(argv[1]) : 1000;
    long check = 0;
    char answer[64];
    for (long i = 0; i < n; i++) {
        char **items = malloc(sizeof(char *) * ITEMS);
        if (!items) return 1;
        for (long j = 0; j < ITEMS; j++) {
            char text[32];
            int len = snprintf(text, sizeof text, "item-%ld", i * 31 + j);
            items[j] = malloc((size_t)len + 1);
            if (!items[j]) return 1;
            memcpy(items[j], text, (size_t)len + 1);
        }
        for (long j = 0; j < ITEMS; j++) {
            check = (check * 31 + (long)strlen(items[j]) + (i * 31 + j) % 97) % 1000000007;
        }
        for (long j = 0; j < ITEMS; j++) free(items[j]);
        free(items);
        int len = snprintf(answer, sizeof answer, "%ld %ld\n", i, check);
        if (write(1, answer, (size_t)len) != len) return 1;
    }
    return 0;
}
