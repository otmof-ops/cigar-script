// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// reverse-complement FILE: each sequence of a FASTA file written backwards with every letter's complement,
// in capitals, 60 letters a line, under its own header.
const std = @import("std");
const Writer = std.Io.Writer;

const width: usize = 60;

fn flushSequence(out: *Writer, seq: []const u8, complement: *const [256]u8) !void {
    var line: [width + 1]u8 = undefined;
    var left = seq.len;
    while (left > 0) {
        const len = @min(left, width);
        for (line[0..len]) |*slot| {
            left -= 1;
            slot.* = complement[seq[left]];
        }
        line[len] = '\n';
        try out.writeAll(line[0 .. len + 1]);
    }
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    if (args.len < 2) return error.MissingFile;
    const file = try std.Io.Dir.cwd().readFileAlloc(init.io, args[1], gpa, .unlimited);
    defer gpa.free(file);
    var complement: [256]u8 = undefined;
    for (&complement, 0..) |*slot, i| slot.* = @intCast(i);
    for ("ACGTUMRWSYKVHDBN", "TGCAAKYWSRMBDHVN") |from, to| {
        complement[from] = to;
        complement[std.ascii.toLower(from)] = to;
    }
    var buffer: [8192]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    var seq: std.ArrayList(u8) = .empty;
    defer seq.deinit(gpa);
    const text = if (std.mem.endsWith(u8, file, "\n")) file[0 .. file.len - 1] else file;
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |line| {
        if (line.len > 0 and line[0] == '>') {
            try flushSequence(out, seq.items, &complement);
            seq.clearRetainingCapacity();
            try out.writeAll(line);
            try out.writeByte('\n');
        } else {
            try seq.appendSlice(gpa, line);
        }
    }
    try flushSequence(out, seq.items, &complement);
    try out.flush();
}
