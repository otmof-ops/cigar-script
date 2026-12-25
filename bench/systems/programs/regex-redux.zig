// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// regex-redux FILE: a FASTA file with its headers and line ends taken out, searched for nine patterns and then
// rewritten by five. The matcher is this program's own, for the patterns the benchmark uses: alternatives of
// letters and sets of letters, a set repeated with `*`. Leftmost match, first alternative, longest repeat.
const std = @import("std");
const Allocator = std.mem.Allocator;

const Atom = struct {
    takes: [256]bool = @splat(false),
    star: bool = false,
};

const Alternative = std.ArrayList(Atom);
const Pattern = std.ArrayList(Alternative);

fn compile(gpa: Allocator, source: []const u8) !Pattern {
    var pattern: Pattern = .empty;
    try pattern.append(gpa, .empty);
    var i: usize = 0;
    while (i < source.len) : (i += 1) {
        const c = source[i];
        const alt = &pattern.items[pattern.items.len - 1];
        if (c == '|') {
            try pattern.append(gpa, .empty);
        } else if (c == '*') {
            alt.items[alt.items.len - 1].star = true;
        } else if (c == '[') {
            var atom: Atom = .{};
            var negated = false;
            i += 1;
            if (source[i] == '^') {
                negated = true;
                i += 1;
            }
            while (source[i] != ']') : (i += 1) atom.takes[source[i]] = true;
            if (negated) {
                for (&atom.takes) |*slot| slot.* = !slot.*;
            }
            try alt.append(gpa, atom);
        } else {
            if (c == '\\') i += 1;
            var atom: Atom = .{};
            atom.takes[source[i]] = true;
            try alt.append(gpa, atom);
        }
    }
    return pattern;
}

fn release(gpa: Allocator, pattern: *Pattern) void {
    for (pattern.items) |*alt| alt.deinit(gpa);
    pattern.deinit(gpa);
}

// where a match of alt's atoms from `at` on ends, starting at text[from]; null when there is none
fn matchHere(alt: []const Atom, at: usize, text: []const u8, from: usize) ?usize {
    if (at == alt.len) return from;
    const atom = &alt[at];
    if (atom.star) {
        var end = from;
        while (end < text.len and atom.takes[text[end]]) end += 1;
        while (true) : (end -= 1) {
            if (matchHere(alt, at + 1, text, end)) |rest| return rest;
            if (end == from) return null;
        }
    }
    if (from < text.len and atom.takes[text[from]]) return matchHere(alt, at + 1, text, from + 1);
    return null;
}

fn matchAt(pattern: []const Alternative, text: []const u8, from: usize) ?usize {
    for (pattern) |alt| {
        if (matchHere(alt.items, 0, text, from)) |end| {
            if (end > from) return end;
        }
    }
    return null;
}

fn countMatches(gpa: Allocator, source: []const u8, text: []const u8) !usize {
    var pattern = try compile(gpa, source);
    defer release(gpa, &pattern);
    var count: usize = 0;
    var at: usize = 0;
    while (at < text.len) {
        if (matchAt(pattern.items, text, at)) |end| {
            count += 1;
            at = end;
        } else {
            at += 1;
        }
    }
    return count;
}

fn replaceAll(gpa: Allocator, source: []const u8, with: []const u8, text: []const u8) !std.ArrayList(u8) {
    var pattern = try compile(gpa, source);
    defer release(gpa, &pattern);
    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(gpa);
    var at: usize = 0;
    var kept: usize = 0;
    while (at < text.len) {
        if (matchAt(pattern.items, text, at)) |end| {
            try out.appendSlice(gpa, text[kept..at]);
            try out.appendSlice(gpa, with);
            at = end;
            kept = end;
        } else {
            at += 1;
        }
    }
    try out.appendSlice(gpa, text[kept..]);
    return out;
}

const variants = [_][]const u8{
    "agggtaaa|tttaccct",         "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t",
    "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct", "aggg[acg]aaa|ttt[cgt]ccct",
    "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct",
};
const rewrites = [_][2][]const u8{
    .{ "tHa[Nt]", "<4>" }, .{ "aND|caN|Ha[DS]|WaS", "<3>" }, .{ "a[NSt]|BY", "<2>" },
    .{ "<[^>]*>", "|" },   .{ "\\|[^|][^|]*\\|", "-" },
};

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    if (args.len < 2) return error.MissingFile;
    const file = try std.Io.Dir.cwd().readFileAlloc(init.io, args[1], gpa, .unlimited);
    defer gpa.free(file);
    var text: std.ArrayList(u8) = .empty;
    defer text.deinit(gpa);
    var lines = std.mem.splitScalar(u8, file, '\n');
    while (lines.next()) |line| {
        if (line.len == 0 or line[0] != '>') try text.appendSlice(gpa, line);
    }
    const cleaned = text.items.len;
    var buffer: [4096]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    for (variants) |variant| {
        try out.print("{s} {d}\n", .{ variant, try countMatches(gpa, variant, text.items) });
    }
    for (rewrites) |rewrite| {
        const next = try replaceAll(gpa, rewrite[0], rewrite[1], text.items);
        text.deinit(gpa);
        text = next;
    }
    try out.print("\n{d}\n{d}\n{d}\n", .{ file.len, cleaned, text.items.len });
    try out.flush();
}
