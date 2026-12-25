// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// json FILE: read a JSON file into a tree and write the tree back, with no spaces. The parser and the writer
// are this program's own. An object keeps its members in the order read. Numbers are whole (the input has no
// fractions; one is an error here).
#include <cstdint>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <iterator>
#include <string>
#include <string_view>
#include <utility>
#include <variant>
#include <vector>

struct Value;
using List = std::vector<Value>;
using Object = std::vector<std::pair<std::string, Value>>;

struct Value {
    std::variant<std::nullptr_t, bool, std::int64_t, std::string, List, Object> data;
};

struct Reader {
    std::string_view text;
    std::size_t at = 0;
};

[[noreturn]] static void fail(std::string_view what, std::size_t at) {
    std::cerr << "json: " << what << " at byte " << at << "\n";
    std::exit(1);
}

static void skip_space(Reader &r) {
    while (r.at < r.text.size()) {
        char c = r.text[r.at];
        if (c != ' ' && c != '\n' && c != '\t' && c != '\r') break;
        r.at++;
    }
}

static unsigned hex4(Reader &r) {
    unsigned code = 0;
    for (int i = 0; i < 4; i++) {
        if (r.at >= r.text.size()) fail("the text ends inside an escape", r.at);
        char c = r.text[r.at++];
        unsigned digit = 0;
        if (c >= '0' && c <= '9') digit = static_cast<unsigned>(c - '0');
        else if (c >= 'a' && c <= 'f') digit = static_cast<unsigned>(c - 'a' + 10);
        else if (c >= 'A' && c <= 'F') digit = static_cast<unsigned>(c - 'A' + 10);
        else fail("not a hex digit", r.at - 1);
        code = code * 16 + digit;
    }
    return code;
}

static void push_utf8(std::string &out, unsigned code) {
    if (code < 0x80) {
        out.push_back(static_cast<char>(code));
    } else if (code < 0x800) {
        out.push_back(static_cast<char>(0xC0 | (code >> 6)));
        out.push_back(static_cast<char>(0x80 | (code & 0x3F)));
    } else if (code < 0x10000) {
        out.push_back(static_cast<char>(0xE0 | (code >> 12)));
        out.push_back(static_cast<char>(0x80 | ((code >> 6) & 0x3F)));
        out.push_back(static_cast<char>(0x80 | (code & 0x3F)));
    } else {
        out.push_back(static_cast<char>(0xF0 | (code >> 18)));
        out.push_back(static_cast<char>(0x80 | ((code >> 12) & 0x3F)));
        out.push_back(static_cast<char>(0x80 | ((code >> 6) & 0x3F)));
        out.push_back(static_cast<char>(0x80 | (code & 0x3F)));
    }
}

static std::string parse_text(Reader &r) {
    std::string out;
    r.at++;
    for (;;) {
        std::size_t start = r.at;
        while (r.at < r.text.size() && r.text[r.at] != '"' && r.text[r.at] != '\\') r.at++;
        if (r.at >= r.text.size()) fail("the text ends inside a string", r.at);
        out.append(r.text.substr(start, r.at - start));
        if (r.text[r.at++] == '"') return out;
        if (r.at >= r.text.size()) fail("the text ends inside an escape", r.at);
        char c = r.text[r.at++];
        switch (c) {
        case 'n': out.push_back('\n'); break;
        case 't': out.push_back('\t'); break;
        case 'r': out.push_back('\r'); break;
        case 'b': out.push_back('\b'); break;
        case 'f': out.push_back('\f'); break;
        case 'u': {
            unsigned code = hex4(r);
            if (code >= 0xD800 && code < 0xDC00 && r.text.substr(r.at, 2) == "\\u") {
                r.at += 2;
                unsigned low = hex4(r);
                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
            }
            push_utf8(out, code);
            break;
        }
        case '"':
        case '\\':
        case '/': out.push_back(c); break;
        default: fail("an escape JSON does not have", r.at - 1);
        }
    }
}

static Value parse_value(Reader &r);

static Value parse_list(Reader &r) {
    List items;
    r.at++;
    skip_space(r);
    if (r.at < r.text.size() && r.text[r.at] == ']') {
        r.at++;
        return {std::move(items)};
    }
    for (;;) {
        items.push_back(parse_value(r));
        skip_space(r);
        if (r.at >= r.text.size()) fail("the text ends inside a list", r.at);
        char c = r.text[r.at++];
        if (c == ']') return {std::move(items)};
        if (c != ',') fail("expected `,` or `]`", r.at - 1);
    }
}

static Value parse_object(Reader &r) {
    Object members;
    r.at++;
    skip_space(r);
    if (r.at < r.text.size() && r.text[r.at] == '}') {
        r.at++;
        return {std::move(members)};
    }
    for (;;) {
        skip_space(r);
        if (r.at >= r.text.size() || r.text[r.at] != '"') fail("expected a key", r.at);
        std::string key = parse_text(r);
        skip_space(r);
        if (r.at >= r.text.size() || r.text[r.at] != ':') fail("expected `:`", r.at);
        r.at++;
        members.emplace_back(std::move(key), parse_value(r));
        skip_space(r);
        if (r.at >= r.text.size()) fail("the text ends inside an object", r.at);
        char c = r.text[r.at++];
        if (c == '}') return {std::move(members)};
        if (c != ',') fail("expected `,` or `}`", r.at - 1);
    }
}

static Value parse_value(Reader &r) {
    skip_space(r);
    if (r.at >= r.text.size()) fail("the text ends where a value should be", r.at);
    char c = r.text[r.at];
    if (c == '{') return parse_object(r);
    if (c == '[') return parse_list(r);
    if (c == '"') return {parse_text(r)};
    std::string_view rest = r.text.substr(r.at);
    if (rest.substr(0, 4) == "true") {
        r.at += 4;
        return {true};
    }
    if (rest.substr(0, 5) == "false") {
        r.at += 5;
        return {false};
    }
    if (rest.substr(0, 4) == "null") {
        r.at += 4;
        return {nullptr};
    }
    bool negative = false;
    if (c == '-') {
        negative = true;
        r.at++;
    }
    std::size_t start = r.at;
    std::int64_t number = 0;
    while (r.at < r.text.size() && r.text[r.at] >= '0' && r.text[r.at] <= '9') {
        number = number * 10 + (r.text[r.at] - '0');
        r.at++;
    }
    if (r.at == start) fail("not a value", r.at);
    if (r.at < r.text.size() && (r.text[r.at] == '.' || r.text[r.at] == 'e' || r.text[r.at] == 'E')) {
        fail("a number that is not whole", r.at);
    }
    return {negative ? -number : number};
}

static void write_text(std::string &out, std::string_view text) {
    static constexpr std::string_view HEX = "0123456789abcdef";
    out.push_back('"');
    std::size_t start = 0;
    for (std::size_t i = 0; i < text.size(); i++) {
        auto c = static_cast<unsigned char>(text[i]);
        if (c != '"' && c != '\\' && c >= 0x20) continue;
        out.append(text.substr(start, i - start));
        start = i + 1;
        switch (c) {
        case '"': out.append("\\\""); break;
        case '\\': out.append("\\\\"); break;
        case '\n': out.append("\\n"); break;
        case '\r': out.append("\\r"); break;
        case '\t': out.append("\\t"); break;
        case '\b': out.append("\\b"); break;
        case '\f': out.append("\\f"); break;
        default:
            out.append("\\u00");
            out.push_back(HEX[c >> 4]);
            out.push_back(HEX[c & 15]);
        }
    }
    out.append(text.substr(start));
    out.push_back('"');
}

static void write_value(std::string &out, const Value &v) {
    if (std::holds_alternative<std::nullptr_t>(v.data)) {
        out.append("null");
    } else if (const bool *truth = std::get_if<bool>(&v.data)) {
        out.append(*truth ? "true" : "false");
    } else if (const std::int64_t *number = std::get_if<std::int64_t>(&v.data)) {
        out.append(std::to_string(*number));
    } else if (const std::string *text = std::get_if<std::string>(&v.data)) {
        write_text(out, *text);
    } else if (const List *items = std::get_if<List>(&v.data)) {
        out.push_back('[');
        for (std::size_t i = 0; i < items->size(); i++) {
            if (i) out.push_back(',');
            write_value(out, (*items)[i]);
        }
        out.push_back(']');
    } else if (const Object *members = std::get_if<Object>(&v.data)) {
        out.push_back('{');
        for (std::size_t i = 0; i < members->size(); i++) {
            if (i) out.push_back(',');
            write_text(out, (*members)[i].first);
            out.push_back(':');
            write_value(out, (*members)[i].second);
        }
        out.push_back('}');
    }
}

int main(int argc, char **argv) {
    if (argc < 2) return 1;
    std::ifstream in(argv[1], std::ios::binary);
    if (!in) return 1;
    std::string file((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
    Reader r{file};
    Value root = parse_value(r);
    skip_space(r);
    if (r.at != r.text.size()) fail("more after the value", r.at);
    std::string out;
    write_value(out, root);
    out.push_back('\n');
    std::cout.write(out.data(), static_cast<std::streamsize>(out.size()));
    return 0;
}
