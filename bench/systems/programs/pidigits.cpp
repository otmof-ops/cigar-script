// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// pidigits N: the first N digits of pi by the unbounded spigot, ten a line. The whole numbers are this
// program's own: limbs of nine decimal digits, lowest first, in a vector. The state is three of them:
// n (the numerator), d (the denominator) and b, which stands for accumulator + 3n so that nothing is ever
// negative. A digit q = b / d is safe when (b mod d) + n < d.
#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <iostream>
#include <string>
#include <vector>

constexpr std::int64_t BASE = 1000000000;

using Big = std::vector<std::int64_t>;

// a = a * m, m a small number
static void scale(Big &a, std::int64_t m) {
    if (m == 0) {
        a.clear();
        return;
    }
    std::int64_t carry = 0;
    for (std::int64_t &limb : a) {
        std::int64_t v = limb * m + carry;
        limb = v % BASE;
        carry = v / BASE;
    }
    if (carry > 0) a.push_back(carry);
}

// a = a * m + c * k, m and k small numbers
static void scale_add(Big &a, std::int64_t m, const Big &c, std::int64_t k) {
    std::int64_t carry = 0;
    std::size_t len = std::max(a.size(), c.size());
    for (std::size_t i = 0; i < len; i++) {
        std::int64_t v = carry;
        if (i < a.size()) v += a[i] * m;
        if (i < c.size()) v += c[i] * k;
        if (i < a.size()) {
            a[i] = v % BASE;
        } else {
            a.push_back(v % BASE);
        }
        carry = v / BASE;
    }
    if (carry > 0) a.push_back(carry);
    while (!a.empty() && a.back() == 0) a.pop_back();
}

static int compare(const Big &a, const Big &b) {
    if (a.size() != b.size()) return a.size() < b.size() ? -1 : 1;
    for (std::size_t i = a.size(); i > 0; i--) {
        if (a[i - 1] != b[i - 1]) return a[i - 1] < b[i - 1] ? -1 : 1;
    }
    return 0;
}

// a - b * q, for a >= b * q
static Big take(const Big &a, const Big &b, std::int64_t q) {
    Big out;
    out.reserve(a.size());
    std::int64_t borrow = 0;
    for (std::size_t i = 0; i < a.size(); i++) {
        std::int64_t v = a[i] - borrow;
        if (i < b.size()) v -= b[i] * q;
        borrow = 0;
        if (v < 0) {
            borrow = (-v + BASE - 1) / BASE;
            v += borrow * BASE;
        }
        out.push_back(v);
    }
    while (!out.empty() && out.back() == 0) out.pop_back();
    return out;
}

// a + b
static Big sum(const Big &a, const Big &b) {
    Big out;
    std::int64_t carry = 0;
    std::size_t len = std::max(a.size(), b.size());
    out.reserve(len + 1);
    for (std::size_t i = 0; i < len; i++) {
        std::int64_t v = carry;
        if (i < a.size()) v += a[i];
        if (i < b.size()) v += b[i];
        out.push_back(v % BASE);
        carry = v / BASE;
    }
    if (carry > 0) out.push_back(carry);
    return out;
}

// the top of a as a floating-point number, scaled as if it had `len` limbs
static double top(const Big &a, std::size_t len) {
    double value = 0.0;
    for (std::size_t i = len; i > 0 && i + 3 > len; i--) {
        value = value * static_cast<double>(BASE) + (i <= a.size() ? static_cast<double>(a[i - 1]) : 0.0);
    }
    return value;
}

struct Division {
    std::int64_t quotient;
    Big rest;
};

// a / b and a mod b, for a quotient that fits a small number
static Division divide(const Big &a, const Big &b) {
    if (compare(a, b) < 0) return {0, a};
    auto q = static_cast<std::int64_t>(top(a, a.size()) / top(b, a.size()));
    // the guess is within one of the answer: step it down until b * q fits under a, then up while it can
    for (;;) {
        Big product = b;
        scale(product, q);
        if (compare(product, a) <= 0) break;
        q--;
    }
    Big rest = take(a, b, q);
    while (compare(rest, b) >= 0) {
        rest = take(rest, b, 1);
        q++;
    }
    return {q, std::move(rest)};
}

int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 30;
    Big num = {1}, den = {1}, b = {3};
    int printed = 0;
    std::int64_t k = 0;
    std::string line;
    while (printed < n) {
        k++;
        std::int64_t k2 = 2 * k + 1;
        scale_add(b, k2, num, k - 1);
        scale(den, k2);
        scale(num, k);
        Division d = divide(b, den);
        if (compare(sum(d.rest, num), den) >= 0) continue;
        line.push_back(static_cast<char>('0' + d.quotient));
        printed++;
        if (printed % 10 == 0) {
            std::cout << line << "\t:" << printed << "\n";
            line.clear();
        }
        b = std::move(d.rest);
        scale(b, 10);
        scale(num, 10);
    }
    if (printed % 10 != 0) {
        line.resize(10, ' ');
        std::cout << line << "\t:" << printed << "\n";
    }
    return 0;
}
