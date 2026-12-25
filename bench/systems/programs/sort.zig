// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// sort N: N generated whole numbers, sorted by the language's own sort.
// Prints the smallest, the middle one, the largest, and the sum of every thousandth.
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: usize = if (args.len > 1) try std.fmt.parseInt(usize, args[1], 10) else 1000;
    const xs = try gpa.alloc(i64, n);
    defer gpa.free(xs);
    var x: i64 = 42;
    for (xs) |*slot| {
        x = @rem(x * 1103515245 + 12345, 2147483648);
        slot.* = x;
    }
    std.mem.sortUnstable(i64, xs, {}, std.sort.asc(i64));
    var sum: i64 = 0;
    var i: usize = 0;
    while (i < n) : (i += 1000) sum += xs[i];
    var buffer: [256]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    try stdout.interface.print("{d}\n{d}\n{d}\n{d}\n", .{ xs[0], xs[n / 2], xs[n - 1], sum });
    try stdout.interface.flush();
}
