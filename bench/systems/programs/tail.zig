// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// tail N: N equal small requests. Each builds a list of 32 texts, reads them back into a checksum, writes one
// line of answer and lets the list go. The harness times the gap between one answer and the next.
const std = @import("std");

const items_a_request: i64 = 32;

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: i64 = if (args.len > 1) try std.fmt.parseInt(i64, args[1], 10) else 1000;
    var buffer: [128]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    var check: i64 = 0;
    var i: i64 = 0;
    while (i < n) : (i += 1) {
        var items: std.ArrayList([]u8) = .empty;
        defer {
            for (items.items) |item| gpa.free(item);
            items.deinit(gpa);
        }
        var j: i64 = 0;
        while (j < items_a_request) : (j += 1) {
            try items.append(gpa, try std.fmt.allocPrint(gpa, "item-{d}", .{i * 31 + j}));
        }
        j = 0;
        while (j < items_a_request) : (j += 1) {
            const len: i64 = @intCast(items.items[@intCast(j)].len);
            check = @rem(check * 31 + len + @rem(i * 31 + j, 97), 1000000007);
        }
        // one answer, one write: the buffer is flushed at every line
        try out.print("{d} {d}\n", .{ i, check });
        try out.flush();
    }
}
