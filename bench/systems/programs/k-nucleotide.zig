// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// k-nucleotide FILE: the sequence named THREE of a FASTA file, in capitals. Every window of 1 and of 2 letters is
// counted in a hash table and printed, most frequent first; then the count of five given strings, each found by
// counting every window of its length.
const std = @import("std");
const Allocator = std.mem.Allocator;
const Writer = std.Io.Writer;

const Counts = std.StringHashMapUnmanaged(u64);
const Found = struct { key: []const u8, count: u64 };

fn countWindows(gpa: Allocator, seq: []const u8, width: usize) !Counts {
    var counts: Counts = .empty;
    errdefer counts.deinit(gpa);
    var i: usize = 0;
    while (i + width <= seq.len) : (i += 1) {
        const slot = try counts.getOrPut(gpa, seq[i .. i + width]);
        if (!slot.found_existing) slot.value_ptr.* = 0;
        slot.value_ptr.* += 1;
    }
    return counts;
}

fn mostFirst(_: void, x: Found, y: Found) bool {
    if (x.count != y.count) return x.count > y.count;
    return std.mem.lessThan(u8, x.key, y.key);
}

fn printAll(gpa: Allocator, out: *Writer, seq: []const u8, width: usize) !void {
    var counts = try countWindows(gpa, seq, width);
    defer counts.deinit(gpa);
    var found: std.ArrayList(Found) = .empty;
    defer found.deinit(gpa);
    var entries = counts.iterator();
    while (entries.next()) |entry| {
        try found.append(gpa, .{ .key = entry.key_ptr.*, .count = entry.value_ptr.* });
    }
    std.mem.sortUnstable(Found, found.items, {}, mostFirst);
    for (found.items) |entry| try out.print("{s} {d}\n", .{ entry.key, entry.count });
    try out.writeByte('\n');
}

fn printOne(gpa: Allocator, out: *Writer, seq: []const u8, wanted: []const u8) !void {
    var counts = try countWindows(gpa, seq, wanted.len);
    defer counts.deinit(gpa);
    try out.print("{d}\t{s}\n", .{ counts.get(wanted) orelse 0, wanted });
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    if (args.len < 2) return error.MissingFile;
    const file = try std.Io.Dir.cwd().readFileAlloc(init.io, args[1], gpa, .unlimited);
    defer gpa.free(file);
    var seq: std.ArrayList(u8) = .empty;
    defer seq.deinit(gpa);
    var wanted = false;
    var lines = std.mem.splitScalar(u8, file, '\n');
    while (lines.next()) |line| {
        if (line.len > 0 and line[0] == '>') {
            wanted = std.mem.startsWith(u8, line, ">THREE");
        } else if (wanted) {
            for (line) |c| try seq.append(gpa, std.ascii.toUpper(c));
        }
    }
    var buffer: [4096]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    try printAll(gpa, out, seq.items, 1);
    try printAll(gpa, out, seq.items, 2);
    for ([_][]const u8{ "GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT" }) |one| {
        try printOne(gpa, out, seq.items, one);
    }
    try out.flush();
}
