// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// k-nucleotide FILE: the sequence named THREE of a FASTA file, in capitals. Every window of 1 and of 2 letters is
// counted in a hash table and printed, most frequent first; then the count of five given strings, each found by
// counting every window of its length. C has no hash table of its own, so this one is written here: open
// addressing, linear probing, keys that point into the sequence.
#include <ctype.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    const char *key;
    long count;
} Slot;

typedef struct {
    Slot *slots;
    size_t capacity, used, width;
} Table;

static uint64_t hash_of(const char *key, size_t width) {
    uint64_t h = 14695981039346656037u;
    for (size_t i = 0; i < width; i++) {
        h ^= (unsigned char)key[i];
        h *= 1099511628211u;
    }
    return h;
}

static void table_new(Table *t, size_t width) {
    t->capacity = 64;
    t->used = 0;
    t->width = width;
    t->slots = calloc(t->capacity, sizeof(Slot));
    if (!t->slots) exit(1);
}

static Slot *table_find(Table *t, const char *key) {
    size_t at = (size_t)hash_of(key, t->width) & (t->capacity - 1);
    while (t->slots[at].key && memcmp(t->slots[at].key, key, t->width) != 0) {
        at = (at + 1) & (t->capacity - 1);
    }
    return &t->slots[at];
}

static void table_grow(Table *t) {
    Table bigger = *t;
    bigger.capacity = t->capacity * 2;
    bigger.slots = calloc(bigger.capacity, sizeof(Slot));
    if (!bigger.slots) exit(1);
    for (size_t i = 0; i < t->capacity; i++) {
        if (t->slots[i].key) *table_find(&bigger, t->slots[i].key) = t->slots[i];
    }
    free(t->slots);
    *t = bigger;
}

static void table_add(Table *t, const char *key) {
    Slot *slot = table_find(t, key);
    if (!slot->key) {
        if ((t->used + 1) * 2 > t->capacity) {
            table_grow(t);
            slot = table_find(t, key);
        }
        slot->key = key;
        t->used++;
    }
    slot->count++;
}

static void count_windows(Table *t, const char *seq, size_t len, size_t width) {
    table_new(t, width);
    for (size_t i = 0; i + width <= len; i++) table_add(t, seq + i);
}

static size_t sort_width;

static int by_count_then_key(const void *a, const void *b) {
    const Slot *x = a, *y = b;
    if (x->count != y->count) return x->count > y->count ? -1 : 1;
    return memcmp(x->key, y->key, sort_width);
}

static void print_all(const char *seq, size_t len, size_t width) {
    Table t;
    count_windows(&t, seq, len, width);
    Slot *found = malloc(sizeof(Slot) * (t.used + 1));
    if (!found) exit(1);
    size_t n = 0;
    for (size_t i = 0; i < t.capacity; i++) {
        if (t.slots[i].key) found[n++] = t.slots[i];
    }
    sort_width = width;
    qsort(found, n, sizeof(Slot), by_count_then_key);
    for (size_t i = 0; i < n; i++) printf("%.*s %ld\n", (int)width, found[i].key, found[i].count);
    printf("\n");
    free(found);
    free(t.slots);
}

static void print_one(const char *seq, size_t len, const char *wanted) {
    Table t;
    size_t width = strlen(wanted);
    count_windows(&t, seq, len, width);
    long count = 0;
    if (width <= len) {
        Slot *slot = table_find(&t, wanted);
        if (slot->key) count = slot->count;
    }
    printf("%ld\t%s\n", count, wanted);
    free(t.slots);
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
    text[size] = 0;
    char *seq = malloc((size_t)size + 1);
    if (!seq) return 1;
    size_t len = 0;
    int wanted = 0;
    char *line = text;
    while (line < text + size) {
        char *end = memchr(line, '\n', (size_t)(text + size - line));
        if (!end) end = text + size;
        if (*line == '>') {
            wanted = strncmp(line, ">THREE", 6) == 0;
        } else if (wanted) {
            for (char *p = line; p < end; p++) seq[len++] = (char)toupper((unsigned char)*p);
        }
        line = end + 1;
    }
    free(text);
    print_all(seq, len, 1);
    print_all(seq, len, 2);
    print_one(seq, len, "GGT");
    print_one(seq, len, "GGTA");
    print_one(seq, len, "GGTATT");
    print_one(seq, len, "GGTATTTTAATT");
    print_one(seq, len, "GGTATTTTAATTTATAGT");
    free(seq);
    return 0;
}
