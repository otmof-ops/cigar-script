// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// hashmap N: N inserts of generated keys, N lookups that hit and N that miss, then every other key removed.
// Prints the size after the inserts, the sum of the values found, the misses that hit, and the size at the end.
// C has no hash table of its own, so this one is written here: open addressing, linear probing, tombstones.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

enum { EMPTY, FULL, GONE };

typedef struct {
    int64_t key, value;
    unsigned char state;
} Slot;

typedef struct {
    Slot *slots;
    size_t capacity, len, filled;
} Map;

static size_t slot_of(int64_t key, size_t capacity) {
    uint64_t h = (uint64_t)key * 0x9E3779B97F4A7C15u;
    return (size_t)(h >> 32) & (capacity - 1);
}

static void map_new(Map *m, size_t capacity) {
    m->capacity = capacity;
    m->len = 0;
    m->filled = 0;
    m->slots = calloc(capacity, sizeof(Slot));
    if (!m->slots) exit(1);
}

static Slot *map_find(const Map *m, int64_t key) {
    size_t at = slot_of(key, m->capacity);
    while (m->slots[at].state != EMPTY) {
        if (m->slots[at].state == FULL && m->slots[at].key == key) return &m->slots[at];
        at = (at + 1) & (m->capacity - 1);
    }
    return NULL;
}

static void map_set(Map *m, int64_t key, int64_t value);

static void map_grow(Map *m) {
    Map bigger;
    map_new(&bigger, m->capacity * 2);
    for (size_t i = 0; i < m->capacity; i++) {
        if (m->slots[i].state == FULL) map_set(&bigger, m->slots[i].key, m->slots[i].value);
    }
    free(m->slots);
    *m = bigger;
}

static void map_set(Map *m, int64_t key, int64_t value) {
    Slot *found = map_find(m, key);
    if (found) {
        found->value = value;
        return;
    }
    if ((m->filled + 1) * 2 > m->capacity) map_grow(m);
    size_t at = slot_of(key, m->capacity);
    while (m->slots[at].state == FULL) at = (at + 1) & (m->capacity - 1);
    if (m->slots[at].state == EMPTY) m->filled++;
    m->slots[at].key = key;
    m->slots[at].value = value;
    m->slots[at].state = FULL;
    m->len++;
}

static void map_remove(Map *m, int64_t key) {
    Slot *found = map_find(m, key);
    if (found) {
        found->state = GONE;
        m->len--;
    }
}

static int64_t next_key(int64_t x) {
    return (x * 1103515245 + 12345) % 2147483648;
}

int main(int argc, char **argv) {
    long n = argc > 1 ? atol(argv[1]) : 1000;
    Map m;
    map_new(&m, 16);
    int64_t x = 42;
    for (long i = 0; i < n; i++) {
        x = next_key(x);
        map_set(&m, x, i);
    }
    printf("%zu\n", m.len);
    int64_t sum = 0;
    long wrong = 0;
    x = 42;
    for (long i = 0; i < n; i++) {
        x = next_key(x);
        Slot *hit = map_find(&m, x);
        if (hit) sum += hit->value;
        if (map_find(&m, x + 2147483648)) wrong++;
    }
    printf("%lld\n%ld\n", (long long)sum, wrong);
    x = 42;
    for (long i = 0; i < n; i++) {
        x = next_key(x);
        if (i % 2 == 0) map_remove(&m, x);
    }
    printf("%zu\n", m.len);
    free(m.slots);
    return 0;
}
