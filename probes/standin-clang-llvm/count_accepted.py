#!/usr/bin/env python3
"""Count positive per-reader verify verdicts ("accepted of N") from a Slip store.

Positive acceptance definition:
  - not_parsed: sections.outcome.status != "ok"
  - verified:   outcome.status == "ok" and verdict.kind == "verified"
  - vbo:        outcome.status == "ok" and verdict.kind == "mismatch"
                and causes.not_waived is empty
  - rejected:   outcome.status == "ok" and neither verified nor vbo
                (includes mismatch with non-empty causes.not_waived, unverified, etc.)
  - accepted = verified + vbo
"""

import argparse
import concurrent.futures
import glob
import json
import os
import subprocess
import sys


def slip_dump(slip_bin, path, env):
    out = subprocess.check_output([slip_bin, "dump", path], env=env, text=True)
    return json.loads(out)


def find_plan_id(store_dir, plan_id=None):
    if plan_id:
        return plan_id
    shards_dir = os.path.join(store_dir, "shards")
    if not os.path.isdir(shards_dir):
        sys.exit(f"count_accepted.py: missing {shards_dir}")
    plans = sorted(
        d for d in os.listdir(shards_dir)
        if os.path.isdir(os.path.join(shards_dir, d))
    )
    if len(plans) != 1:
        sys.exit(f"count_accepted.py: expected 1 plan dir under {shards_dir}, found {plans}; pass --plan")
    return plans[0]


def count_verify_round(slip_bin, shard_dir, env, jobs):
    files = sorted(
        p for p in glob.glob(os.path.join(shard_dir, "*"))
        if os.path.isfile(p)
    )

    def classify(fp):
        sec = slip_dump(slip_bin, fp, env)["sections"]
        ost = (sec.get("outcome") or {}).get("status")
        vk = (sec.get("verdict") or {}).get("kind")
        nw = (sec.get("causes") or {}).get("not_waived") or []
        if ost != "ok":
            return "not_parsed"
        if vk == "verified":
            return "verified"
        if vk == "mismatch" and not nw:
            return "vbo"
        return "rejected"

    counts = {"verified": 0, "vbo": 0, "rejected": 0, "not_parsed": 0}
    with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as ex:
        for cat in ex.map(classify, files):
            counts[cat] += 1
    counts["total"] = len(files)
    counts["accepted"] = counts["verified"] + counts["vbo"]
    return counts


def list_declared_plans(slip_bin, store_dir, env):
    decls = sorted(
        glob.glob(os.path.join(store_dir, "declared", "*.decl")),
        key=os.path.getmtime,
    )
    rows = []
    for idx, df in enumerate(decls, 1):
        dec = slip_dump(slip_bin, df, env)["sections"]["declared"]
        h = os.path.basename(df).removesuffix(".decl")
        rows.append((idx, h, len(dec.get("kept") or [])))
    return rows


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--slip", required=True, help="Path to slip binary matching the store scheme")
    ap.add_argument("--store", required=True, help="Path to run store directory")
    ap.add_argument("--plan", default=None, help="Plan id under store/shards/ (auto-detected if unique)")
    ap.add_argument("--verify-round", default=None, help="Inspect only this verify.<vr> id")
    ap.add_argument("--rounds-dir", default=None, help="Optional --rounds-dir to map verify rounds to judgments")
    ap.add_argument("--jobs", type=int, default=8, help="Parallel slip dump workers (default: 8)")
    args = ap.parse_args()

    env = os.environ.copy()
    env["SLIP_HARNESS"] = "1"
    plan_id = find_plan_id(args.store, args.plan)

    plans = list_declared_plans(args.slip, args.store, env)
    if plans:
        print(f"Plan id: {plan_id}  (declared plans: {len(plans)})")
        for idx, h, kept in plans:
            print(f"  plan {idx:2d}: declared={h[:12]}  kept={kept}")

    shards_root = os.path.join(args.store, "shards", plan_id)
    if args.verify_round:
        vr_dirs = [(args.verify_round, os.path.join(shards_root, f"verify.{args.verify_round}"))]
    else:
        vr_dirs = sorted(
            (os.path.basename(p).removeprefix("verify."), p)
            for p in glob.glob(os.path.join(shards_root, "verify.*"))
            if os.path.isdir(p)
        )

    round_labels = {}
    if args.rounds_dir and os.path.isdir(args.rounds_dir):
        for jr, rp in enumerate(sorted(glob.glob(os.path.join(args.rounds_dir, "site-ladders-*.json"))), 1):
            try:
                rd = json.load(open(rp))
                vr = rd.get("verify_round")
                mr = rd.get("map_round")
                if vr is not None:
                    round_labels[str(vr)] = f"jr={jr} mr={mr}"
            except Exception:
                pass

    print("\nVerify rounds (positive acceptance = verified + vbo):")
    for vr, path in vr_dirs:
        if not os.path.isdir(path):
            sys.exit(f"count_accepted.py: missing shard dir {path}")
        c = count_verify_round(args.slip, path, env, args.jobs)
        lbl = f" [{round_labels[vr]}]" if vr in round_labels else ""
        print(
            f"  verify.{vr}{lbl}: "
            f"accepted={c['accepted']}/{c['total']} "
            f"(verified={c['verified']}, vbo={c['vbo']}), "
            f"rejected={c['rejected']}, not_parsed={c['not_parsed']}"
        )


if __name__ == "__main__":
    main()
