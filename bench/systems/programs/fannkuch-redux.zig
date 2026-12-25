// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fannkuch-redux N: every permutation of 1..N in the benchmark's order, each flipped until 1 leads.
// Prints the checksum (flips added for even-numbered permutations, taken off for odd) and the most flips.
const std = @import("std");

const Result = struct { checksum: i64, most: i64 };

fn fannkuch(n: usize) Result {
    var perm_store: [16]usize = undefined;
    var work_store: [16]usize = undefined;
    var count_store: [16]usize = undefined;
    const perm = perm_store[0..n];
    const work = work_store[0..n];
    const count = count_store[0..n];
    for (perm, 0..) |*p, i| p.* = i;
    var r = n;
    var checksum: i64 = 0;
    var most: i64 = 0;
    var index: u64 = 0;
    while (true) {
        while (r != 1) {
            count[r - 1] = r;
            r -= 1;
        }
        @memcpy(work, perm);
        var flips: i64 = 0;
        var k = work[0];
        while (k != 0) {
            std.mem.reverse(usize, work[0 .. k + 1]);
            flips += 1;
            k = work[0];
        }
        most = @max(most, flips);
        checksum += if (index % 2 == 0) flips else -flips;
        index += 1;
        while (true) {
            if (r == n) return .{ .checksum = checksum, .most = most };
            std.mem.rotate(usize, perm[0 .. r + 1], 1);
            count[r] -= 1;
            if (count[r] > 0) break;
            r += 1;
        }
    }
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: usize = if (args.len > 1) try std.fmt.parseInt(usize, args[1], 10) else 7;
    if (n < 1 or n > 16) return error.OutOfRange;
    const result = fannkuch(n);
    var buffer: [128]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    try stdout.interface.print("{d}\nPfannkuchen({d}) = {d}\n", .{ result.checksum, n, result.most });
    try stdout.interface.flush();
}
