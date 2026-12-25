// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// ray-tracer N: an N by N picture of five spheres under one light: a ray a point, a shadow ray at each hit,
// mirror bounces three deep. Prints N and a checksum of the picture's red, green and blue values (0 to 255).

use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy)]
struct Vec3 {
    x: f64,
    y: f64,
    z: f64,
}

const fn vec(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, b: Vec3) -> Vec3 {
        vec(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, b: Vec3) -> Vec3 {
        vec(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f64) -> Vec3 {
        vec(self.x * k, self.y * k, self.z * k)
    }
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn unit(a: Vec3) -> Vec3 {
    a * (1.0 / dot(a, a).sqrt())
}

struct Sphere {
    center: Vec3,
    radius: f64,
    color: Vec3,
    mirror: f64,
}

const SCENE: [Sphere; 5] = [
    Sphere {
        center: vec(0.0, -1000.0, -20.0),
        radius: 996.0,
        color: vec(0.6, 0.6, 0.6),
        mirror: 0.2,
    },
    Sphere {
        center: vec(0.0, 0.0, -20.0),
        radius: 4.0,
        color: vec(1.0, 0.3, 0.3),
        mirror: 0.4,
    },
    Sphere {
        center: vec(6.0, -1.0, -16.0),
        radius: 3.0,
        color: vec(0.3, 1.0, 0.4),
        mirror: 0.3,
    },
    Sphere {
        center: vec(-6.5, -1.5, -15.0),
        radius: 2.5,
        color: vec(0.3, 0.4, 1.0),
        mirror: 0.5,
    },
    Sphere {
        center: vec(1.5, -3.0, -11.0),
        radius: 1.0,
        color: vec(1.0, 0.9, 0.2),
        mirror: 0.0,
    },
];
const LIGHT: Vec3 = vec(-12.0, 18.0, 4.0);

// the distance along the ray to the sphere, or a negative number when it misses
fn hit(s: &Sphere, from: Vec3, dir: Vec3) -> f64 {
    let oc = from - s.center;
    let b = dot(oc, dir);
    let c = dot(oc, oc) - s.radius * s.radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return -1.0;
    }
    let root = disc.sqrt();
    let t = -b - root;
    if t > 0.001 {
        return t;
    }
    let t = -b + root;
    if t > 0.001 {
        return t;
    }
    -1.0
}

fn trace(from: Vec3, dir: Vec3, depth: u32) -> Vec3 {
    let mut nearest = 1e30;
    let mut found: Option<&Sphere> = None;
    for s in &SCENE {
        let t = hit(s, from, dir);
        if t > 0.0 && t < nearest {
            nearest = t;
            found = Some(s);
        }
    }
    let Some(s) = found else {
        let sky = 0.5 * (dir.y + 1.0);
        return vec(1.0 - 0.5 * sky, 1.0 - 0.3 * sky, 1.0);
    };
    let point = from + dir * nearest;
    let normal = unit(point - s.center);
    let to_light = unit(LIGHT - point);
    let mut shade = dot(normal, to_light);
    if shade < 0.0 {
        shade = 0.0;
    }
    for other in &SCENE {
        if hit(other, point, to_light) > 0.0 {
            shade = 0.0;
            break;
        }
    }
    let mut color = s.color * (0.15 + 0.85 * shade);
    if depth > 0 && s.mirror > 0.0 {
        let bounce = dir - normal * (2.0 * dot(dir, normal));
        let seen = trace(point, bounce, depth - 1);
        color = color * (1.0 - s.mirror) + seen * s.mirror;
    }
    color
}

fn shade_of(c: f64) -> i64 {
    (c.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as i64
}

fn main() {
    let n: u32 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(64);
    let mut sum: i64 = 0;
    let eye = vec(0.0, 1.0, 6.0);
    for y in 0..n {
        for x in 0..n {
            let u = (x as f64 + 0.5) / n as f64 * 2.0 - 1.0;
            let v = 1.0 - (y as f64 + 0.5) / n as f64 * 2.0;
            let color = trace(eye, unit(vec(u, v, -2.0)), 3);
            sum = (sum * 31 + shade_of(color.x)) % 1_000_000_007;
            sum = (sum * 31 + shade_of(color.y)) % 1_000_000_007;
            sum = (sum * 31 + shade_of(color.z)) % 1_000_000_007;
        }
    }
    println!("{n}\n{sum}");
}
