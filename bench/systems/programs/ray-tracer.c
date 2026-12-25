// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// ray-tracer N: an N by N picture of five spheres under one light: a ray a point, a shadow ray at each hit,
// mirror bounces three deep. Prints N and a checksum of the picture's red, green and blue values (0 to 255).
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    double x, y, z;
} Vec;

typedef struct {
    Vec center;
    double radius;
    Vec color;
    double mirror;
} Sphere;

static Vec vec(double x, double y, double z) {
    Vec v = {x, y, z};
    return v;
}
static Vec add(Vec a, Vec b) { return vec(a.x + b.x, a.y + b.y, a.z + b.z); }
static Vec sub(Vec a, Vec b) { return vec(a.x - b.x, a.y - b.y, a.z - b.z); }
static Vec scale(Vec a, double k) { return vec(a.x * k, a.y * k, a.z * k); }
static double dot(Vec a, Vec b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static Vec unit(Vec a) { return scale(a, 1.0 / sqrt(dot(a, a))); }

#define SPHERES 5
static const Sphere scene[SPHERES] = {
    {{0.0, -1000.0, -20.0}, 996.0, {0.6, 0.6, 0.6}, 0.2},
    {{0.0, 0.0, -20.0}, 4.0, {1.0, 0.3, 0.3}, 0.4},
    {{6.0, -1.0, -16.0}, 3.0, {0.3, 1.0, 0.4}, 0.3},
    {{-6.5, -1.5, -15.0}, 2.5, {0.3, 0.4, 1.0}, 0.5},
    {{1.5, -3.0, -11.0}, 1.0, {1.0, 0.9, 0.2}, 0.0},
};
static const Vec light = {-12.0, 18.0, 4.0};

// the distance along the ray to the sphere, or a negative number when it misses
static double hit(const Sphere *s, Vec from, Vec dir) {
    Vec oc = sub(from, s->center);
    double b = dot(oc, dir);
    double c = dot(oc, oc) - s->radius * s->radius;
    double disc = b * b - c;
    if (disc < 0.0) return -1.0;
    double root = sqrt(disc);
    double t = -b - root;
    if (t > 0.001) return t;
    t = -b + root;
    if (t > 0.001) return t;
    return -1.0;
}

static Vec trace(Vec from, Vec dir, int depth) {
    double nearest = 1e30;
    int found = -1;
    for (int i = 0; i < SPHERES; i++) {
        double t = hit(&scene[i], from, dir);
        if (t > 0.0 && t < nearest) {
            nearest = t;
            found = i;
        }
    }
    if (found < 0) {
        double sky = 0.5 * (dir.y + 1.0);
        return vec(1.0 - 0.5 * sky, 1.0 - 0.3 * sky, 1.0);
    }
    const Sphere *s = &scene[found];
    Vec point = add(from, scale(dir, nearest));
    Vec normal = unit(sub(point, s->center));
    Vec to_light = unit(sub(light, point));
    double shade = dot(normal, to_light);
    if (shade < 0.0) shade = 0.0;
    for (int i = 0; i < SPHERES; i++) {
        if (hit(&scene[i], point, to_light) > 0.0) {
            shade = 0.0;
            break;
        }
    }
    Vec color = scale(s->color, 0.15 + 0.85 * shade);
    if (depth > 0 && s->mirror > 0.0) {
        Vec bounce = sub(dir, scale(normal, 2.0 * dot(dir, normal)));
        Vec seen = trace(point, bounce, depth - 1);
        color = add(scale(color, 1.0 - s->mirror), scale(seen, s->mirror));
    }
    return color;
}

static long shade_of(double c) {
    if (c < 0.0) c = 0.0;
    if (c > 1.0) c = 1.0;
    return (long)floor(c * 255.0 + 0.5);
}

int main(int argc, char **argv) {
    int n = argc > 1 ? atoi(argv[1]) : 64;
    long sum = 0;
    Vec eye = vec(0.0, 1.0, 6.0);
    for (int y = 0; y < n; y++) {
        for (int x = 0; x < n; x++) {
            double u = ((double)x + 0.5) / (double)n * 2.0 - 1.0;
            double v = 1.0 - ((double)y + 0.5) / (double)n * 2.0;
            Vec color = trace(eye, unit(vec(u, v, -2.0)), 3);
            sum = (sum * 31 + shade_of(color.x)) % 1000000007;
            sum = (sum * 31 + shade_of(color.y)) % 1000000007;
            sum = (sum * 31 + shade_of(color.z)) % 1000000007;
        }
    }
    printf("%d\n%ld\n", n, sum);
    return 0;
}
