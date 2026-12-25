#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
# SPDX-License-Identifier: FSL-1.1-ALv2
"""untype.py TYPED.cigar OUT.cigar: the same program with its written types taken off.

The `cig-untyped` side of the systems set is made by this from the typed program at every build, so the two
cannot drift apart: what differs between them is the written types and nothing else.

What is taken off:
- the type of a `stick` or a `roll` (`roll sum: Float = 0.0` becomes `roll sum = 0.0`);
- the type and the mode of every parameter of a `pull` (`borrow u: List<Float>` becomes `u`) and its result
  (`-> Float`);
- `strength full` becomes `strength medium`: a parameter with no type is an error at full (W1230) and a
  warning at medium, and `owned` and `borrow` are full's words.

What stays, because the program would mean something else or could not be written without it:
- `record` and `enum` declarations, with their field types;
- an annotation that names `Map<K, V>` or `Set<T>`: a map with keys that are not text exists only through
  its written type.

It reads the shapes the programs of this set use (a declaration on one line, a `pull` signature on one line)
and stops with a message on anything else, so a program it cannot read is never measured as untyped.
"""
import re
import sys

DECLARATION = re.compile(r"^(\s*(?:stick|roll)\s+(?:r#)?[A-Za-z_]\w*)\s*:\s*([^=]+?)\s*=(?!=)")
PULL = re.compile(r"^(\s*(?:pub\s+)?pull\s+[A-Za-z_]\w*)\s*\(")
MEANING = re.compile(r"\b(?:Map\s*<[^<>]*,|Set\s*<)")


def split_params(text):
    """The parameters of a signature, split at the commas outside `<>` and `()`."""
    parts, depth, start = [], 0, 0
    for i, ch in enumerate(text):
        if ch in "<(":
            depth += 1
        elif ch in ">)":
            depth -= 1
        elif ch == "," and depth == 0:
            parts.append(text[start:i])
            start = i + 1
    parts.append(text[start:])
    return [p.strip() for p in parts if p.strip()]


def untype_pull(line, number):
    head = PULL.match(line)
    open_at = head.end() - 1
    depth = 0
    close_at = None
    for i in range(open_at, len(line)):
        if line[i] == "(":
            depth += 1
        elif line[i] == ")":
            depth -= 1
            if depth == 0:
                close_at = i
                break
    if close_at is None:
        raise SystemExit("untype.py: line %d: a `pull` signature that does not close on its line" % number)
    names = []
    for param in split_params(line[open_at + 1:close_at]):
        param = re.sub(r"^(?:owned|borrow)\s+", "", param)
        name, colon, written = param.partition(":")
        if colon and MEANING.search(written):
            raise SystemExit("untype.py: line %d: a parameter whose type gives it its meaning (%s)" % (number, param))
        names.append(name.strip())
    rest = line[close_at + 1:]
    body = rest.find("{")
    if body < 0:
        raise SystemExit("untype.py: line %d: a `pull` whose body does not open on its line" % number)
    between = rest[:body].strip()
    if between and not between.startswith("->"):
        raise SystemExit("untype.py: line %d: a signature this script does not read (%s)" % (number, between))
    return "%s(%s) %s" % (head.group(1), ", ".join(names), rest[body:])


def untype(text):
    out = []
    declared = False
    for number, line in enumerate(text.split("\n"), 1):
        if line.strip() == "strength full" and not declared:
            out.append(line.replace("strength full", "strength medium"))
            declared = True
            continue
        if PULL.match(line):
            out.append(untype_pull(line, number))
            continue
        found = DECLARATION.match(line)
        if found and not MEANING.search(found.group(2)):
            line = found.group(1) + " =" + line[found.end():]
        out.append(line)
    if not declared:
        raise SystemExit("untype.py: the program does not declare `strength full`")
    return "\n".join(out)


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    with open(sys.argv[1], encoding="utf-8") as f:
        text = f.read()
    with open(sys.argv[2], "w", encoding="utf-8", newline="") as f:
        f.write(untype(text))


if __name__ == "__main__":
    main()
