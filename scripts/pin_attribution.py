#!/usr/bin/env python3
"""Attribute the stayers of a `slip migrate run` store to the pins that hold them.

Reads a store's (or a copy's) explain files (spec/harness.md section 6.6):

  stay-explain.<N>   the last round's stay set, a line per entry with its rule,
                     arm, name, key and `via=<n>:<name>=<key>;...`
  pins-explain.<r>   for every round r: the `pin` lines (key -> classes) and,
                     where the store has them, the `adopted` lines (key -> class,
                     source, subject key, subject name, site, sites)

Each stayer is rooted by following its stay explanation's first `via` key that is
itself a stayer, until an entry with no such key; a root that is an S6 `pin` entry
is a pin. Each pin is attributed by key (never by display name) to the classes of
the round that adopted it: its `adopted` lines when present, else its `pin` line.

Usage:
  pin_attribution.py <dir> [--stay N] [--detail <file.tsv>]

<dir> holds the explain files (a kept store's root). Prints TSV tables to stdout:
  totals, pins and rooted stayers by class combination and by single class, the
  pins a join by display name misses, pins with no line, and (with `adopted`
  lines) the subjects whose sites root the most stayers. --detail writes one line
  per pin: key, name, round, classes, stayers rooted, subjects.
Only the standard library is used.
"""

import argparse
import collections
import os
import re
import sys


def read_lines(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            yield line.rstrip("\n").split("\t")


def last_round(d, stem):
    rounds = []
    for name in os.listdir(d):
        m = re.fullmatch(re.escape(stem) + r"\.(\d+)", name)
        if m:
            rounds.append(int(m.group(1)))
    return sorted(rounds)


def parse_stay(path):
    """key -> (rule, arm, name, [via keys])."""
    rows = {}
    for c in read_lines(path):
        if c[0] in ("incomplete_use", "adl_reach_lost") or len(c) < 5:
            continue
        rule, arm, name, key, via = c[0], c[1], c[2], c[3], c[4]
        keys = []
        if via.startswith("via="):
            _, _, lst = via[4:].partition(":")
            keys = [x.rsplit("=", 1)[1] for x in lst.split(";") if "=" in x]
        rows[key] = (rule, arm, name, keys)
    return rows


def roots(rows):
    """key -> root key, following the first `via` key that is a stayer."""
    out = {}
    for start in rows:
        path, k = [], start
        while True:
            if k in out:
                r = out[k]
                break
            if k in path:  # a cycle: its entry point roots it
                r = k
                break
            path.append(k)
            nxt = [v for v in rows[k][3] if v in rows]
            if (rows[k][0], rows[k][1]) == ("S6", "pin") or not nxt:
                r = k
                break
            k = nxt[0]
        for p in path:
            out[p] = r
    return out


def parse_pins(d, rounds):
    """key -> {round, classes, adopted:[(class, source, subject, name, at, sites)]};
    and the display names of every site line."""
    pins, site_names = {}, set()
    for r in rounds:
        for c in read_lines(os.path.join(d, "pins-explain.%d" % r)):
            if c[0] == "site" and len(c) > 6:
                site_names.add(c[6])
            elif c[0] == "pin" and len(c) >= 4:
                e = pins.setdefault(c[1], {"round": r, "classes": set(), "adopted": []})
                e["classes"].update(x for x in c[3][len("classes="):].split(",") if x)
            elif c[0] == "adopted" and len(c) >= 8:
                e = pins.setdefault(c[1], {"round": r, "classes": set(), "adopted": []})
                col = {x.split("=", 1)[0]: x.split("=", 1)[1] for x in c[3:] if "=" in x}
                e["adopted"].append(
                    (c[2], col.get("source", ""), col.get("subject", ""), col.get("name", ""),
                     col.get("at", ""), col.get("sites", ""))
                )
    return pins, site_names


def classes_of(e):
    """The classes a pin is attributed to: its `adopted` lines' when present."""
    if e is None:
        return ("NO_LINE",)
    if e["adopted"]:
        return tuple(sorted({a[0] for a in e["adopted"]}))
    return tuple(sorted(e["classes"])) or ("NO_CLASS",)


def table(title, counts, weights, out):
    out.write("\n## %s\npins\tstayers\tclass\n" % title)
    for k in sorted(weights, key=lambda k: (-weights[k], -counts[k], k)):
        out.write("%d\t%d\t%s\n" % (counts[k], weights[k], k))
    out.write("%d\t%d\tTOTAL\n" % (sum(counts.values()), sum(weights.values())))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("dir")
    ap.add_argument("--stay", type=int, help="the stay-explain round (default: the last)")
    ap.add_argument("--detail", help="write one line per pin to this TSV file")
    a = ap.parse_args()
    stay_rounds = last_round(a.dir, "stay-explain")
    pin_rounds = last_round(a.dir, "pins-explain")
    if not stay_rounds:
        sys.exit("no stay-explain.<N> in %s" % a.dir)
    n = a.stay if a.stay is not None else stay_rounds[-1]
    rows = parse_stay(os.path.join(a.dir, "stay-explain.%d" % n))
    root = roots(rows)
    pins, site_names = parse_pins(a.dir, [r for r in pin_rounds if r <= n])
    out = sys.stdout

    held = collections.Counter(root.values())
    s6 = [k for k, v in rows.items() if (v[0], v[1]) == ("S6", "pin")]
    other = collections.Counter()
    for k, r in root.items():
        if (rows[r][0], rows[r][1]) != ("S6", "pin"):
            other["%s:%s" % (rows[r][0], rows[r][1].split("[", 1)[0])] += 1
    with_adopted = sum(1 for k in s6 if k in pins and pins[k]["adopted"])
    out.write("# stay-explain.%d, pins-explain.%s\n" % (n, ",".join(map(str, pin_rounds))))
    out.write("stayers\t%d\n" % len(rows))
    out.write("rooted_at_s6_pins\t%d\n" % sum(held[k] for k in s6))
    out.write("s6_pins\t%d\n" % len(s6))
    out.write("s6_pins_with_adopted_lines\t%d\n" % with_adopted)
    out.write("s6_pins_with_no_line\t%d\n" % sum(1 for k in s6 if k not in pins))
    for k, v in sorted(other.items(), key=lambda x: -x[1]):
        out.write("rooted_elsewhere\t%s\t%d\n" % (k, v))

    combo_n, combo_w = collections.Counter(), collections.Counter()
    one_n, one_w = collections.Counter(), collections.Counter()
    miss_n, miss_w = collections.Counter(), collections.Counter()
    for k in s6:
        cl = classes_of(pins.get(k))
        combo = ",".join(cl)
        combo_n[combo] += 1
        combo_w[combo] += held[k]
        for c in cl:
            one_n[c] += 1
            one_w[c] += held[k]
        if rows[k][2] not in site_names:
            miss_n[combo] += 1
            miss_w[combo] += held[k]
    table("S6 pins by class combination (exclusive)", combo_n, combo_w, out)
    table("S6 pins by class (a pin of several classes counts in each)", one_n, one_w, out)
    table("S6 pins whose name is no site line's name, by class combination", miss_n, miss_w,
          out)

    if with_adopted:
        subj_n, subj_w = collections.Counter(), collections.Counter()
        for k in s6:
            for a_ in (pins.get(k) or {"adopted": []})["adopted"]:
                label = "%s\t%s\t%s" % (a_[0], a_[3] or a_[2], a_[4])
                subj_n[label] += 1
                subj_w[label] += held[k]
        out.write("\n## Top subjects (class, subject, first site) by stayers rooted\n")
        out.write("pins\tstayers\tclass\tsubject\tat\n")
        for k in sorted(subj_w, key=lambda k: (-subj_w[k], k))[:60]:
            out.write("%d\t%d\t%s\n" % (subj_n[k], subj_w[k], k))

    lost = [k for k in s6 if k not in pins]
    if lost:
        out.write("\n## S6 pins with no pin or adopted line\nkey\tname\tstayers\n")
        for k in sorted(lost, key=lambda k: -held[k]):
            out.write("%s\t%s\t%d\n" % (k, rows[k][2], held[k]))

    if a.detail:
        with open(a.detail, "w", encoding="utf-8") as f:
            f.write("key\tname\tround\tclasses\tstayers\tsubjects\n")
            for k in sorted(s6, key=lambda k: (-held[k], k)):
                e = pins.get(k)
                subjects = ";".join("%s=%s@%s" % (x[0], x[3] or x[2], x[4])
                                    for x in (e or {"adopted": []})["adopted"])
                f.write("%s\t%s\t%s\t%s\t%d\t%s\n" % (
                    k, rows[k][2], e["round"] if e else "", ",".join(classes_of(e)),
                    held[k], subjects))


if __name__ == "__main__":
    main()
