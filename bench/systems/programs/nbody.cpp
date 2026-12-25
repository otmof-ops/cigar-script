// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// nbody N: the sun and four planets, N leapfrog steps of 0.01 days.
// Prints the system's energy before and after, each as floor(e * 1e9 + 0.5).
#include <array>
#include <cmath>
#include <cstdlib>
#include <iostream>

struct Body {
    double x, y, z, vx, vy, vz, mass;
};

constexpr double PI = 3.141592653589793;
constexpr double DAYS = 365.24;
constexpr double SM = 4.0 * PI * PI;

using Bodies = std::array<Body, 5>;

static double energy(const Bodies &b) {
    double e = 0.0;
    for (std::size_t i = 0; i < b.size(); i++) {
        e += 0.5 * b[i].mass * (b[i].vx * b[i].vx + b[i].vy * b[i].vy + b[i].vz * b[i].vz);
        for (std::size_t j = i + 1; j < b.size(); j++) {
            double dx = b[i].x - b[j].x;
            double dy = b[i].y - b[j].y;
            double dz = b[i].z - b[j].z;
            e -= b[i].mass * b[j].mass / std::sqrt(dx * dx + dy * dy + dz * dz);
        }
    }
    return e;
}

static void advance(Bodies &b, double dt) {
    for (std::size_t i = 0; i < b.size(); i++) {
        for (std::size_t j = i + 1; j < b.size(); j++) {
            double dx = b[i].x - b[j].x;
            double dy = b[i].y - b[j].y;
            double dz = b[i].z - b[j].z;
            double d2 = dx * dx + dy * dy + dz * dz;
            double mag = dt / (d2 * std::sqrt(d2));
            b[i].vx -= dx * b[j].mass * mag;
            b[i].vy -= dy * b[j].mass * mag;
            b[i].vz -= dz * b[j].mass * mag;
            b[j].vx += dx * b[i].mass * mag;
            b[j].vy += dy * b[i].mass * mag;
            b[j].vz += dz * b[i].mass * mag;
        }
    }
    for (Body &body : b) {
        body.x += dt * body.vx;
        body.y += dt * body.vy;
        body.z += dt * body.vz;
    }
}

int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 1000;
    Bodies b = {{
        {0.0, 0.0, 0.0, 0.0, 0.0, 0.0, SM},
        {4.84143144246472090, -1.16032004402742839, -0.103622044471123109,
         0.00166007664274403694 * DAYS, 0.00769901118419740425 * DAYS, -0.0000690460016972063023 * DAYS,
         0.000954791938424326609 * SM},
        {8.34336671824457987, 4.12479856412430479, -0.403523417114321381,
         -0.00276742510726862411 * DAYS, 0.00499852801234917238 * DAYS, 0.0000230417297573763929 * DAYS,
         0.000285885980666130812 * SM},
        {12.8943695621391310, -15.1111514016986312, -0.223307578892655734,
         0.00296460137564761618 * DAYS, 0.00237847173959480950 * DAYS, -0.0000296589568540237556 * DAYS,
         0.0000436624404335156298 * SM},
        {15.3796971148509165, -25.9193146099879641, 0.179258772950371181,
         0.00268067772490389322 * DAYS, 0.00162824170038242295 * DAYS, -0.0000951592254519715870 * DAYS,
         0.0000515138902046611451 * SM},
    }};
    double px = 0.0, py = 0.0, pz = 0.0;
    for (const Body &body : b) {
        px += body.vx * body.mass;
        py += body.vy * body.mass;
        pz += body.vz * body.mass;
    }
    b[0].vx = -px / SM;
    b[0].vy = -py / SM;
    b[0].vz = -pz / SM;
    std::cout << static_cast<long long>(std::floor(energy(b) * 1e9 + 0.5)) << "\n";
    for (int s = 0; s < n; s++) {
        advance(b, 0.01);
    }
    std::cout << static_cast<long long>(std::floor(energy(b) * 1e9 + 0.5)) << "\n";
    return 0;
}
