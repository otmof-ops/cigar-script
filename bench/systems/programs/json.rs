// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// json FILE: read a JSON file into a tree and write the tree back, with no spaces. The parser and the writer
// are this program's own. An object keeps its members in the order read. Numbers are whole (the input has no
// fractions; one is an error here).

use std::io::Write;

enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Text(String),
    List(Vec<Value>),
    Object(Vec<(String, Value)>),
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

type Parsed<T> = Result<T, String>;

fn fail<T>(what: &str, at: usize) -> Parsed<T> {
    Err(format!("json: {what} at byte {at}"))
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while let Some(b' ' | b'\n' | b'\t' | b'\r') = self.peek() {
            self.at += 1;
        }
    }

    fn hex4(&mut self) -> Parsed<u32> {
        let mut code = 0;
        for _ in 0..4 {
            let Some(c) = self.peek() else {
                return fail("the text ends inside an escape", self.at);
            };
            let Some(digit) = (c as char).to_digit(16) else {
                return fail("not a hex digit", self.at);
            };
            code = code * 16 + digit;
            self.at += 1;
        }
        Ok(code)
    }

    fn parse_text(&mut self) -> Parsed<String> {
        let mut out: Vec<u8> = Vec::new();
        self.at += 1;
        loop {
            let start = self.at;
            while let Some(c) = self.peek() {
                if c == b'"' || c == b'\\' {
                    break;
                }
                self.at += 1;
            }
            let Some(stop) = self.peek() else {
                return fail("the text ends inside a string", self.at);
            };
            out.extend_from_slice(&self.text[start..self.at]);
            self.at += 1;
            if stop == b'"' {
                return String::from_utf8(out)
                    .or_else(|_| fail("a string that is not UTF-8", start));
            }
            let Some(c) = self.peek() else {
                return fail("the text ends inside an escape", self.at);
            };
            self.at += 1;
            match c {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'b' => out.push(8),
                b'f' => out.push(12),
                b'u' => {
                    let mut code = self.hex4()?;
                    if (0xD800..0xDC00).contains(&code) && self.text[self.at..].starts_with(b"\\u")
                    {
                        self.at += 2;
                        let low = self.hex4()?;
                        code = 0x10000 + ((code - 0xD800) << 10) + low.wrapping_sub(0xDC00);
                    }
                    let Some(letter) = char::from_u32(code) else {
                        return fail("an escape that is no character", self.at);
                    };
                    out.extend_from_slice(letter.encode_utf8(&mut [0; 4]).as_bytes());
                }
                b'"' | b'\\' | b'/' => out.push(c),
                _ => return fail("an escape JSON does not have", self.at - 1),
            }
        }
    }

    fn parse_list(&mut self) -> Parsed<Value> {
        let mut items = Vec::new();
        self.at += 1;
        self.skip_space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::List(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_space();
            let Some(c) = self.peek() else {
                return fail("the text ends inside a list", self.at);
            };
            self.at += 1;
            match c {
                b']' => return Ok(Value::List(items)),
                b',' => {}
                _ => return fail("expected `,` or `]`", self.at - 1),
            }
        }
    }

    fn parse_object(&mut self) -> Parsed<Value> {
        let mut members = Vec::new();
        self.at += 1;
        self.skip_space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_space();
            if self.peek() != Some(b'"') {
                return fail("expected a key", self.at);
            }
            let key = self.parse_text()?;
            self.skip_space();
            if self.peek() != Some(b':') {
                return fail("expected `:`", self.at);
            }
            self.at += 1;
            let value = self.parse_value()?;
            members.push((key, value));
            self.skip_space();
            let Some(c) = self.peek() else {
                return fail("the text ends inside an object", self.at);
            };
            self.at += 1;
            match c {
                b'}' => return Ok(Value::Object(members)),
                b',' => {}
                _ => return fail("expected `,` or `}`", self.at - 1),
            }
        }
    }

    fn parse_value(&mut self) -> Parsed<Value> {
        self.skip_space();
        let Some(c) = self.peek() else {
            return fail("the text ends where a value should be", self.at);
        };
        match c {
            b'{' => return self.parse_object(),
            b'[' => return self.parse_list(),
            b'"' => return Ok(Value::Text(self.parse_text()?)),
            _ => {}
        }
        let rest = &self.text[self.at..];
        if rest.starts_with(b"true") {
            self.at += 4;
            return Ok(Value::Bool(true));
        }
        if rest.starts_with(b"false") {
            self.at += 5;
            return Ok(Value::Bool(false));
        }
        if rest.starts_with(b"null") {
            self.at += 4;
            return Ok(Value::Null);
        }
        let negative = c == b'-';
        if negative {
            self.at += 1;
        }
        let start = self.at;
        let mut number: i64 = 0;
        while let Some(digit @ b'0'..=b'9') = self.peek() {
            number = number * 10 + i64::from(digit - b'0');
            self.at += 1;
        }
        if self.at == start {
            return fail("not a value", self.at);
        }
        if let Some(b'.' | b'e' | b'E') = self.peek() {
            return fail("a number that is not whole", self.at);
        }
        Ok(Value::Int(if negative { -number } else { number }))
    }
}

fn write_text(out: &mut Vec<u8>, text: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bytes = text.as_bytes();
    out.push(b'"');
    let mut start = 0;
    for (i, &c) in bytes.iter().enumerate() {
        if c != b'"' && c != b'\\' && c >= 0x20 {
            continue;
        }
        out.extend_from_slice(&bytes[start..i]);
        start = i + 1;
        match c {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            8 => out.extend_from_slice(b"\\b"),
            12 => out.extend_from_slice(b"\\f"),
            _ => {
                out.extend_from_slice(b"\\u00");
                out.push(HEX[usize::from(c >> 4)]);
                out.push(HEX[usize::from(c & 15)]);
            }
        }
    }
    out.extend_from_slice(&bytes[start..]);
    out.push(b'"');
}

fn write_value(out: &mut Vec<u8>, v: &Value) {
    match v {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Int(number) => out.extend_from_slice(number.to_string().as_bytes()),
        Value::Text(text) => write_text(out, text),
        Value::List(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write_value(out, item);
            }
            out.push(b']');
        }
        Value::Object(members) => {
            out.push(b'{');
            for (i, (key, value)) in members.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write_text(out, key);
                out.push(b':');
                write_value(out, value);
            }
            out.push(b'}');
        }
    }
}

fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).expect("json FILE");
    let file = std::fs::read(path)?;
    let mut r = Reader { text: &file, at: 0 };
    let root = match r.parse_value() {
        Ok(root) => root,
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1);
        }
    };
    r.skip_space();
    if r.at != file.len() {
        eprintln!("json: more after the value at byte {}", r.at);
        std::process::exit(1);
    }
    let mut out = Vec::new();
    write_value(&mut out, &root);
    out.push(b'\n');
    std::io::stdout().lock().write_all(&out)
}
