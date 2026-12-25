// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// pidigits N: the first N digits of pi by the unbounded spigot, ten a line. The whole numbers are this
// program's own: limbs of nine decimal digits, lowest first, in a list. The state is three of them:
// n (the numerator), d (the denominator) and b, which stands for accumulator + 3n so that nothing is ever
// negative. A digit q = b / d is safe when (b mod d) + n < d.
const std = @import("std");
const Allocator = std.mem.Allocator;

const base: i64 = 1000000000;

const Big = std.ArrayList(i64);

// a = a * m, m a small number
fn scale(gpa: Allocator, a: *Big, m: i64) !void {
    if (m == 0) {
        a.clearRetainingCapacity();
        return;
    }
    var carry: i64 = 0;
    for (a.items) |*limb| {
        const v = limb.* * m + carry;
        limb.* = @rem(v, base);
        carry = @divTrunc(v, base);
    }
    if (carry > 0) try a.append(gpa, carry);
}

// a = a * m + c * k, m and k small numbers
fn scaleAdd(gpa: Allocator, a: *Big, m: i64, c: []const i64, k: i64) !void {
    var carry: i64 = 0;
    const len = @max(a.items.len, c.len);
    for (0..len) |i| {
        var v = carry;
        if (i < a.items.len) v += a.items[i] * m;
        if (i < c.len) v += c[i] * k;
        if (i < a.items.len) {
            a.items[i] = @rem(v, base);
        } else {
            try a.append(gpa, @rem(v, base));
        }
        carry = @divTrunc(v, base);
    }
    if (carry > 0) try a.append(gpa, carry);
    while (a.items.len > 0 and a.items[a.items.len - 1] == 0) _ = a.pop();
}

fn compare(a: []const i64, b: []const i64) std.math.Order {
    if (a.len != b.len) return std.math.order(a.len, b.len);
    var i = a.len;
    while (i > 0) : (i -= 1) {
        if (a[i - 1] != b[i - 1]) return std.math.order(a[i - 1], b[i - 1]);
    }
    return .eq;
}

// a - b * q, for a >= b * q
fn take(gpa: Allocator, a: []const i64, b: []const i64, q: i64) !Big {
    var out: Big = try .initCapacity(gpa, a.len);
    var borrow: i64 = 0;
    for (a, 0..) |limb, i| {
        var v = limb - borrow;
        if (i < b.len) v -= b[i] * q;
        borrow = 0;
        if (v < 0) {
            borrow = @divTrunc(-v + base - 1, base);
            v += borrow * base;
        }
        out.appendAssumeCapacity(v);
    }
    while (out.items.len > 0 and out.items[out.items.len - 1] == 0) _ = out.pop();
    return out;
}

// a + b
fn sum(gpa: Allocator, a: []const i64, b: []const i64) !Big {
    const len = @max(a.len, b.len);
    var out: Big = try .initCapacity(gpa, len + 1);
    var carry: i64 = 0;
    for (0..len) |i| {
        var v = carry;
        if (i < a.len) v += a[i];
        if (i < b.len) v += b[i];
        out.appendAssumeCapacity(@rem(v, base));
        carry = @divTrunc(v, base);
    }
    if (carry > 0) out.appendAssumeCapacity(carry);
    return out;
}

// the top of a as a floating-point number, scaled as if it had `len` limbs
fn top(a: []const i64, len: usize) f64 {
    var value: f64 = 0.0;
    var i = len;
    while (i > 0 and i + 3 > len) : (i -= 1) {
        const limb: f64 = if (i <= a.len) @floatFromInt(a[i - 1]) else 0.0;
        value = value * @as(f64, @floatFromInt(base)) + limb;
    }
    return value;
}

const Division = struct { quotient: i64, rest: Big };

// a / b and a mod b, for a quotient that fits a small number
fn divide(gpa: Allocator, a: []const i64, b: []const i64) !Division {
    if (compare(a, b) == .lt) {
        var rest: Big = try .initCapacity(gpa, a.len);
        rest.appendSliceAssumeCapacity(a);
        return .{ .quotient = 0, .rest = rest };
    }
    var q: i64 = @intFromFloat(top(a, a.len) / top(b, a.len));
    // the guess is within one of the answer: step it down until b * q fits under a, then up while it can
    while (true) {
        var product: Big = try .initCapacity(gpa, b.len + 1);
        defer product.deinit(gpa);
        product.appendSliceAssumeCapacity(b);
        try scale(gpa, &product, q);
        if (compare(product.items, a) != .gt) break;
        q -= 1;
    }
    var rest = try take(gpa, a, b, q);
    while (compare(rest.items, b) != .lt) {
        const less = try take(gpa, rest.items, b, 1);
        rest.deinit(gpa);
        rest = less;
        q += 1;
    }
    return .{ .quotient = q, .rest = rest };
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n: usize = if (args.len > 1) try std.fmt.parseInt(usize, args[1], 10) else 30;
    var buffer: [4096]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buffer);
    const out = &stdout.interface;
    var num: Big = .empty;
    defer num.deinit(gpa);
    var den: Big = .empty;
    defer den.deinit(gpa);
    var b: Big = .empty;
    defer b.deinit(gpa);
    try num.append(gpa, 1);
    try den.append(gpa, 1);
    try b.append(gpa, 3);
    var printed: usize = 0;
    var k: i64 = 0;
    var line: [10]u8 = undefined;
    while (printed < n) {
        k += 1;
        const k2 = 2 * k + 1;
        try scaleAdd(gpa, &b, k2, num.items, k - 1);
        try scale(gpa, &den, k2);
        try scale(gpa, &num, k);
        var d = try divide(gpa, b.items, den.items);
        var total = try sum(gpa, d.rest.items, num.items);
        defer total.deinit(gpa);
        if (compare(total.items, den.items) != .lt) {
            d.rest.deinit(gpa);
            continue;
        }
        line[printed % 10] = '0' + @as(u8, @intCast(d.quotient));
        printed += 1;
        if (printed % 10 == 0) try out.print("{s}\t:{d}\n", .{ line[0..], printed });
        b.deinit(gpa);
        b = d.rest;
        try scale(gpa, &b, 10);
        try scale(gpa, &num, 10);
    }
    if (printed % 10 != 0) {
        @memset(line[printed % 10 ..], ' ');
        try out.print("{s}\t:{d}\n", .{ line[0..], printed });
    }
    try out.flush();
}
