// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// spectral-norm N: the largest singular value of the infinite matrix A(i, j) = 1 / ((i + j)(i + j + 1) / 2 + i + 1),
// cut to N by N, by ten rounds of the power method. Prints floor(norm * 1e9 + 0.5).
const std = @import("std");

fn a(i: usize, j: usize) f64 {
    return 1.0 / @as(f64, @floatFromInt((i + j) * (i + j + 1) / 2 + i + 1));
}

fn times(u: []const f64, out: []f64) void {
    for (out, 0..) |*slot, i| {
        var sum: f64 = 0.0;
        for (u, 0..) |x, j| {
            sum += a(i, j) * x;
        }
        slot.* = sum;
    }
}

fn timesTransposed(u: []const f64, out: []f64) void {
    for (out, 0..) |*slot, i| {
        var sum: f64 = 0.0;
        for (u, 0..) |x, j| {
            sum += a(j, i) * x;
        }
        slot.* = sum;
    }
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: usize = if (args.len > 1) try std.fmt.parseInt(usize, args[1], 10) else 100;
    const u = try gpa.alloc(f64, n);
    defer gpa.free(u);
    const v = try gpa.alloc(f64, n);
    defer gpa.free(v);
    const t = try gpa.alloc(f64, n);
    defer gpa.free(t);
    @memset(u, 1.0);
    @memset(v, 0.0);
    for (0..10) |_| {
        times(u, t);
        timesTransposed(t, v);
        times(v, t);
        timesTransposed(t, u);
    }
    var vbv: f64 = 0.0;
    var vv: f64 = 0.0;
    for (u, v) |ui, vi| {
        vbv += ui * vi;
        vv += vi * vi;
    }
    const norm: i64 = @intFromFloat(@floor(@sqrt(vbv / vv) * 1e9 + 0.5));
    var buffer: [64]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    try stdout.interface.print("{d}\n", .{norm});
    try stdout.interface.flush();
}
