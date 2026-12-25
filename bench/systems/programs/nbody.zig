// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// nbody N: the sun and four planets, N leapfrog steps of 0.01 days.
// Prints the system's energy before and after, each as floor(e * 1e9 + 0.5).
const std = @import("std");

const Body = struct {
    x: f64,
    y: f64,
    z: f64,
    vx: f64,
    vy: f64,
    vz: f64,
    mass: f64,
};

const pi: f64 = 3.141592653589793;
const days: f64 = 365.24;
const sm: f64 = 4.0 * pi * pi;

fn energy(b: *const [5]Body) f64 {
    var e: f64 = 0.0;
    for (b, 0..) |bi, i| {
        e += 0.5 * bi.mass * (bi.vx * bi.vx + bi.vy * bi.vy + bi.vz * bi.vz);
        for (b[i + 1 ..]) |bj| {
            const dx = bi.x - bj.x;
            const dy = bi.y - bj.y;
            const dz = bi.z - bj.z;
            e -= bi.mass * bj.mass / @sqrt(dx * dx + dy * dy + dz * dz);
        }
    }
    return e;
}

fn advance(b: *[5]Body, dt: f64) void {
    for (0..b.len) |i| {
        for (i + 1..b.len) |j| {
            const dx = b[i].x - b[j].x;
            const dy = b[i].y - b[j].y;
            const dz = b[i].z - b[j].z;
            const d2 = dx * dx + dy * dy + dz * dz;
            const mag = dt / (d2 * @sqrt(d2));
            b[i].vx -= dx * b[j].mass * mag;
            b[i].vy -= dy * b[j].mass * mag;
            b[i].vz -= dz * b[j].mass * mag;
            b[j].vx += dx * b[i].mass * mag;
            b[j].vy += dy * b[i].mass * mag;
            b[j].vz += dz * b[i].mass * mag;
        }
    }
    for (b) |*body| {
        body.x += dt * body.vx;
        body.y += dt * body.vy;
        body.z += dt * body.vz;
    }
}

fn scaled(e: f64) i64 {
    return @intFromFloat(@floor(e * 1e9 + 0.5));
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: usize = if (args.len > 1) try std.fmt.parseInt(usize, args[1], 10) else 1000;
    var b = [5]Body{
        .{ .x = 0.0, .y = 0.0, .z = 0.0, .vx = 0.0, .vy = 0.0, .vz = 0.0, .mass = sm },
        .{
            .x = 4.84143144246472090,
            .y = -1.16032004402742839,
            .z = -0.103622044471123109,
            .vx = 0.00166007664274403694 * days,
            .vy = 0.00769901118419740425 * days,
            .vz = -0.0000690460016972063023 * days,
            .mass = 0.000954791938424326609 * sm,
        },
        .{
            .x = 8.34336671824457987,
            .y = 4.12479856412430479,
            .z = -0.403523417114321381,
            .vx = -0.00276742510726862411 * days,
            .vy = 0.00499852801234917238 * days,
            .vz = 0.0000230417297573763929 * days,
            .mass = 0.000285885980666130812 * sm,
        },
        .{
            .x = 12.8943695621391310,
            .y = -15.1111514016986312,
            .z = -0.223307578892655734,
            .vx = 0.00296460137564761618 * days,
            .vy = 0.00237847173959480950 * days,
            .vz = -0.0000296589568540237556 * days,
            .mass = 0.0000436624404335156298 * sm,
        },
        .{
            .x = 15.3796971148509165,
            .y = -25.9193146099879641,
            .z = 0.179258772950371181,
            .vx = 0.00268067772490389322 * days,
            .vy = 0.00162824170038242295 * days,
            .vz = -0.0000951592254519715870 * days,
            .mass = 0.0000515138902046611451 * sm,
        },
    };
    var px: f64 = 0.0;
    var py: f64 = 0.0;
    var pz: f64 = 0.0;
    for (b) |body| {
        px += body.vx * body.mass;
        py += body.vy * body.mass;
        pz += body.vz * body.mass;
    }
    b[0].vx = -px / sm;
    b[0].vy = -py / sm;
    b[0].vz = -pz / sm;
    var buffer: [256]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    try out.print("{d}\n", .{scaled(energy(&b))});
    for (0..n) |_| {
        advance(&b, 0.01);
    }
    try out.print("{d}\n", .{scaled(energy(&b))});
    try out.flush();
}
