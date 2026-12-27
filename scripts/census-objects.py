#!/usr/bin/env python3
"""Count the object files in which a compiler starts a variable of a template.

`slip census start-up` counts the units that Slip's start-up rule would refuse.
This script asks the objects of an existing build what the compiler that made
them really starts (spec/landed/exec/WP-651.md). It runs no compiler and needs no
Slip.

  census-objects.py --objects-from <compile_commands.json> [-j N]
  census-objects.py --census <out> [--objects-from <compile_commands.json>] [-j N]

--objects-from takes the objects that the commands of the database write: the `-o` of
a command, against its `directory`. Only without one is it the field `output`, which
CMake gives against the top of the build.
--census joins them, unit by unit, with `starts.jsonl` in the `--out` of the census;
without --objects-from the objects are those that this file names.

It runs `nm --defined-only` (another program: the variable NM) and `c++filt`. It
prints numbers only, never a name or a path, also in an error. The exit code is 0
whatever the numbers are, and 2 if they could not be made.

What a compiler with the C++ ABI of Itanium writes into an object:
  - a variable of a template that starts, and that other files can have too, has a
    guard: `_ZGV<variable>`. One with a constant value and nothing to destroy has
    none. `_ZGVZ` is the guard of a variable in a function;
  - a variable that is private to the file has no guard, and is a local data symbol
    whether it starts or not;
  - what has no guard starts in one function for the whole file.
So an object gives a bracket: `low` and `mid` rest on guards, `wide` adds the files
in which a private variable of a template may start.

Python 3.6 or later, standard library only.
"""

import argparse
import collections
import concurrent.futures
import json
import mmap
import os
import re
import shlex
import subprocess
import sys
import time

# One pass over what nm prints for an object: `<address> <type> <name>` a line.
WANTED = re.compile(
    r"^[0-9a-fA-F]+ (?:"
    r". (?P<guard>_ZGV(?!Z)\S+)"
    r"|[bd] (?P<local>_Z(?![ZTG])\S+)"
    r"|. (?P<init>_GLOBAL__(?:sub_)?I_|__tls_init$)"
    r"|. (?P<slim>__gnu_lto_slim$))",
    re.MULTILINE,
)
# A line that no LTO plugin writes: it gives every symbol the address 00000000.
ADDRESS = re.compile(r"^(?!00000000 )[0-9a-fA-F]+ ", re.MULTILINE)

Object = collections.namedtuple("Object", "tg og internal initfn plugin empty")
SLIM = "slim"
MISSING = "missing"
UNREADABLE = "unreadable"
REASONS = ("any_case", "constants", "ordinary_constants", None)


class Stop(Exception):
    """The numbers cannot be made. Its text has no name and no path."""


def wanted(nm_text):
    """The mangled names whose demangled form `classify` asks for."""
    found = WANTED.finditer(nm_text)
    return [m.group("guard") or m.group("local") for m in found if m.lastgroup in ("guard", "local")]


def variable(name):
    """The name to demangle for a symbol: a guard is asked for its variable."""
    return "_Z" + name[4:] if name.startswith("_ZGV") else name


def classify(nm_text, demangled):
    """What an object starts, from the text of `nm --defined-only` for it.

    `demangled` gives the demangled name of each `variable(name)` of
    `wanted(nm_text)`. A name with `<` comes from a template. The answer is SLIM for
    an object that holds only LTO code which nm could not read, else an `Object`:

      tg        guards of variables of templates
      og        other guards of variables outside functions
      internal  data symbols of templates that are private to the file
      initfn    whether the file has a function that starts something
      plugin    whether the list may be of an LTO plugin, which leaves out the last two
      empty     whether there is no symbol at all
    """
    tg = og = internal = 0
    initfn = False
    for m in WANTED.finditer(nm_text):
        name = m.group(m.lastgroup)
        if m.lastgroup == "slim":
            return SLIM
        if m.lastgroup == "init":
            initfn = True
        elif m.lastgroup == "guard":
            if "<" in demangled[variable(name)]:
                tg += 1
            else:
                og += 1
        elif "<" in demangled[name]:
            internal += 1
    empty = not nm_text.strip()
    plugin = not empty and ADDRESS.search(nm_text) is None
    return Object(tg, og, internal, initfn, plugin, empty)


def low(o):
    return o.tg >= 1 and o.tg + o.og >= 2


def mid(o):
    return o.tg >= 1


def wide(o):
    return mid(o) or (o.initfn and o.internal >= 1)


def run(program, args, what, text=None):
    """The exit code and the output of a program. Its error text is dropped: it can
    have a path."""
    env = dict(os.environ, LC_ALL="C")
    stdin = {"input": text} if text is not None else {"stdin": subprocess.DEVNULL}
    try:
        done = subprocess.run(
            program + args, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, **stdin
        )
    except OSError as e:
        raise Stop("%s cannot be run (%s)" % (what, type(e).__name__))
    return done.returncode, done.stdout


def demangle(names):
    """The demangled form of each name, from one run of c++filt."""
    names = sorted(set(names))
    if not names:
        return {}
    text = "\n".join(names) + "\n"
    code, out = run(["c++filt"], [], "`c++filt`", text.encode("utf-8", "surrogateescape"))
    lines = out.decode("utf-8", "surrogateescape").split("\n")[:-1]
    if code != 0 or len(lines) != len(names):
        raise Stop("`c++filt` did not give a line for each name")
    return dict(zip(names, lines))


def has_lto_code(path):
    """Whether the file has a section of GCC's LTO, or is bitcode of LLVM."""
    try:
        with open(path, "rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as m:
            return m[:4] == b"BC\xc0\xde" or m.rfind(b".gnu.lto_") >= 0
    except (OSError, ValueError):
        return False


def read_batch(nm, paths):
    """What each object of `paths` starts, or why it is not known."""
    texts, answers = {}, {}
    for path in paths:
        if not os.path.isfile(path):
            answers[path] = MISSING
            continue
        code, out = run(nm, ["--defined-only", path], "the nm program")
        if code != 0:
            answers[path] = UNREADABLE
        else:
            texts[path] = out.decode("utf-8", "surrogateescape")
    demangled = demangle(variable(n) for t in texts.values() for n in wanted(t))
    for path, text in texts.items():
        o = classify(text, demangled)
        if o != SLIM and o.plugin and not has_lto_code(path):
            o = o._replace(plugin=False)
        answers[path] = o
    return answers


def read_objects(paths, jobs):
    nm = shlex.split(os.environ.get("NM", "")) or ["nm"]
    if demangle(["_ZN1XIiE1mE"]) != {"_ZN1XIiE1mE": "X<int>::m"}:
        raise Stop("`c++filt` does not demangle the names of C++")
    batches = [paths[i : i + 32] for i in range(0, len(paths), 32)]
    answers, shown = {}, time.time()
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        running = [pool.submit(read_batch, nm, batch) for batch in batches]
        try:
            for done in concurrent.futures.as_completed(running):
                answers.update(done.result())
                if time.time() - shown >= 2 or len(answers) == len(paths):
                    shown = time.time()
                    sys.stderr.write("%d of %d objects\n" % (len(answers), len(paths)))
        finally:
            for future in running:
                future.cancel()
    return answers


def output_of(args):
    """The file that a command writes, as the command spells it, or None."""
    found = None
    rest = iter(args[1:])
    for a in rest:
        if a in ("-o", "--output"):
            found = next(rest, None)
        elif a.startswith("--output="):
            found = a[len("--output=") :]
        elif a.startswith("-o"):
            found = a[2:]
    return found or None


def objects_of(entries, root):
    """The objects that the entries of a database write, each once, and how many
    entries of each kind there are. `root` is the directory of the database."""
    kinds = collections.Counter()
    objects = {}
    for e in entries:
        try:
            directory = e["directory"]
            args = e["arguments"] if "arguments" in e else shlex.split(e["command"])
            # The command first: CMake gives `output` against the top of the build
            # and not against `directory`.
            output = output_of(args) or e.get("output")
            path = output and os.path.join(root, directory, output)
        except (AttributeError, IndexError, KeyError, TypeError, ValueError):
            kinds["malformed"] += 1
            continue
        kinds["relative"] += not os.path.isabs(directory)
        if not path:
            kinds["no output"] += 1
            continue
        path = os.path.normpath(path)
        if path in objects:
            kinds["same"] += 1
        objects[path] = None
    return list(objects), kinds


def read_json(path, what):
    try:
        with open(path, encoding="utf-8", errors="surrogateescape") as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        raise Stop("%s cannot be read (%s)" % (what, type(e).__name__))


def read_starts(out):
    """The lines of the census's `starts.jsonl`, and how many are not understood. None
    without that file."""
    fields = ("inst_runs", "inst_undeclared", "other_runs", "other_undeclared")
    rows, wrong = [], 0
    try:
        with open(os.path.join(out, "starts.jsonl"), encoding="utf-8", errors="surrogateescape") as f:
            for line in f:
                try:
                    row = json.loads(line)
                    known = all(type(row[k]) is int for k in fields) and row["reason"] in REASONS
                    known = known and isinstance(row["object"], (str, type(None)))
                except (KeyError, TypeError, ValueError):
                    known = False
                if known:
                    rows.append(row)
                else:
                    wrong += 1
    except FileNotFoundError:
        return None
    except OSError as e:
        raise Stop("`starts.jsonl` cannot be read (%s)" % type(e).__name__)
    return rows, wrong


def line(n, text, of=None):
    share = "" if not of else " (%.1f %%)" % (100.0 * n / of)
    print("%9d  %s%s" % (n, text, share))


def print_objects(paths, answers):
    """The numbers of the objects alone. The indented lines are part of the line above."""
    got = [answers[p] for p in paths]
    read = [o for o in got if isinstance(o, Object)]
    line(len(paths), "objects (missing + not readable + read)")
    line(got.count(MISSING), "missing")
    slim = got.count(SLIM)
    line(slim, "not readable: only LTO code%s" % (", run again with NM=gcc-nm" if slim else ""))
    line(got.count(UNREADABLE), "not readable: nm reports an error")
    line(len(read), "read")
    line(sum(o.empty for o in read), "  of these have no symbol at all")
    plugin = sum(o.plugin for o in read)
    line(plugin, "  of these listed by an LTO plugin%s" % (", see `wide`" if plugin else ""))
    print("\nOf the objects that were read:")
    n = len(read)
    line(sum(map(low, read)), "low: a variable of a template starts, and one other with a guard", n)
    line(sum(map(mid, read)), "mid: a variable of a template starts", n)
    line(sum(map(wide, read)), "wide: mid, or one that is private to the file may start", n)
    if plugin:
        print("An LTO plugin does not list private variables: for its objects wide equals mid.")


def print_join(rows, wrong, answers):
    seen, both = set(), []
    kinds = collections.Counter()
    for row in rows:
        path = row["object"] and os.path.normpath(row["object"])
        if not path:
            kinds["none"] += 1
        elif path in seen:
            kinds["same"] += 1
        elif not isinstance(answers[path], Object):
            kinds["not read"] += 1
        else:
            both.append((row, answers[path]))
        seen.add(path)
    print("\nJoined with the census:")
    line(len(rows) + wrong, "units that the census read (the next four lines + both read)")
    line(wrong, "lines of `starts.jsonl` that are not understood")
    line(kinds["none"], "without an object")
    line(kinds["same"], "with the object of a unit before")
    line(kinds["not read"], "with an object that is missing or not readable")
    line(len(both), "both read")
    n = len(both)
    cells = collections.Counter()
    for row, o in both:
        if row["inst_runs"]:
            cells["agree" if mid(o) else "high"] += 1
        elif mid(o):
            cells["constant" if row["inst_undeclared"] else "leak"] += 1
        else:
            cells["neither"] += 1
    print("\nA variable of a template starts, of the units both read:")
    line(cells["agree"], "census yes, object yes", n)
    line(cells["high"], "census yes, object no", n)
    line(cells["constant"], "census only as an undeclared constant, object yes", n)
    line(cells["leak"], "census no, object yes", n)
    line(cells["neither"], "object no, and the census has none or only undeclared constants", n)
    print("\nThe answer of the census, and in how many of these units the object says mid:")
    for reason in REASONS:
        of = [o for row, o in both if row["reason"] == reason]
        name = "refused, %s" % reason if reason else "not refused"
        print("%9d  %-28s %9d" % (len(of), name, sum(map(mid, of))))

    def confirmed(row, o):
        another = row["other_runs"] >= 1 or row["inst_runs"] >= 2
        return mid(o) and (low(o) or another)

    print()
    line(sum(confirmed(r, o) for r, o in both), "confirmed: mid, and something else starts", n)


class Parser(argparse.ArgumentParser):
    def error(self, message):
        # argparse repeats the argument, which can be a path.
        raise Stop("the arguments are not understood, see --help")


def main(argv):
    p = Parser(
        description="Count the object files in which a compiler starts a variable of a template.",
        epilog="NM names another nm, as NM=gcc-nm for objects of LTO.",
    )
    p.add_argument(
        "--objects-from",
        metavar="<compile_commands.json>",
        help="the database: an object is the -o of a command, else the field `output`",
    )
    p.add_argument("--census", metavar="<out>", help="the --out of `slip census start-up`")
    p.add_argument("-j", type=int, metavar="N", default=os.cpu_count() or 1)
    a = p.parse_args(argv)
    if a.objects_from is None and a.census is None:
        raise Stop("give --objects-from, --census or both, see --help")
    if a.j < 1:
        raise Stop("-j needs a number from 1 on")

    rows = None
    if a.census is not None:
        rows = read_starts(a.census)
        if rows is None and a.objects_from is None:
            raise Stop("the directory of --census has no `starts.jsonl`")
    of_rows = [os.path.normpath(r["object"]) for r in rows[0] if r["object"]] if rows else []
    of_rows = list(dict.fromkeys(of_rows))

    print("Object files that start a variable of a template. Numbers only, no names.\n")
    if a.objects_from is not None:
        entries = read_json(a.objects_from, "the database")
        if not isinstance(entries, list):
            raise Stop("the database is not a list of entries")
        root = os.path.dirname(os.path.abspath(a.objects_from))
        paths, kinds = objects_of(entries, root)
        line(len(entries), "entries of the database (the next three lines + objects)")
        line(kinds["malformed"], "not understood")
        line(kinds["no output"], "without an output")
        line(kinds["same"], "with the object of an entry before")
        if kinds["relative"]:
            line(kinds["relative"], "  of all have a relative directory, taken from the database's own")
    else:
        paths = of_rows
    answers = read_objects(list(dict.fromkeys(paths + of_rows)), a.j)
    print_objects(paths, answers)
    if rows is not None:
        print_join(rows[0], rows[1], answers)
    elif a.census is not None:
        print("\nNot joined: the directory of --census has no `starts.jsonl`.")
    return 0


if __name__ == "__main__":
    try:
        code = main(sys.argv[1:])
        sys.stdout.flush()
    except Stop as e:
        sys.stderr.write("census-objects: %s\n" % e)
        code = 2
    except KeyboardInterrupt:
        sys.stderr.write("census-objects: interrupted\n")
        code = 2
    except Exception as e:  # its text can have a path
        where = e.__traceback__
        while where.tb_next:
            where = where.tb_next
        sys.stderr.write("census-objects: %s in line %d\n" % (type(e).__name__, where.tb_lineno))
        code = 2
    os._exit(code) if code else sys.exit(0)
