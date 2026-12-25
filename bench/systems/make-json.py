#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
# SPDX-License-Identifier: FSL-1.1-ALv2
"""make-json.py RECORDS OUT: the input of the `json` program, the same bytes on every machine.

One object with a list of RECORDS records (about 257 bytes each: 195,000 make 50 MB), written the one way
every side writes it back: no spaces, keys in the order given, text as UTF-8 with only `"`, `\\` and the
characters below U+0020 escaped (`\\n`, `\\r`, `\\t`, `\\b`, `\\f`, else `\\u00XX` in lower case). So a side's
output is right exactly when it is this file, byte for byte.

Every number is whole: the five languages write a fraction in five ways, and the check is on bytes.
The values come from a generator of this file's own, so Python's `random` is not part of the result.
"""
import sys

FIRST = ["Ada", "Björn", "Chen", "Dara", "Émile", "Fatima", "Goro", "Hana", "Iñaki", "Jun", "Kofi", "Lena"]
LAST = ["Okafor", "Müller", "Tanaka", "Silva", "Nowak", "Haddad", "Larsen", "O'Brien", "Petrov", "Zhou"]
CITY = ["Adelaide", "Zürich", "大阪", "São Paulo", "Kraków", "Tromsø", "Accra", "Québec", "Hà Nội", "Lima"]
TAGS = ["new", "trial", "paid", "staff", "beta", "vip", "late", "export", "eu", "apac", "retry", "hold"]
WORDS = ["called", "about", "the", "invoice", "said \"no\"", "path C:\\temp", "line\none", "tab\there",
         "twice", "refund", "asked", "for", "naïve", "résumé", "ok", "\u0001 start", "bell \u0007", "–", "✓"]

ESCAPES = {'"': '\\"', "\\": "\\\\", "\n": "\\n", "\r": "\\r", "\t": "\\t", "\b": "\\b", "\f": "\\f"}


class Draw:
    """A linear congruential generator: the same numbers wherever this runs."""

    def __init__(self, seed):
        self.state = seed

    def step(self):
        self.state = (self.state * 1103515245 + 12345) % 2147483648
        return self.state // 65536

    def below(self, n):
        if n <= 32768:
            return self.step() % n
        return (self.step() * 32768 + self.step()) % n


def text(s):
    out = ['"']
    for ch in s:
        if ch in ESCAPES:
            out.append(ESCAPES[ch])
        elif ord(ch) < 0x20:
            out.append("\\u%04x" % ord(ch))
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


def record(i, draw):
    first = FIRST[draw.below(len(FIRST))]
    last = LAST[draw.below(len(LAST))]
    tags = [TAGS[draw.below(len(TAGS))] for _ in range(draw.below(5))]
    words = [WORDS[draw.below(len(WORDS))] for _ in range(draw.below(9))]
    notes = text(" ".join(words)) if words else "null"
    balance = draw.below(2000001) - 1000000
    return "".join([
        '{"id":', str(i),
        ',"name":', text(first + " " + last),
        ',"email":', text("%s.%s%d@example.org" % (first.lower(), last.lower(), draw.below(1000))),
        ',"active":', "true" if draw.below(3) else "false",
        ',"balance":', str(balance),
        ',"tags":[', ",".join(text(t) for t in tags), "]",
        ',"address":{"street":', text("%d %s St" % (1 + draw.below(999), LAST[draw.below(len(LAST))])),
        ',"city":', text(CITY[draw.below(len(CITY))]),
        ',"zip":', text("%05d" % draw.below(100000)),
        ',"geo":[', str(draw.below(180001) - 90000), ",", str(draw.below(360001) - 180000), "]}",
        ',"notes":', notes,
        "}",
    ])


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    count = int(sys.argv[1])
    draw = Draw(42)
    with open(sys.argv[2], "w", encoding="utf-8", newline="") as out:
        out.write('{"generated":"systems-json","count":%d,"records":[' % count)
        for i in range(count):
            if i:
                out.write(",")
            out.write(record(i, draw))
        out.write("]}\n")


if __name__ == "__main__":
    main()
