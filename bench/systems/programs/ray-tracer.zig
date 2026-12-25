// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// ray-tracer N: an N by N picture of five spheres under one light: a ray a point, a shadow ray at each hit,
// mirror bounces three deep. Prints N and a checksum of the picture's red, green and blue values (0 to 255).
const std = @import("std");

const Vec = struct {
    x: f64,
    y: f64,
    z: f64,

    fn add(a: Vec, b: Vec) Vec {
        return .{ .x = a.x + b.x, .y = a.y + b.y, .z = a.z + b.z };
    }
    fn sub(a: Vec, b: Vec) Vec {
        return .{ .x = a.x - b.x, .y = a.y - b.y, .z = a.z - b.z };
    }
    fn scale(a: Vec, k: f64) Vec {
        return .{ .x = a.x * k, .y = a.y * k, .z = a.z * k };
    }
    fn dot(a: Vec, b: Vec) f64 {
        return a.x * b.x + a.y * b.y + a.z * b.z;
    }
    fn unit(a: Vec) Vec {
        return a.scale(1.0 / @sqrt(a.dot(a)));
    }
};

const Sphere = struct {
    center: Vec,
    radius: f64,
    color: Vec,
    mirror: f64,
};

const scene = [_]Sphere{
    .{ .center = .{ .x = 0.0, .y = -1000.0, .z = -20.0 }, .radius = 996.0, .color = .{ .x = 0.6, .y = 0.6, .z = 0.6 }, .mirror = 0.2 },
    .{ .center = .{ .x = 0.0, .y = 0.0, .z = -20.0 }, .radius = 4.0, .color = .{ .x = 1.0, .y = 0.3, .z = 0.3 }, .mirror = 0.4 },
    .{ .center = .{ .x = 6.0, .y = -1.0, .z = -16.0 }, .radius = 3.0, .color = .{ .x = 0.3, .y = 1.0, .z = 0.4 }, .mirror = 0.3 },
    .{ .center = .{ .x = -6.5, .y = -1.5, .z = -15.0 }, .radius = 2.5, .color = .{ .x = 0.3, .y = 0.4, .z = 1.0 }, .mirror = 0.5 },
    .{ .center = .{ .x = 1.5, .y = -3.0, .z = -11.0 }, .radius = 1.0, .color = .{ .x = 1.0, .y = 0.9, .z = 0.2 }, .mirror = 0.0 },
};
const light: Vec = .{ .x = -12.0, .y = 18.0, .z = 4.0 };

// the distance along the ray to the sphere, or a negative number when it misses
fn hit(s: *const Sphere, from: Vec, dir: Vec) f64 {
    const oc = from.sub(s.center);
    const b = oc.dot(dir);
    const c = oc.dot(oc) - s.radius * s.radius;
    const disc = b * b - c;
    if (disc < 0.0) return -1.0;
    const root = @sqrt(disc);
    var t = -b - root;
    if (t > 0.001) return t;
    t = -b + root;
    if (t > 0.001) return t;
    return -1.0;
}

fn trace(from: Vec, dir: Vec, depth: u32) Vec {
    var nearest: f64 = 1e30;
    var found: ?*const Sphere = null;
    for (&scene) |*s| {
        const t = hit(s, from, dir);
        if (t > 0.0 and t < nearest) {
            nearest = t;
            found = s;
        }
    }
    const s = found orelse {
        const sky = 0.5 * (dir.y + 1.0);
        return .{ .x = 1.0 - 0.5 * sky, .y = 1.0 - 0.3 * sky, .z = 1.0 };
    };
    const point = from.add(dir.scale(nearest));
    const normal = point.sub(s.center).unit();
    const to_light = light.sub(point).unit();
    var shade = normal.dot(to_light);
    if (shade < 0.0) shade = 0.0;
    for (&scene) |*other| {
        if (hit(other, point, to_light) > 0.0) {
            shade = 0.0;
            break;
        }
    }
    var color = s.color.scale(0.15 + 0.85 * shade);
    if (depth > 0 and s.mirror > 0.0) {
        const bounce = dir.sub(normal.scale(2.0 * dir.dot(normal)));
        const seen = trace(point, bounce, depth - 1);
        color = color.scale(1.0 - s.mirror).add(seen.scale(s.mirror));
    }
    return color;
}

fn shadeOf(c: f64) i64 {
    return @intFromFloat(@floor(std.math.clamp(c, 0.0, 1.0) * 255.0 + 0.5));
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: u32 = if (args.len > 1) try std.fmt.parseInt(u32, args[1], 10) else 64;
    const size: f64 = @floatFromInt(n);
    var sum: i64 = 0;
    const eye: Vec = .{ .x = 0.0, .y = 1.0, .z = 6.0 };
    for (0..n) |y| {
        for (0..n) |x| {
            const u = (@as(f64, @floatFromInt(x)) + 0.5) / size * 2.0 - 1.0;
            const v = 1.0 - (@as(f64, @floatFromInt(y)) + 0.5) / size * 2.0;
            const dir: Vec = .{ .x = u, .y = v, .z = -2.0 };
            const color = trace(eye, dir.unit(), 3);
            sum = @rem(sum * 31 + shadeOf(color.x), 1000000007);
            sum = @rem(sum * 31 + shadeOf(color.y), 1000000007);
            sum = @rem(sum * 31 + shadeOf(color.z), 1000000007);
        }
    }
    var buffer: [128]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    try stdout.interface.print("{d}\n{d}\n", .{ n, sum });
    try stdout.interface.flush();
}
