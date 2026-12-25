// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// hashmap N: N inserts of generated keys, N lookups that hit and N that miss, then every other key removed.
// Prints the size after the inserts, the sum of the values found, the misses that hit, and the size at the end.
const std = @import("std");

fn nextKey(x: i64) i64 {
    return @rem(x * 1103515245 + 12345, 2147483648);
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: i64 = if (args.len > 1) try std.fmt.parseInt(i64, args[1], 10) else 1000;
    var buffer: [256]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    var m: std.AutoHashMapUnmanaged(i64, i64) = .empty;
    defer m.deinit(gpa);
    var x: i64 = 42;
    var i: i64 = 0;
    while (i < n) : (i += 1) {
        x = nextKey(x);
        try m.put(gpa, x, i);
    }
    try out.print("{d}\n", .{m.count()});
    var sum: i64 = 0;
    var wrong: i64 = 0;
    x = 42;
    i = 0;
    while (i < n) : (i += 1) {
        x = nextKey(x);
        if (m.get(x)) |value| sum += value;
        if (m.contains(x + 2147483648)) wrong += 1;
    }
    try out.print("{d}\n{d}\n", .{ sum, wrong });
    x = 42;
    i = 0;
    while (i < n) : (i += 1) {
        x = nextKey(x);
        if (@rem(i, 2) == 0) _ = m.remove(x);
    }
    try out.print("{d}\n", .{m.count()});
    try out.flush();
}
