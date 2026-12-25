// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// ray-tracer N: an N by N picture of five spheres under one light: a ray a point, a shadow ray at each hit,
// mirror bounces three deep. Prints N and a checksum of the picture's red, green and blue values (0 to 255).
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdlib>
#include <iostream>

struct Vec {
    double x, y, z;
};

static Vec operator+(Vec a, Vec b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
static Vec operator-(Vec a, Vec b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
static Vec operator*(Vec a, double k) { return {a.x * k, a.y * k, a.z * k}; }
static double dot(Vec a, Vec b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static Vec unit(Vec a) { return a * (1.0 / std::sqrt(dot(a, a))); }

struct Sphere {
    Vec center;
    double radius;
    Vec color;
    double mirror;
};

static const std::array<Sphere, 5> scene = {{
    {{0.0, -1000.0, -20.0}, 996.0, {0.6, 0.6, 0.6}, 0.2},
    {{0.0, 0.0, -20.0}, 4.0, {1.0, 0.3, 0.3}, 0.4},
    {{6.0, -1.0, -16.0}, 3.0, {0.3, 1.0, 0.4}, 0.3},
    {{-6.5, -1.5, -15.0}, 2.5, {0.3, 0.4, 1.0}, 0.5},
    {{1.5, -3.0, -11.0}, 1.0, {1.0, 0.9, 0.2}, 0.0},
}};
static const Vec light = {-12.0, 18.0, 4.0};

// the distance along the ray to the sphere, or a negative number when it misses
static double hit(const Sphere &s, Vec from, Vec dir) {
    Vec oc = from - s.center;
    double b = dot(oc, dir);
    double c = dot(oc, oc) - s.radius * s.radius;
    double disc = b * b - c;
    if (disc < 0.0) return -1.0;
    double root = std::sqrt(disc);
    double t = -b - root;
    if (t > 0.001) return t;
    t = -b + root;
    if (t > 0.001) return t;
    return -1.0;
}

static Vec trace(Vec from, Vec dir, int depth) {
    double nearest = 1e30;
    const Sphere *found = nullptr;
    for (const Sphere &s : scene) {
        double t = hit(s, from, dir);
        if (t > 0.0 && t < nearest) {
            nearest = t;
            found = &s;
        }
    }
    if (!found) {
        double sky = 0.5 * (dir.y + 1.0);
        return {1.0 - 0.5 * sky, 1.0 - 0.3 * sky, 1.0};
    }
    Vec point = from + dir * nearest;
    Vec normal = unit(point - found->center);
    Vec to_light = unit(light - point);
    double shade = std::max(dot(normal, to_light), 0.0);
    for (const Sphere &s : scene) {
        if (hit(s, point, to_light) > 0.0) {
            shade = 0.0;
            break;
        }
    }
    Vec color = found->color * (0.15 + 0.85 * shade);
    if (depth > 0 && found->mirror > 0.0) {
        Vec bounce = dir - normal * (2.0 * dot(dir, normal));
        Vec seen = trace(point, bounce, depth - 1);
        color = color * (1.0 - found->mirror) + seen * found->mirror;
    }
    return color;
}

static long shade_of(double c) {
    return static_cast<long>(std::floor(std::clamp(c, 0.0, 1.0) * 255.0 + 0.5));
}

int main(int argc, char **argv) {
    int n = argc > 1 ? std::atoi(argv[1]) : 64;
    long sum = 0;
    Vec eye = {0.0, 1.0, 6.0};
    for (int y = 0; y < n; y++) {
        for (int x = 0; x < n; x++) {
            double u = (static_cast<double>(x) + 0.5) / static_cast<double>(n) * 2.0 - 1.0;
            double v = 1.0 - (static_cast<double>(y) + 0.5) / static_cast<double>(n) * 2.0;
            Vec color = trace(eye, unit({u, v, -2.0}), 3);
            sum = (sum * 31 + shade_of(color.x)) % 1000000007;
            sum = (sum * 31 + shade_of(color.y)) % 1000000007;
            sum = (sum * 31 + shade_of(color.z)) % 1000000007;
        }
    }
    std::cout << n << "\n" << sum << "\n";
    return 0;
}
