// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// json FILE: read a JSON file into a tree and write the tree back, with no spaces. The parser and the writer
// are this program's own. An object keeps its members in the order read. Numbers are whole (the input has no
// fractions; one is an error here).
const std = @import("std");
const Allocator = std.mem.Allocator;

const Value = union(enum) {
    nothing,
    truth: bool,
    number: i64,
    text: []u8,
    list: std.ArrayList(Value),
    object: std.ArrayList(Member),

    fn deinit(self: *Value, gpa: Allocator) void {
        switch (self.*) {
            .nothing, .truth, .number => {},
            .text => |text| gpa.free(text),
            .list => |*items| {
                for (items.items) |*item| item.deinit(gpa);
                items.deinit(gpa);
            },
            .object => |*members| {
                for (members.items) |*member| {
                    gpa.free(member.key);
                    member.value.deinit(gpa);
                }
                members.deinit(gpa);
            },
        }
    }
};

const Member = struct { key: []u8, value: Value };

const ParseError = error{
    EndOfText,
    BadEscape,
    BadHexDigit,
    ExpectedKey,
    ExpectedColon,
    ExpectedSeparator,
    NotAValue,
    NotWhole,
} || Allocator.Error;

const Reader = struct {
    text: []const u8,
    at: usize = 0,
    gpa: Allocator,

    fn peek(r: *const Reader) ?u8 {
        return if (r.at < r.text.len) r.text[r.at] else null;
    }

    fn skipSpace(r: *Reader) void {
        while (r.peek()) |c| {
            if (c != ' ' and c != '\n' and c != '\t' and c != '\r') break;
            r.at += 1;
        }
    }

    fn hex4(r: *Reader) ParseError!u21 {
        var code: u21 = 0;
        for (0..4) |_| {
            const c = r.peek() orelse return error.EndOfText;
            const digit = std.fmt.charToDigit(c, 16) catch return error.BadHexDigit;
            code = code * 16 + digit;
            r.at += 1;
        }
        return code;
    }

    fn parseText(r: *Reader) ParseError![]u8 {
        var out: std.ArrayList(u8) = .empty;
        errdefer out.deinit(r.gpa);
        r.at += 1;
        while (true) {
            const start = r.at;
            while (r.peek()) |c| {
                if (c == '"' or c == '\\') break;
                r.at += 1;
            }
            const stop = r.peek() orelse return error.EndOfText;
            try out.appendSlice(r.gpa, r.text[start..r.at]);
            r.at += 1;
            if (stop == '"') return out.toOwnedSlice(r.gpa);
            const c = r.peek() orelse return error.EndOfText;
            r.at += 1;
            switch (c) {
                'n' => try out.append(r.gpa, '\n'),
                't' => try out.append(r.gpa, '\t'),
                'r' => try out.append(r.gpa, '\r'),
                'b' => try out.append(r.gpa, 8),
                'f' => try out.append(r.gpa, 12),
                'u' => {
                    var code = try r.hex4();
                    if (code >= 0xD800 and code < 0xDC00 and std.mem.startsWith(u8, r.text[r.at..], "\\u")) {
                        r.at += 2;
                        const low = try r.hex4();
                        if (low < 0xDC00 or low > 0xDFFF) return error.BadEscape;
                        code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                    }
                    var encoded: [4]u8 = undefined;
                    const len = std.unicode.utf8Encode(code, &encoded) catch return error.BadEscape;
                    try out.appendSlice(r.gpa, encoded[0..len]);
                },
                '"', '\\', '/' => try out.append(r.gpa, c),
                else => return error.BadEscape,
            }
        }
    }

    fn parseList(r: *Reader) ParseError!Value {
        var items: std.ArrayList(Value) = .empty;
        errdefer {
            for (items.items) |*item| item.deinit(r.gpa);
            items.deinit(r.gpa);
        }
        r.at += 1;
        r.skipSpace();
        if (r.peek() == ']') {
            r.at += 1;
            return .{ .list = items };
        }
        while (true) {
            try items.append(r.gpa, try r.parseValue());
            r.skipSpace();
            const c = r.peek() orelse return error.EndOfText;
            r.at += 1;
            if (c == ']') return .{ .list = items };
            if (c != ',') return error.ExpectedSeparator;
        }
    }

    fn parseObject(r: *Reader) ParseError!Value {
        var members: std.ArrayList(Member) = .empty;
        errdefer {
            for (members.items) |*member| {
                r.gpa.free(member.key);
                member.value.deinit(r.gpa);
            }
            members.deinit(r.gpa);
        }
        r.at += 1;
        r.skipSpace();
        if (r.peek() == '}') {
            r.at += 1;
            return .{ .object = members };
        }
        while (true) {
            r.skipSpace();
            if (r.peek() != '"') return error.ExpectedKey;
            const key = try r.parseText();
            errdefer r.gpa.free(key);
            r.skipSpace();
            if (r.peek() != ':') return error.ExpectedColon;
            r.at += 1;
            var value = try r.parseValue();
            errdefer value.deinit(r.gpa);
            try members.append(r.gpa, .{ .key = key, .value = value });
            r.skipSpace();
            const c = r.peek() orelse return error.EndOfText;
            r.at += 1;
            if (c == '}') return .{ .object = members };
            if (c != ',') return error.ExpectedSeparator;
        }
    }

    fn parseValue(r: *Reader) ParseError!Value {
        r.skipSpace();
        const c = r.peek() orelse return error.EndOfText;
        switch (c) {
            '{' => return r.parseObject(),
            '[' => return r.parseList(),
            '"' => return .{ .text = try r.parseText() },
            else => {},
        }
        const rest = r.text[r.at..];
        if (std.mem.startsWith(u8, rest, "true")) {
            r.at += 4;
            return .{ .truth = true };
        }
        if (std.mem.startsWith(u8, rest, "false")) {
            r.at += 5;
            return .{ .truth = false };
        }
        if (std.mem.startsWith(u8, rest, "null")) {
            r.at += 4;
            return .nothing;
        }
        const negative = c == '-';
        if (negative) r.at += 1;
        const start = r.at;
        var number: i64 = 0;
        while (r.peek()) |digit| {
            if (digit < '0' or digit > '9') break;
            number = number * 10 + (digit - '0');
            r.at += 1;
        }
        if (r.at == start) return error.NotAValue;
        if (r.peek()) |next| {
            if (next == '.' or next == 'e' or next == 'E') return error.NotWhole;
        }
        return .{ .number = if (negative) -number else number };
    }
};

fn writeText(gpa: Allocator, out: *std.ArrayList(u8), text: []const u8) !void {
    const hex = "0123456789abcdef";
    try out.append(gpa, '"');
    var start: usize = 0;
    for (text, 0..) |c, i| {
        if (c != '"' and c != '\\' and c >= 0x20) continue;
        try out.appendSlice(gpa, text[start..i]);
        start = i + 1;
        switch (c) {
            '"' => try out.appendSlice(gpa, "\\\""),
            '\\' => try out.appendSlice(gpa, "\\\\"),
            '\n' => try out.appendSlice(gpa, "\\n"),
            '\r' => try out.appendSlice(gpa, "\\r"),
            '\t' => try out.appendSlice(gpa, "\\t"),
            8 => try out.appendSlice(gpa, "\\b"),
            12 => try out.appendSlice(gpa, "\\f"),
            else => {
                try out.appendSlice(gpa, "\\u00");
                try out.append(gpa, hex[c >> 4]);
                try out.append(gpa, hex[c & 15]);
            },
        }
    }
    try out.appendSlice(gpa, text[start..]);
    try out.append(gpa, '"');
}

fn writeValue(gpa: Allocator, out: *std.ArrayList(u8), v: *const Value) Allocator.Error!void {
    switch (v.*) {
        .nothing => try out.appendSlice(gpa, "null"),
        .truth => |truth| try out.appendSlice(gpa, if (truth) "true" else "false"),
        .number => |number| {
            var digits: [24]u8 = undefined;
            const written = std.fmt.bufPrint(&digits, "{d}", .{number}) catch unreachable;
            try out.appendSlice(gpa, written);
        },
        .text => |text| try writeText(gpa, out, text),
        .list => |items| {
            try out.append(gpa, '[');
            for (items.items, 0..) |*item, i| {
                if (i > 0) try out.append(gpa, ',');
                try writeValue(gpa, out, item);
            }
            try out.append(gpa, ']');
        },
        .object => |members| {
            try out.append(gpa, '{');
            for (members.items, 0..) |*member, i| {
                if (i > 0) try out.append(gpa, ',');
                try writeText(gpa, out, member.key);
                try out.append(gpa, ':');
                try writeValue(gpa, out, &member.value);
            }
            try out.append(gpa, '}');
        },
    }
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    if (args.len < 2) return error.MissingFile;
    const file = try std.Io.Dir.cwd().readFileAlloc(init.io, args[1], gpa, .unlimited);
    var r: Reader = .{ .text = file, .gpa = gpa };
    var root = r.parseValue() catch |err| {
        std.debug.print("json: {s} at byte {d}\n", .{ @errorName(err), r.at });
        std.process.exit(1);
    };
    defer root.deinit(gpa);
    r.skipSpace();
    if (r.at != file.len) {
        std.debug.print("json: more after the value at byte {d}\n", .{r.at});
        std.process.exit(1);
    }
    gpa.free(file);
    var out: std.ArrayList(u8) = .empty;
    defer out.deinit(gpa);
    try writeValue(gpa, &out, &root);
    try out.append(gpa, '\n');
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &.{});
    try stdout.interface.writeAll(out.items);
    try stdout.interface.flush();
}
