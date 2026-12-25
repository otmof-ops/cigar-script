// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// reverse-complement FILE: each sequence of a FASTA file written backwards with every letter's complement,
// in capitals, 60 letters a line, under its own header.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define WIDTH 60

static char complement[256];

static void flush_sequence(const char *seq, size_t len) {
    char line[WIDTH + 1];
    size_t left = len;
    while (left > 0) {
        size_t width = left < WIDTH ? left : WIDTH;
        for (size_t i = 0; i < width; i++) {
            left--;
            line[i] = complement[(unsigned char)seq[left]];
        }
        line[width] = '\n';
        fwrite(line, 1, width + 1, stdout);
    }
}

int main(int argc, char **argv) {
    if (argc < 2) return 1;
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 1;
    fseek(f, 0, SEEK_END);
    long size = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *text = malloc((size_t)size + 1);
    if (!text || fread(text, 1, (size_t)size, f) != (size_t)size) return 1;
    fclose(f);
    const char *from = "ACGTUMRWSYKVHDBN";
    const char *to = "TGCAAKYWSRMBDHVN";
    for (int i = 0; i < 256; i++) complement[i] = (char)i;
    for (int i = 0; from[i]; i++) {
        complement[(unsigned char)from[i]] = to[i];
        complement[(unsigned char)(from[i] + 32)] = to[i];
    }
    char *seq = malloc((size_t)size + 1);
    if (!seq) return 1;
    size_t len = 0;
    char *line = text;
    while (line < text + size) {
        char *end = memchr(line, '\n', (size_t)(text + size - line));
        if (!end) end = text + size;
        if (*line == '>') {
            flush_sequence(seq, len);
            len = 0;
            fwrite(line, 1, (size_t)(end - line), stdout);
            fputc('\n', stdout);
        } else {
            memcpy(seq + len, line, (size_t)(end - line));
            len += (size_t)(end - line);
        }
        line = end + 1;
    }
    flush_sequence(seq, len);
    free(seq);
    free(text);
    return 0;
}
