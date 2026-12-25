// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// pidigits N: the first N digits of pi by the unbounded spigot, ten a line. The whole numbers are this
// program's own: limbs of nine decimal digits, lowest first, in a growable array. The state is three of them:
// n (the numerator), d (the denominator) and b, which stands for accumulator + 3n so that nothing is ever
// negative. A digit q = b / d is safe when (b mod d) + n < d.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define BASE 1000000000

typedef struct {
    int64_t *limbs;
    size_t len, capacity;
} Big;

static void big_push(Big *a, int64_t limb) {
    if (a->len == a->capacity) {
        a->capacity = a->capacity ? a->capacity * 2 : 8;
        a->limbs = realloc(a->limbs, a->capacity * sizeof(int64_t));
        if (!a->limbs) exit(1);
    }
    a->limbs[a->len++] = limb;
}

static void big_set(Big *a, int64_t value) {
    a->len = 0;
    if (value > 0) big_push(a, value);
}

// a = a * m, m a small number
static void big_scale(Big *a, int64_t m) {
    int64_t carry = 0;
    for (size_t i = 0; i < a->len; i++) {
        int64_t v = a->limbs[i] * m + carry;
        a->limbs[i] = v % BASE;
        carry = v / BASE;
    }
    if (carry > 0) big_push(a, carry);
    if (m == 0) a->len = 0;
}

// a = a * m + c * k, m and k small numbers
static void big_scale_add(Big *a, int64_t m, const Big *c, int64_t k) {
    int64_t carry = 0;
    size_t len = a->len > c->len ? a->len : c->len;
    for (size_t i = 0; i < len; i++) {
        int64_t v = carry;
        if (i < a->len) v += a->limbs[i] * m;
        if (i < c->len) v += c->limbs[i] * k;
        if (i < a->len) {
            a->limbs[i] = v % BASE;
        } else {
            big_push(a, v % BASE);
        }
        carry = v / BASE;
    }
    if (carry > 0) big_push(a, carry);
    while (a->len > 0 && a->limbs[a->len - 1] == 0) a->len--;
}

static int big_compare(const Big *a, const Big *b) {
    if (a->len != b->len) return a->len < b->len ? -1 : 1;
    for (size_t i = a->len; i > 0; i--) {
        if (a->limbs[i - 1] != b->limbs[i - 1]) return a->limbs[i - 1] < b->limbs[i - 1] ? -1 : 1;
    }
    return 0;
}

// out = a - b * q, for a >= b * q
static void big_take(Big *out, const Big *a, const Big *b, int64_t q) {
    int64_t borrow = 0;
    out->len = 0;
    for (size_t i = 0; i < a->len; i++) {
        int64_t v = a->limbs[i] - borrow;
        if (i < b->len) v -= b->limbs[i] * q;
        borrow = 0;
        if (v < 0) {
            borrow = (-v + BASE - 1) / BASE;
            v += borrow * BASE;
        }
        big_push(out, v);
    }
    while (out->len > 0 && out->limbs[out->len - 1] == 0) out->len--;
}

// out = a + b
static void big_sum(Big *out, const Big *a, const Big *b) {
    int64_t carry = 0;
    size_t len = a->len > b->len ? a->len : b->len;
    out->len = 0;
    for (size_t i = 0; i < len; i++) {
        int64_t v = carry;
        if (i < a->len) v += a->limbs[i];
        if (i < b->len) v += b->limbs[i];
        big_push(out, v % BASE);
        carry = v / BASE;
    }
    if (carry > 0) big_push(out, carry);
}

// the top of a as a floating-point number, scaled as if it had `len` limbs
static double big_top(const Big *a, size_t len) {
    double top = 0.0;
    for (size_t i = len; i > 0 && i + 3 > len; i--) {
        top = top * (double)BASE + (i <= a->len ? (double)a->limbs[i - 1] : 0.0);
    }
    return top;
}

// q = a / b, rem = a mod b, for a quotient that fits a small number
static int64_t big_divide(Big *rem, const Big *a, const Big *b) {
    if (big_compare(a, b) < 0) {
        rem->len = 0;
        for (size_t i = 0; i < a->len; i++) big_push(rem, a->limbs[i]);
        return 0;
    }
    int64_t q = (int64_t)(big_top(a, a->len) / big_top(b, a->len));
    // the guess is within one of the answer: step it down until b * q fits under a, then up while it can
    Big product = {0};
    for (;;) {
        product.len = 0;
        for (size_t i = 0; i < b->len; i++) big_push(&product, b->limbs[i]);
        big_scale(&product, q);
        if (big_compare(&product, a) <= 0) break;
        q--;
    }
    big_take(rem, a, b, q);
    while (big_compare(rem, b) >= 0) {
        big_take(&product, rem, b, 1);
        rem->len = 0;
        for (size_t i = 0; i < product.len; i++) big_push(rem, product.limbs[i]);
        q++;
    }
    free(product.limbs);
    return q;
}

int main(int argc, char **argv) {
    int n = argc > 1 ? atoi(argv[1]) : 30;
    Big num = {0}, den = {0}, b = {0}, rem = {0}, sum = {0};
    big_set(&num, 1);
    big_set(&den, 1);
    big_set(&b, 3);
    int printed = 0;
    int64_t k = 0;
    char line[11];
    while (printed < n) {
        k++;
        int64_t k2 = 2 * k + 1;
        big_scale_add(&b, k2, &num, k - 1);
        big_scale(&den, k2);
        big_scale(&num, k);
        int64_t q = big_divide(&rem, &b, &den);
        big_sum(&sum, &rem, &num);
        if (big_compare(&sum, &den) >= 0) continue;
        line[printed % 10] = (char)('0' + q);
        printed++;
        if (printed % 10 == 0) {
            line[10] = 0;
            printf("%s\t:%d\n", line, printed);
        }
        b.len = 0;
        for (size_t i = 0; i < rem.len; i++) big_push(&b, rem.limbs[i]);
        big_scale(&b, 10);
        big_scale(&num, 10);
    }
    if (printed % 10 != 0) {
        int used = printed % 10;
        for (int i = used; i < 10; i++) line[i] = ' ';
        line[10] = 0;
        printf("%s\t:%d\n", line, printed);
    }
    free(num.limbs);
    free(den.limbs);
    free(b.limbs);
    free(rem.limbs);
    free(sum.limbs);
    return 0;
}
