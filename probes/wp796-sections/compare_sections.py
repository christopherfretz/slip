#!/usr/bin/env python3
"""Compare what one unit's object holds before and after a namespace move.

compare_sections.py --from clang --to llvm [--had <symbols>] <before.o> <after.o> [<before.o> <after.o> ...]

Compile both sides with the unit's own command plus `-ffunction-sections
-fdata-sections` and `-ffile-prefix-map=<tree>=/T`, `<tree>` being that side's
own tree. Every section that the program loads is compared: code, constants,
strings, tables and their relocations, but not the unwind tables.

A symbol may differ in one way only: `from::` before, `to::` after, at the
same place of its demangled name. Beside that:
- one symbol before stands for one symbol after, over all pairs of files;
- a changed symbol is not one that the sources had before (`--had`, a file
  with one mangled name per line: `nm` of all objects and libraries of the
  sources). Such a symbol means another function: a call that went from
  `from::f(int)` to the `to::f(int)` that was there already.
Prints one line per pair, and what differs. The exit code is 1 if any does.
"""
import argparse, re, subprocess, sys

ap = argparse.ArgumentParser()
ap.add_argument("--from", dest="old", required=True)
ap.add_argument("--to", dest="new", required=True)
ap.add_argument("--had", help="mangled names that the sources had before, one per line")
ap.add_argument("objects", nargs="+")
a = ap.parse_args()
if len(a.objects) % 2:
    sys.exit("give pairs: before after")
MANGLED = re.compile(r"_Z[A-Za-z0-9_$]+")
PLACE = re.compile(rf"(?<![\w:])({re.escape(a.old)}|{re.escape(a.new)})::")
had = set(open(a.had).read().split()) if a.had else None


def tool(*args, text=None):
    p = subprocess.run(args, input=text, capture_output=True, text=True, errors="surrogateescape")
    if p.returncode:
        sys.exit(f"{' '.join(args)}: {p.stderr.strip()}")
    return p.stdout


names = {}  # mangled: (name with every place marked, the namespaces at the places)


def learn(text):
    new = sorted(set(MANGLED.findall(text)) - names.keys())
    out = tool("c++filt", text="\n".join(new) + "\n").split("\n") if new else []
    for m, d in zip(new, out):
        names[m] = (PLACE.sub("@::", d), tuple(PLACE.findall(d)))


def marked(text):
    text = MANGLED.sub(lambda m: names[m.group()][0], text)
    return re.sub(r"\b(__\w+__|C)\.\d+(\.\d+)?", r"\1.N", text)  # a compiler's counter


def sections(path):
    """{marked section name: [its text]}, the text with raw symbols."""
    heads = re.findall(r"^\s*\d+ (\S+)\s+([0-9a-f]+) .*?2\*\*\d+\s+(.*)$", tool("objdump", "-hw", path), re.M)
    raw = []
    code = split(tool("objdump", "-dr", "--no-show-raw-insn", path), r"^Disassembly of section (.*):$")
    data = split(tool("objdump", "-s", path), r"^Contents of section (.*):$")
    relocs = split(tool("objdump", "-r", path), r"^RELOCATION RECORDS FOR \[(.*)\]:$")
    seen = {}
    for name, size, flags in heads:
        if "ALLOC" not in flags or name.startswith((".eh_frame", ".note")) or not int(size, 16):
            continue
        k = seen[name] = seen.get(name, -1) + 1
        pick = lambda of: of[name][k] if k < len(of.get(name, [])) else ""
        if "CODE" in flags:
            body = re.sub(r"^\s*[0-9a-f]+:?\s+", "", pick(code), flags=re.M)
        elif "CONTENTS" in flags:
            body = pick(data) + "\n" + pick(relocs)
        else:
            body = f"{size} bytes of zeros"
        raw.append((name, body))
    learn("\n".join(n + "\n" + b for n, b in raw))
    out = {}
    for name, body in raw:
        out.setdefault(marked(name), []).append(body.strip())
    return out


def split(text, head):
    parts, out = re.split(head, text, flags=re.M)[1:], {}
    for name, body in zip(parts[::2], parts[1::2]):
        out.setdefault(name, []).append(body)
    return out


def bound(path):
    text = tool("nm", "-P", path)
    learn(text)
    return {l.split()[0]: l.split()[1] for l in text.splitlines() if len(l.split()) > 1}


forward, backward, bad = {}, {}, 0
for before, after in zip(a.objects[::2], a.objects[1::2]):
    pre, post, wrong, moved = sections(before), sections(after), [], 0
    kinds = bound(before), bound(after)
    for s in sorted(pre.keys() | post.keys()):
        # Several sections can share a marked name: constructor kinds, cold parts.
        x, y = (sorted(side.get(s, []), key=marked) for side in (pre, post))
        if len(x) != len(y):
            wrong.append(f"{s}: {len(x)} before, {len(y)} after")
            continue
        for p, q in zip(x, y):
            if marked(p) != marked(q):
                lines = zip(marked(p).split("\n"), marked(q).split("\n"))
                first = next(((l, r) for l, r in lines if l != r), ("", "(length)"))
                wrong.append(f"{s}: {first[0].strip()[:150]} | {first[1].strip()[:150]}")
                continue
            for m, n in zip(MANGLED.findall(p), MANGLED.findall(q)):
                if any((u, v) == (a.new, a.old) for u, v in zip(names[m][1], names[n][1])):
                    wrong.append(f"{s}: moved back: {m} | {n}")
                was = forward.setdefault(m, n), backward.setdefault(n, m)
                if was != (n, m):
                    wrong.append(f"{s}: not one to one: {m} | {n}, was {was[0]} | {was[1]}")
                if m != n:
                    moved += 1
                    if had is not None and n in had:
                        wrong.append(f"{s}: the sources had this symbol already: {m} | {n}")
                if kinds[0].get(m) != kinds[1].get(n):
                    wrong.append(f"{s}: another binding: {m} {kinds[0].get(m)} | {n} {kinds[1].get(n)}")
    wrong = sorted(set(wrong))
    bad += bool(wrong)
    print(f"{before}: {'DIFFERS' if wrong else 'equal'}, {sum(map(len, pre.values()))} sections, {moved} moved names in them")
    for w in wrong[:20]:
        print("   ", w)
    if len(wrong) > 20:
        print(f"    and {len(wrong) - 20} more")
if had is None:
    print("no --had: a call that went to a function the sources had already is not seen")
print(f"{len(a.objects) // 2} pair(s), {bad} differ")
sys.exit(bool(bad))
