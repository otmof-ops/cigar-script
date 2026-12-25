// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// json FILE: read a JSON file into a tree and write the tree back, with no spaces. The parser and the writer
// are this program's own. An object keeps its members in the order read. Numbers are whole (the input has no
// fractions; one is an error here).
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef enum { J_NULL, J_BOOL, J_INT, J_TEXT, J_LIST, J_OBJECT } Kind;

typedef struct {
    char *data;
    size_t len, capacity;
} Text;

typedef struct Value Value;
typedef struct Member Member;

struct Value {
    Kind kind;
    union {
        int truth;
        int64_t number;
        Text text;
        struct {
            Value *items;
            size_t len, capacity;
        } list;
        struct {
            Member *members;
            size_t len, capacity;
        } object;
    } as;
};

struct Member {
    Text key;
    Value value;
};

typedef struct {
    const char *text;
    size_t at, len;
} Reader;

static void fail(const char *what, size_t at) {
    fprintf(stderr, "json: %s at byte %zu\n", what, at);
    exit(1);
}

static void text_reserve(Text *t, size_t more) {
    if (t->len + more > t->capacity) {
        size_t capacity = t->capacity ? t->capacity : 16;
        while (t->len + more > capacity) capacity *= 2;
        t->data = realloc(t->data, capacity);
        if (!t->data) exit(1);
        t->capacity = capacity;
    }
}

static void text_push(Text *t, const char *bytes, size_t len) {
    text_reserve(t, len);
    memcpy(t->data + t->len, bytes, len);
    t->len += len;
}

static void text_push_char(Text *t, char c) {
    text_reserve(t, 1);
    t->data[t->len++] = c;
}

static void skip_space(Reader *r) {
    while (r->at < r->len) {
        char c = r->text[r->at];
        if (c != ' ' && c != '\n' && c != '\t' && c != '\r') break;
        r->at++;
    }
}

static int hex_digit(Reader *r) {
    if (r->at >= r->len) fail("the text ends inside an escape", r->at);
    char c = r->text[r->at++];
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    fail("not a hex digit", r->at - 1);
    return 0;
}

static unsigned hex4(Reader *r) {
    unsigned code = 0;
    for (int i = 0; i < 4; i++) code = code * 16 + (unsigned)hex_digit(r);
    return code;
}

static void push_utf8(Text *t, unsigned code) {
    if (code < 0x80) {
        text_push_char(t, (char)code);
    } else if (code < 0x800) {
        text_push_char(t, (char)(0xC0 | (code >> 6)));
        text_push_char(t, (char)(0x80 | (code & 0x3F)));
    } else if (code < 0x10000) {
        text_push_char(t, (char)(0xE0 | (code >> 12)));
        text_push_char(t, (char)(0x80 | ((code >> 6) & 0x3F)));
        text_push_char(t, (char)(0x80 | (code & 0x3F)));
    } else {
        text_push_char(t, (char)(0xF0 | (code >> 18)));
        text_push_char(t, (char)(0x80 | ((code >> 12) & 0x3F)));
        text_push_char(t, (char)(0x80 | ((code >> 6) & 0x3F)));
        text_push_char(t, (char)(0x80 | (code & 0x3F)));
    }
}

static Text parse_text(Reader *r) {
    Text out = {0};
    r->at++;
    for (;;) {
        size_t start = r->at;
        while (r->at < r->len && r->text[r->at] != '"' && r->text[r->at] != '\\') r->at++;
        if (r->at >= r->len) fail("the text ends inside a string", r->at);
        text_push(&out, r->text + start, r->at - start);
        if (r->text[r->at++] == '"') return out;
        if (r->at >= r->len) fail("the text ends inside an escape", r->at);
        char c = r->text[r->at++];
        switch (c) {
        case 'n': text_push_char(&out, '\n'); break;
        case 't': text_push_char(&out, '\t'); break;
        case 'r': text_push_char(&out, '\r'); break;
        case 'b': text_push_char(&out, '\b'); break;
        case 'f': text_push_char(&out, '\f'); break;
        case 'u': {
            unsigned code = hex4(r);
            if (code >= 0xD800 && code < 0xDC00 && r->at + 1 < r->len && r->text[r->at] == '\\' &&
                r->text[r->at + 1] == 'u') {
                r->at += 2;
                unsigned low = hex4(r);
                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
            }
            push_utf8(&out, code);
            break;
        }
        case '"':
        case '\\':
        case '/': text_push_char(&out, c); break;
        default: fail("an escape JSON does not have", r->at - 1);
        }
    }
}

static Value parse_value(Reader *r);

static Value parse_list(Reader *r) {
    Value v = {.kind = J_LIST};
    r->at++;
    skip_space(r);
    if (r->at < r->len && r->text[r->at] == ']') {
        r->at++;
        return v;
    }
    for (;;) {
        if (v.as.list.len == v.as.list.capacity) {
            v.as.list.capacity = v.as.list.capacity ? v.as.list.capacity * 2 : 4;
            v.as.list.items = realloc(v.as.list.items, v.as.list.capacity * sizeof(Value));
            if (!v.as.list.items) exit(1);
        }
        v.as.list.items[v.as.list.len++] = parse_value(r);
        skip_space(r);
        if (r->at >= r->len) fail("the text ends inside a list", r->at);
        char c = r->text[r->at++];
        if (c == ']') return v;
        if (c != ',') fail("expected `,` or `]`", r->at - 1);
    }
}

static Value parse_object(Reader *r) {
    Value v = {.kind = J_OBJECT};
    r->at++;
    skip_space(r);
    if (r->at < r->len && r->text[r->at] == '}') {
        r->at++;
        return v;
    }
    for (;;) {
        skip_space(r);
        if (r->at >= r->len || r->text[r->at] != '"') fail("expected a key", r->at);
        if (v.as.object.len == v.as.object.capacity) {
            v.as.object.capacity = v.as.object.capacity ? v.as.object.capacity * 2 : 4;
            v.as.object.members = realloc(v.as.object.members, v.as.object.capacity * sizeof(Member));
            if (!v.as.object.members) exit(1);
        }
        Member *m = &v.as.object.members[v.as.object.len];
        m->key = parse_text(r);
        skip_space(r);
        if (r->at >= r->len || r->text[r->at] != ':') fail("expected `:`", r->at);
        r->at++;
        m->value = parse_value(r);
        v.as.object.len++;
        skip_space(r);
        if (r->at >= r->len) fail("the text ends inside an object", r->at);
        char c = r->text[r->at++];
        if (c == '}') return v;
        if (c != ',') fail("expected `,` or `}`", r->at - 1);
    }
}

static Value parse_value(Reader *r) {
    Value v = {.kind = J_NULL};
    skip_space(r);
    if (r->at >= r->len) fail("the text ends where a value should be", r->at);
    char c = r->text[r->at];
    if (c == '{') return parse_object(r);
    if (c == '[') return parse_list(r);
    if (c == '"') {
        v.kind = J_TEXT;
        v.as.text = parse_text(r);
        return v;
    }
    if (r->len - r->at >= 4 && memcmp(r->text + r->at, "true", 4) == 0) {
        r->at += 4;
        v.kind = J_BOOL;
        v.as.truth = 1;
        return v;
    }
    if (r->len - r->at >= 5 && memcmp(r->text + r->at, "false", 5) == 0) {
        r->at += 5;
        v.kind = J_BOOL;
        v.as.truth = 0;
        return v;
    }
    if (r->len - r->at >= 4 && memcmp(r->text + r->at, "null", 4) == 0) {
        r->at += 4;
        return v;
    }
    int negative = 0;
    if (c == '-') {
        negative = 1;
        r->at++;
    }
    size_t start = r->at;
    int64_t number = 0;
    while (r->at < r->len && r->text[r->at] >= '0' && r->text[r->at] <= '9') {
        number = number * 10 + (r->text[r->at] - '0');
        r->at++;
    }
    if (r->at == start) fail("not a value", r->at);
    if (r->at < r->len && (r->text[r->at] == '.' || r->text[r->at] == 'e' || r->text[r->at] == 'E')) {
        fail("a number that is not whole", r->at);
    }
    v.kind = J_INT;
    v.as.number = negative ? -number : number;
    return v;
}

static void write_text(Text *out, const Text *t) {
    static const char HEX[] = "0123456789abcdef";
    text_push_char(out, '"');
    size_t start = 0;
    for (size_t i = 0; i < t->len; i++) {
        unsigned char c = (unsigned char)t->data[i];
        if (c != '"' && c != '\\' && c >= 0x20) continue;
        text_push(out, t->data + start, i - start);
        start = i + 1;
        switch (c) {
        case '"': text_push(out, "\\\"", 2); break;
        case '\\': text_push(out, "\\\\", 2); break;
        case '\n': text_push(out, "\\n", 2); break;
        case '\r': text_push(out, "\\r", 2); break;
        case '\t': text_push(out, "\\t", 2); break;
        case '\b': text_push(out, "\\b", 2); break;
        case '\f': text_push(out, "\\f", 2); break;
        default:
            text_push(out, "\\u00", 4);
            text_push_char(out, HEX[c >> 4]);
            text_push_char(out, HEX[c & 15]);
        }
    }
    text_push(out, t->data + start, t->len - start);
    text_push_char(out, '"');
}

static void write_value(Text *out, const Value *v) {
    char digits[24];
    switch (v->kind) {
    case J_NULL: text_push(out, "null", 4); break;
    case J_BOOL:
        if (v->as.truth) text_push(out, "true", 4);
        else text_push(out, "false", 5);
        break;
    case J_INT: text_push(out, digits, (size_t)snprintf(digits, sizeof digits, "%lld", (long long)v->as.number)); break;
    case J_TEXT: write_text(out, &v->as.text); break;
    case J_LIST:
        text_push_char(out, '[');
        for (size_t i = 0; i < v->as.list.len; i++) {
            if (i) text_push_char(out, ',');
            write_value(out, &v->as.list.items[i]);
        }
        text_push_char(out, ']');
        break;
    case J_OBJECT:
        text_push_char(out, '{');
        for (size_t i = 0; i < v->as.object.len; i++) {
            if (i) text_push_char(out, ',');
            write_text(out, &v->as.object.members[i].key);
            text_push_char(out, ':');
            write_value(out, &v->as.object.members[i].value);
        }
        text_push_char(out, '}');
        break;
    }
}

static void drop(Value *v) {
    if (v->kind == J_TEXT) {
        free(v->as.text.data);
    } else if (v->kind == J_LIST) {
        for (size_t i = 0; i < v->as.list.len; i++) drop(&v->as.list.items[i]);
        free(v->as.list.items);
    } else if (v->kind == J_OBJECT) {
        for (size_t i = 0; i < v->as.object.len; i++) {
            free(v->as.object.members[i].key.data);
            drop(&v->as.object.members[i].value);
        }
        free(v->as.object.members);
    }
}

int main(int argc, char **argv) {
    if (argc < 2) return 1;
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 1;
    fseek(f, 0, SEEK_END);
    long size = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *file = malloc((size_t)size + 1);
    if (!file || fread(file, 1, (size_t)size, f) != (size_t)size) return 1;
    fclose(f);
    Reader r = {file, 0, (size_t)size};
    Value root = parse_value(&r);
    skip_space(&r);
    if (r.at != r.len) fail("more after the value", r.at);
    free(file);
    Text out = {0};
    write_value(&out, &root);
    text_push_char(&out, '\n');
    fwrite(out.data, 1, out.len, stdout);
    free(out.data);
    drop(&root);
    return 0;
}
