// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fasta N: three DNA sequences in FASTA form, 60 letters a line: 2N letters of one repeated string, then 3N and
// 5N letters drawn by a linear congruential generator from two tables of cumulative probabilities.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define WIDTH 60

static const char *ALU =
    "GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGA"
    "CCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCA"
    "GCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCC"
    "AGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA";

static const char IUB_LETTERS[] = "acgtBDHKMNRSVWY";
static const double IUB_WEIGHTS[] = {0.27, 0.12, 0.12, 0.27, 0.02, 0.02, 0.02, 0.02,
                                     0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02};
static const char HOMO_LETTERS[] = "acgt";
static const double HOMO_WEIGHTS[] = {0.3029549426680, 0.1979883004921, 0.1975473066391, 0.3015094502008};

static long seed = 42;

static double next_random(void) {
    seed = (seed * 3877 + 29573) % 139968;
    return (double)seed / 139968.0;
}

static void repeat(const char *header, const char *text, long count) {
    size_t len = strlen(text);
    size_t at = 0;
    char line[WIDTH + 1];
    fputs(header, stdout);
    while (count > 0) {
        int width = count < WIDTH ? (int)count : WIDTH;
        for (int i = 0; i < width; i++) {
            line[i] = text[at];
            at++;
            if (at == len) at = 0;
        }
        line[width] = '\n';
        fwrite(line, 1, (size_t)width + 1, stdout);
        count -= width;
    }
}

static void draw(const char *header, const char *letters, const double *weights, int kinds, long count) {
    double cumulative[16];
    double total = 0.0;
    char line[WIDTH + 1];
    for (int i = 0; i < kinds; i++) {
        total += weights[i];
        cumulative[i] = total;
    }
    fputs(header, stdout);
    while (count > 0) {
        int width = count < WIDTH ? (int)count : WIDTH;
        for (int i = 0; i < width; i++) {
            double r = next_random();
            int pick = kinds - 1;
            for (int k = 0; k < kinds - 1; k++) {
                if (r < cumulative[k]) {
                    pick = k;
                    break;
                }
            }
            line[i] = letters[pick];
        }
        line[width] = '\n';
        fwrite(line, 1, (size_t)width + 1, stdout);
        count -= width;
    }
}

int main(int argc, char **argv) {
    long n = argc > 1 ? atol(argv[1]) : 1000;
    repeat(">ONE Homo sapiens alu\n", ALU, n * 2);
    draw(">TWO IUB ambiguity codes\n", IUB_LETTERS, IUB_WEIGHTS, 15, n * 3);
    draw(">THREE Homo sapiens frequency\n", HOMO_LETTERS, HOMO_WEIGHTS, 4, n * 5);
    return 0;
}
