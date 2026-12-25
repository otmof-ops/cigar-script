// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// fasta N: three DNA sequences in FASTA form, 60 letters a line: 2N letters of one repeated string, then 3N and
// 5N letters drawn by a linear congruential generator from two tables of cumulative probabilities.
const std = @import("std");
const Writer = std.Io.Writer;

const width: usize = 60;

const alu =
    "GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGA" ++
    "CCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCA" ++
    "GCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCC" ++
    "AGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA";

const Letter = struct { letter: u8, weight: f64 };

const iub = [_]Letter{
    .{ .letter = 'a', .weight = 0.27 }, .{ .letter = 'c', .weight = 0.12 }, .{ .letter = 'g', .weight = 0.12 },
    .{ .letter = 't', .weight = 0.27 }, .{ .letter = 'B', .weight = 0.02 }, .{ .letter = 'D', .weight = 0.02 },
    .{ .letter = 'H', .weight = 0.02 }, .{ .letter = 'K', .weight = 0.02 }, .{ .letter = 'M', .weight = 0.02 },
    .{ .letter = 'N', .weight = 0.02 }, .{ .letter = 'R', .weight = 0.02 }, .{ .letter = 'S', .weight = 0.02 },
    .{ .letter = 'V', .weight = 0.02 }, .{ .letter = 'W', .weight = 0.02 }, .{ .letter = 'Y', .weight = 0.02 },
};
const homo = [_]Letter{
    .{ .letter = 'a', .weight = 0.3029549426680 }, .{ .letter = 'c', .weight = 0.1979883004921 },
    .{ .letter = 'g', .weight = 0.1975473066391 }, .{ .letter = 't', .weight = 0.3015094502008 },
};

const Random = struct {
    seed: i64,

    fn next(self: *Random) f64 {
        self.seed = @rem(self.seed * 3877 + 29573, 139968);
        return @as(f64, @floatFromInt(self.seed)) / 139968.0;
    }
};

fn repeat(out: *Writer, header: []const u8, text: []const u8, total: usize) !void {
    var at: usize = 0;
    var count = total;
    var line: [width + 1]u8 = undefined;
    try out.writeAll(header);
    while (count > 0) {
        const len = @min(count, width);
        for (line[0..len]) |*slot| {
            slot.* = text[at];
            at += 1;
            if (at == text.len) at = 0;
        }
        line[len] = '\n';
        try out.writeAll(line[0 .. len + 1]);
        count -= len;
    }
}

fn draw(out: *Writer, header: []const u8, table: []const Letter, total: usize, random: *Random) !void {
    var cumulative: [16]f64 = undefined;
    var sum: f64 = 0.0;
    for (table, 0..) |entry, i| {
        sum += entry.weight;
        cumulative[i] = sum;
    }
    const kinds = table.len;
    var count = total;
    var line: [width + 1]u8 = undefined;
    try out.writeAll(header);
    while (count > 0) {
        const len = @min(count, width);
        for (line[0..len]) |*slot| {
            const r = random.next();
            var pick = kinds - 1;
            for (cumulative[0 .. kinds - 1], 0..) |limit, k| {
                if (r < limit) {
                    pick = k;
                    break;
                }
            }
            slot.* = table[pick].letter;
        }
        line[len] = '\n';
        try out.writeAll(line[0 .. len + 1]);
        count -= len;
    }
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: usize = if (args.len > 1) try std.fmt.parseInt(usize, args[1], 10) else 1000;
    var buffer: [8192]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    var random: Random = .{ .seed = 42 };
    try repeat(out, ">ONE Homo sapiens alu\n", alu, n * 2);
    try draw(out, ">TWO IUB ambiguity codes\n", &iub, n * 3, &random);
    try draw(out, ">THREE Homo sapiens frequency\n", &homo, n * 5, &random);
    try out.flush();
}
