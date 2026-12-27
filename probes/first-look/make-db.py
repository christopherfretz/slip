#!/usr/bin/env python3
"""Writes a changed copy of a compile_commands.json. It never changes the original.

    make-db.py --in BUILD/compile_commands.json --out WORK/commands.json
               [--gcc-install-dir DIR] [--std gnu++17] [--drop WORD]...
               [--without-refused WORK/parse.err]

--gcc-install-dir DIR   puts --gcc-install-dir=DIR behind the compiler of each
                        command of a GCC compiler
--std WORD              puts -std=WORD in place of each -std=c++.. or -std=gnu++..
--drop WORD             leaves this word out of each command (write --drop=-fword)
--without-refused FILE  leaves out each command whose file has a line in FILE, the
                        errors of `slip parse`

It needs Python 3.6 and nothing else.
"""

import argparse
import json
import os
import re
import shlex
import sys

LAUNCHERS = ("ccache", "sccache", "distcc", "icecc", "gomacc")


def main():
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--in", dest="source", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--gcc-install-dir")
    parser.add_argument("--std")
    parser.add_argument("--drop", action="append", default=[])
    parser.add_argument("--without-refused")
    args = parser.parse_args()
    if os.path.exists(args.out):
        sys.exit("make-db.py: the file of --out exists already; remove it or name another one")
    if args.gcc_install_dir and not os.path.isfile(
            os.path.join(args.gcc_install_dir, "libgcc.a")):
        sys.exit("make-db.py: the folder of --gcc-install-dir has no libgcc.a")
    with open(args.source, encoding="utf-8", errors="surrogateescape") as f:
        commands = json.load(f)

    lines = []
    if args.without_refused:
        with open(args.without_refused, encoding="utf-8", errors="surrogateescape") as f:
            lines = [m.group(1) for m in
                     (re.match(r"slip: (?:diagnosed|rejected|failed): (.*)", s) for s in f) if m]
    # A line is `<path>: <message>`, and a path can hold `: ` too.
    refused = set()
    for line in lines:
        refused.update(line[:m.start()] for m in re.finditer(": ", line))

    listed = len(commands)
    commands = [e for e in commands
                if os.path.realpath(os.path.join(e["directory"], e["file"])) not in refused]
    folders = standards = dropped = 0
    for entry in commands:
        if "arguments" in entry:
            line = list(entry["arguments"])
        else:
            line = shlex.split(entry.pop("command"))
        compiler = 0
        while compiler + 1 < len(line) and os.path.basename(line[compiler]) in LAUNCHERS:
            compiler += 1
        head, rest = line[:compiler + 1], line[compiler + 1:]
        if args.std:
            new = [re.sub(r"\A-std=(c|gnu)\+\+\w+\Z", "-std=" + args.std, w) for w in rest]
            standards += new != rest
            rest = new
        kept = [w for w in rest if w not in args.drop]
        dropped += len(rest) - len(kept)
        rest = kept
        gcc = head and re.search(r"(\A|-)(gcc|g\+\+|c\+\+|cc)(-[0-9.]+)?\Z",
                                 os.path.basename(head[-1]))
        if args.gcc_install_dir and gcc:
            rest.insert(0, "--gcc-install-dir=" + args.gcc_install_dir)
            folders += 1
        entry["arguments"] = head + rest

    with open(args.out, "w", encoding="utf-8", errors="surrogateescape") as f:
        json.dump(commands, f, indent=0, ensure_ascii=False)
    print("commands %d of %d, with the GCC folder %d, with a new -std %d, words left out %d"
          % (len(commands), listed, folders, standards, dropped))


if __name__ == "__main__":
    main()
