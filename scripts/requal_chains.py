#!/usr/bin/env python3
"""Summarize the refusal-chain census of a `slip migrate run` store by signature.

Reads a store's (or a copy's) files (spec/harness.md section 6.6):

  requal-chains.<r>  for every round r: a `chain` line per refused site with its
                     observers, the pins the round's edit set holds there, whether
                     the site is a blocking refusal, the chain's signature (the
                     links that did not admit, in order) and a column per link
  stay-explain.<N>   the last round's stay set (rooted as pin_attribution.py does)

Each chain is weighted by the stayers its pins root: a pin is a stay-explain S6
`pin` entry, and the stayers it roots are those whose first-stayer `via` path ends
at it (pin_attribution.roots). A pin several signatures hold counts in each.

Usage:
  requal_chains.py <dir> [--stay N] [--round R] [--detail <file.tsv>]

<dir> holds the files (a kept store's root). Prints TSV tables to stdout: totals,
chains by signature (sites, observers, distinct pins, stayers rooted), by first
refusal, and by what the first later step that does not admit answers (what a fix
of the first refusal would meet next). --round reads one round's chains (default: all rounds,
each site counted once per round). --detail writes one line per chain.
Only the standard library is used.
"""

import argparse
import collections
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pin_attribution import last_round, parse_stay, read_lines, roots  # noqa: E402


def parse_chain(c):
    """A `chain` line: (path, lo, hi, name, obs, pins, blocking, signature, links)."""
    if c[0] != "chain" or len(c) < 9:
        return None
    col = {}
    for x in c[5:9]:
        k, _, v = x.partition("=")
        col[k] = v
    links = []
    for x in c[9:]:
        f = dict(y.split("=", 1) for y in x.split(";") if "=" in y)
        links.append((f.get("step", ""), f.get("outcome", ""), f.get("record", ""),
                      f.get("subject", "")))
    return {
        "path": c[1], "lo": c[2], "hi": c[3], "name": c[4],
        "obs": int(col.get("obs", "0") or 0),
        "pins": [k for k in col.get("pins", "").split(",") if k],
        "blocking": col.get("blocking") == "true",
        "signature": col.get("signature", ""),
        "links": links,
    }


def not_admitted(chain):
    return [(s, o) for (s, o, _, _) in chain["links"] if o != "admitted"]


def table(title, head, rows, out, limit=None):
    out.write("\n## %s\nsites\tobs\tpins\tstayers\t%s\n" % (title, head))
    keys = sorted(rows, key=lambda k: (-rows[k]["stayers"], -rows[k]["sites"], k))
    for k in keys[:limit] if limit else keys:
        r = rows[k]
        out.write("%d\t%d\t%d\t%d\t%s\n" % (r["sites"], r["obs"], len(r["pins"]), r["stayers"], k))


def group(chains, key, held):
    rows = collections.defaultdict(lambda: {"sites": 0, "obs": 0, "pins": set(), "stayers": 0})
    for ch in chains:
        r = rows[key(ch)]
        r["sites"] += 1
        r["obs"] += ch["obs"]
        r["pins"].update(ch["pins"])
    for r in rows.values():
        r["stayers"] = sum(held.get(k, 0) for k in r["pins"])
    return rows


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("dir")
    ap.add_argument("--stay", type=int, help="the stay-explain round (default: the last)")
    ap.add_argument("--round", type=int, help="one round's chains (default: every round)")
    ap.add_argument("--detail", help="write one line per chain to this TSV file")
    a = ap.parse_args()
    chain_rounds = last_round(a.dir, "requal-chains")
    if a.round is not None:
        chain_rounds = [r for r in chain_rounds if r == a.round]
    if not chain_rounds:
        sys.exit("no requal-chains.<r> in %s" % a.dir)
    held = collections.Counter()
    s6 = set()
    stay_rounds = last_round(a.dir, "stay-explain")
    if stay_rounds:
        n = a.stay if a.stay is not None else stay_rounds[-1]
        rows = parse_stay(os.path.join(a.dir, "stay-explain.%d" % n))
        s6 = {k for k, v in rows.items() if (v[0], v[1]) == ("S6", "pin")}
        held = collections.Counter(r for r in roots(rows).values() if r in s6)
    chains = []
    for r in chain_rounds:
        for c in read_lines(os.path.join(a.dir, "requal-chains.%d" % r)):
            ch = parse_chain(c)
            if ch:
                ch["round"] = r
                chains.append(ch)
    out = sys.stdout
    out.write("# requal-chains.%s\n" % ",".join(map(str, chain_rounds)))
    out.write("chains\t%d\n" % len(chains))
    out.write("blocking\t%d\n" % sum(1 for ch in chains if ch["blocking"]))
    out.write("stacked\t%d\n" % sum(1 for ch in chains
                                    if sum(1 for _, o in not_admitted(ch)
                                           if o.startswith("refused:")) > 1))
    out.write("blocked_by\t%d\n" % sum(1 for ch in chains
                                       if any(o.startswith("blocked_by:")
                                              for _, o in not_admitted(ch))))
    pinned = set(k for ch in chains for k in ch["pins"])
    out.write("pins\t%d\n" % len(pinned))
    out.write("pins_that_are_s6\t%d\n" % len(pinned & s6))
    out.write("stayers_rooted\t%d\n" % sum(held[k] for k in pinned))

    table("Chains by signature", "signature", group(chains, lambda ch: ch["signature"], held),
          out, limit=200)

    def first(ch):
        na = not_admitted(ch)
        return "%s=%s" % na[0] if na else "(none)"

    def after_first(ch):
        # The first link at a later step than the first refusal's (a step may
        # refuse more than once, e.g. a block's several reasons).
        na = not_admitted(ch)
        later = [x for x in na[1:] if na and x[0] != na[0][0]]
        return "%s=%s" % later[0] if later else "(clear after first)"

    table("Chains by first refusal", "first", group(chains, first, held), out)
    table("Chains by what a later step answers after the first refusal", "first\tnext",
          group(chains, lambda ch: "%s\t%s" % (first(ch), after_first(ch)), held), out)

    if a.detail:
        with open(a.detail, "w", encoding="utf-8") as f:
            f.write("round\tpath\tlo\thi\tname\tobs\tblocking\tpins\tstayers\tsignature\n")
            for ch in chains:
                f.write("%d\t%s\t%s\t%s\t%s\t%d\t%s\t%s\t%d\t%s\n" % (
                    ch["round"], ch["path"], ch["lo"], ch["hi"], ch["name"], ch["obs"],
                    "true" if ch["blocking"] else "false", ",".join(ch["pins"]), sum(held[k] for k in ch["pins"]),
                    ch["signature"]))


if __name__ == "__main__":
    main()
