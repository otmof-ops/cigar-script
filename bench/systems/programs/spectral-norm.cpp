// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// spectral-norm N: the largest singular value of the infinite matrix A(i, j) = 1 / ((i + j)(i + j + 1) / 2 + i + 1),
// cut to N by N, by ten rounds of the power method. Prints floor(norm * 1e9 + 0.5).
#include <cmath>
#include <cstdlib>
#include <iostream>
#include <vector>

static double a(int i, int j) {
    return 1.0 / static_cast<double>((i + j) * (i + j + 1) / 2 + i + 1);
}

static void times(const std::vector<double> &u, std::vector<double> &out) {
    int n = static_cast<int>(u.size());
    for (int i = 0; i < n; i++) {
        double sum = 0.0;
        for (int j = 0; j < n; j++) {
            sum += a(i, j) * u[j];
        }
        out[i] = sum;
    }
}

static void times_transposed(const std::vector<double> &u, std::vector<double> &out) {
    int n = static_cast<int>(u.size());
    for (int i = 0; i < n; i++) {
        double sum = 0.0;
        for (int j = 0; j < n; j++) {
            sum += a(j, i) * u[j];
        }
        out[i] = sum;
    }
}

int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 100;
    std::vector<double> u(n, 1.0), v(n, 0.0), t(n, 0.0);
    for (int round = 0; round < 10; round++) {
        times(u, t);
        times_transposed(t, v);
        times(v, t);
        times_transposed(t, u);
    }
    double vbv = 0.0, vv = 0.0;
    for (int i = 0; i < n; i++) {
        vbv += u[i] * v[i];
        vv += v[i] * v[i];
    }
    std::cout << static_cast<long long>(std::floor(std::sqrt(vbv / vv) * 1e9 + 0.5)) << "\n";
    return 0;
}
