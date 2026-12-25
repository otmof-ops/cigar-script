// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// regex-redux FILE: a FASTA file with its headers and line ends taken out, searched for nine patterns and then
// rewritten by five. The matcher is this program's own, for the patterns the benchmark uses: alternatives of
// letters and sets of letters, a set repeated with `*`. Leftmost match, first alternative, longest repeat.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    unsigned char in[256];
    int star;
} Atom;

typedef struct {
    Atom *atoms;
    int len;
} Alternative;

typedef struct {
    Alternative alts[8];
    int len;
} Pattern;

typedef struct {
    char *data;
    size_t len, capacity;
} Text;

static void text_push(Text *t, const char *bytes, size_t len) {
    if (t->len + len > t->capacity) {
        while (t->len + len > t->capacity) t->capacity = t->capacity ? t->capacity * 2 : 1024;
        t->data = realloc(t->data, t->capacity);
        if (!t->data) exit(1);
    }
    memcpy(t->data + t->len, bytes, len);
    t->len += len;
}

static void compile(Pattern *p, const char *source) {
    p->len = 0;
    Alternative *alt = &p->alts[p->len++];
    alt->atoms = calloc(strlen(source) + 1, sizeof(Atom));
    alt->len = 0;
    if (!alt->atoms) exit(1);
    for (const char *s = source; *s; s++) {
        if (*s == '|') {
            alt = &p->alts[p->len++];
            alt->atoms = calloc(strlen(source) + 1, sizeof(Atom));
            alt->len = 0;
            if (!alt->atoms) exit(1);
        } else if (*s == '*') {
            alt->atoms[alt->len - 1].star = 1;
        } else if (*s == '[') {
            Atom *atom = &alt->atoms[alt->len++];
            int negated = 0;
            s++;
            if (*s == '^') {
                negated = 1;
                s++;
            }
            for (; *s != ']'; s++) atom->in[(unsigned char)*s] = 1;
            if (negated) {
                for (int c = 0; c < 256; c++) atom->in[c] = !atom->in[c];
            }
        } else {
            if (*s == '\\') s++;
            alt->atoms[alt->len++].in[(unsigned char)*s] = 1;
        }
    }
}

static void pattern_free(Pattern *p) {
    for (int i = 0; i < p->len; i++) free(p->alts[i].atoms);
}

// where a match of alt's atoms from `at` on ends, starting at text[from]; -1 when there is none
static long match_here(const Alternative *alt, int at, const char *text, long len, long from) {
    if (at == alt->len) return from;
    const Atom *atom = &alt->atoms[at];
    if (atom->star) {
        long end = from;
        while (end < len && atom->in[(unsigned char)text[end]]) end++;
        for (; end >= from; end--) {
            long rest = match_here(alt, at + 1, text, len, end);
            if (rest >= 0) return rest;
        }
        return -1;
    }
    if (from < len && atom->in[(unsigned char)text[from]]) return match_here(alt, at + 1, text, len, from + 1);
    return -1;
}

static long match_at(const Pattern *p, const char *text, long len, long from) {
    for (int i = 0; i < p->len; i++) {
        long end = match_here(&p->alts[i], 0, text, len, from);
        if (end > from) return end;
    }
    return -1;
}

static long count_matches(const char *source, const Text *text) {
    Pattern p;
    compile(&p, source);
    long count = 0;
    long at = 0;
    while (at < (long)text->len) {
        long end = match_at(&p, text->data, (long)text->len, at);
        if (end < 0) {
            at++;
        } else {
            count++;
            at = end;
        }
    }
    pattern_free(&p);
    return count;
}

static void replace_all(const char *source, const char *with, Text *text) {
    Pattern p;
    compile(&p, source);
    Text out = {0};
    size_t with_len = strlen(with);
    long at = 0;
    long kept = 0;
    while (at < (long)text->len) {
        long end = match_at(&p, text->data, (long)text->len, at);
        if (end < 0) {
            at++;
        } else {
            text_push(&out, text->data + kept, (size_t)(at - kept));
            text_push(&out, with, with_len);
            at = end;
            kept = end;
        }
    }
    text_push(&out, text->data + kept, text->len - (size_t)kept);
    pattern_free(&p);
    free(text->data);
    *text = out;
}

int main(int argc, char **argv) {
    static const char *variants[] = {
        "agggtaaa|tttaccct",         "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t",
        "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct",
        "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct",
    };
    static const char *rewrites[][2] = {
        {"tHa[Nt]", "<4>"}, {"aND|caN|Ha[DS]|WaS", "<3>"}, {"a[NSt]|BY", "<2>"},
        {"<[^>]*>", "|"},   {"\\|[^|][^|]*\\|", "-"},
    };
    if (argc < 2) return 1;
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 1;
    fseek(f, 0, SEEK_END);
    long size = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *file = malloc((size_t)size + 1);
    if (!file || fread(file, 1, (size_t)size, f) != (size_t)size) return 1;
    fclose(f);
    Text text = {0};
    char *line = file;
    while (line < file + size) {
        char *end = memchr(line, '\n', (size_t)(file + size - line));
        if (!end) end = file + size;
        if (*line != '>') text_push(&text, line, (size_t)(end - line));
        line = end + 1;
    }
    free(file);
    size_t cleaned = text.len;
    for (int i = 0; i < 9; i++) printf("%s %ld\n", variants[i], count_matches(variants[i], &text));
    for (int i = 0; i < 5; i++) replace_all(rewrites[i][0], rewrites[i][1], &text);
    printf("\n%ld\n%zu\n%zu\n", size, cleaned, text.len);
    free(text.data);
    return 0;
}
