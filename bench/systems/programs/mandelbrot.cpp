// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// mandelbrot N: the set on an N by N grid over [-1.5, 0.5] x [-1, 1], 50 turns a point, packed 8 points a byte
// as a portable bitmap's rows are. Prints N, the points inside, and a checksum of the bytes in order.
#include <cstdlib>
#include <iostream>

int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 200;
    long inside = 0;
    long sum = 0;
    for (int y = 0; y < n; y++) {
        double ci = 2.0 * static_cast<double>(y) / static_cast<double>(n) - 1.0;
        int byte = 0;
        int bits = 0;
        for (int x = 0; x < n; x++) {
            double cr = 2.0 * static_cast<double>(x) / static_cast<double>(n) - 1.5;
            double zr = 0.0, zi = 0.0;
            int bit = 1;
            for (int i = 0; i < 50; i++) {
                double tr = zr * zr - zi * zi + cr;
                zi = 2.0 * zr * zi + ci;
                zr = tr;
                if (zr * zr + zi * zi > 4.0) {
                    bit = 0;
                    break;
                }
            }
            byte = byte * 2 + bit;
            inside += bit;
            bits++;
            if (bits == 8) {
                sum = (sum * 31 + byte) % 1000000007;
                byte = 0;
                bits = 0;
            }
        }
        if (bits > 0) {
            while (bits < 8) {
                byte *= 2;
                bits++;
            }
            sum = (sum * 31 + byte) % 1000000007;
        }
    }
    std::cout << n << "\n" << inside << "\n" << sum << "\n";
    return 0;
}
