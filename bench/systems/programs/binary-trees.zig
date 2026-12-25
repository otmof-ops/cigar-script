// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// binary-trees N: build and count complete binary trees, one node an allocation: a stretch tree of depth N + 1,
// one tree of depth N kept to the end, and for each depth 4, 6, ... N, 2^(N - depth + 4) trees built and let go.
const std = @import("std");
const Allocator = std.mem.Allocator;

const Node = struct {
    left: ?*Node,
    right: ?*Node,
};

fn build(gpa: Allocator, depth: u32) Allocator.Error!*Node {
    const node = try gpa.create(Node);
    if (depth == 0) {
        node.* = .{ .left = null, .right = null };
    } else {
        node.* = .{ .left = try build(gpa, depth - 1), .right = try build(gpa, depth - 1) };
    }
    return node;
}

fn count(node: *const Node) i64 {
    const left = node.left orelse return 1;
    const right = node.right orelse return 1;
    return 1 + count(left) + count(right);
}

fn drop(gpa: Allocator, node: *Node) void {
    if (node.left) |left| drop(gpa, left);
    if (node.right) |right| drop(gpa, right);
    gpa.destroy(node);
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: u32 = if (args.len > 1) try std.fmt.parseInt(u32, args[1], 10) else 6;
    const max = @max(n, 6);
    var buffer: [256]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    {
        const stretch = try build(gpa, max + 1);
        defer drop(gpa, stretch);
        try out.print("stretch tree of depth {d}\t check: {d}\n", .{ max + 1, count(stretch) });
    }
    const kept = try build(gpa, max);
    defer drop(gpa, kept);
    var depth: u32 = 4;
    while (depth <= max) : (depth += 2) {
        var trees: i64 = 1;
        for (0..max - depth + 4) |_| trees *= 2;
        var check: i64 = 0;
        var i: i64 = 0;
        while (i < trees) : (i += 1) {
            const tree = try build(gpa, depth);
            defer drop(gpa, tree);
            check += count(tree);
        }
        try out.print("{d}\t trees of depth {d}\t check: {d}\n", .{ trees, depth, check });
    }
    try out.print("long lived tree of depth {d}\t check: {d}\n", .{ max, count(kept) });
    try out.flush();
}
