// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// mandelbrot N: the set on an N by N grid over [-1.5, 0.5] x [-1, 1], 50 turns a point, packed 8 points a byte
// as a portable bitmap's rows are. Prints N, the points inside, and a checksum of the bytes in order.
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: i64 = if (args.len > 1) try std.fmt.parseInt(i64, args[1], 10) else 200;
    const size: f64 = @floatFromInt(n);
    var inside: i64 = 0;
    var sum: i64 = 0;
    var y: i64 = 0;
    while (y < n) : (y += 1) {
        const ci = 2.0 * @as(f64, @floatFromInt(y)) / size - 1.0;
        var byte: i64 = 0;
        var bits: u32 = 0;
        var x: i64 = 0;
        while (x < n) : (x += 1) {
            const cr = 2.0 * @as(f64, @floatFromInt(x)) / size - 1.5;
            var zr: f64 = 0.0;
            var zi: f64 = 0.0;
            var bit: i64 = 1;
            for (0..50) |_| {
                const tr = zr * zr - zi * zi + cr;
                zi = 2.0 * zr * zi + ci;
                zr = tr;
                if (zr * zr + zi * zi > 4.0) {
                    bit = 0;
                    break;
                }
            }
            byte = byte * 2 + bit;
            inside += bit;
            bits += 1;
            if (bits == 8) {
                sum = @rem(sum * 31 + byte, 1000000007);
                byte = 0;
                bits = 0;
            }
        }
        if (bits > 0) {
            while (bits < 8) : (bits += 1) {
                byte *= 2;
            }
            sum = @rem(sum * 31 + byte, 1000000007);
        }
    }
    var buffer: [128]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    try stdout.interface.print("{d}\n{d}\n{d}\n", .{ n, inside, sum });
    try stdout.interface.flush();
}
