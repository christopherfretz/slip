#!/usr/bin/env python3
"""Group exact pin keys by the typed evidence at their recorded refusal sites."""

from collections import defaultdict
from pathlib import Path
import sys


def read_rows(path):
    return [line.split("\t") for line in path.read_text().splitlines()]


def normalized_condition(raw):
    clauses = [c.rsplit(":", 1)[-1] for c in raw.split(",") if c]
    if "false" in clauses:
        return "non_guard_conditional"
    if clauses:
        return "include_guard"
    return "unconditional"


def main(output):
    roots = {}
    blocks = defaultdict(set)
    sites = defaultdict(set)
    for row in read_rows(output / "release.tsv"):
        if row[0] == "root":
            _, key, _, cause, _, _, _ = row
            roots[key] = cause
        elif row[0] == "block":
            _, _, key, shape, file, lo, hi = row
            blocks[key].add((shape, file, int(lo), int(hi)))
        elif row[0] == "site":
            _, _, key, file, lo, hi, macro, start, _, _, _ = row
            sites[key].add((file, int(start if macro else lo), int(hi), macro))
    definitions = defaultdict(set)
    origins = defaultdict(set)
    missing = set()
    causes_by_key = defaultdict(set)
    for row in read_rows(output / "shapes.tsv"):
        if row[0] == "map_cause":
            causes_by_key[row[1]].update(row[-1].split("+"))
            continue
        if row[0] == "map_key_not_from_reader":
            continue
        if row[0] in ("claim_coverage", "missing_member_fact"):
            if row[0] == "claim_coverage" and row[-2] != row[-1]:
                missing.add((row[1], int(row[2]), int(row[3]), row[4]))
            continue
        _, kind, file, lo, hi, seed, *detail = row
        site = (file, int(lo), int(hi), seed)
        if kind == "definition":
            _, name, parent, form, owner, _, _, paste, stringize, braces, cond = detail
            direct = name == seed if seed else not parent
            definitions[site].add(
                (direct, form, owner, paste, stringize, braces, normalized_condition(cond))
            )
        elif kind == "declaration":
            _, decl_kind, decl, name, qual, body, _ = detail
            if decl_kind == "Namespace":
                origins[site].add(f"namespace_brace:{body}")
            if decl_kind not in ("Namespace", "ParmVar", "TemplateTypeParm", "NonTypeTemplateParm"):
                if name in ("body", "argument") or name.startswith("made:"):
                    origins[site].add(f"declarator:{name}")
                if decl == "body":
                    origins[site].add("declaration:body")
                if qual == "argument":
                    origins[site].add("qualifier:argument")
        elif kind == "unmatched":
            missing.add(site)
    groups = defaultdict(list)
    for key, cause in sorted(roots.items()):
        block_shapes = {shape for shape, _, _, _ in blocks[key]}
        witnesses = set(sites[key])
        for _, file, lo, hi in blocks[key]:
            if not any(site[0] == file and site[1] == lo and site[2] <= hi for site in witnesses):
                witnesses.add((file, lo, hi, ""))
        observed = set()
        roles = set()
        gaps = False
        for witness in witnesses:
            observed.update(definitions[witness])
            roles.update(origins[witness])
            if witness in missing or not definitions[witness]:
                gaps = True
        direct_forms = ",".join(sorted({form for direct, form, *_ in observed if direct}))
        owners = ",".join(sorted({owner for _, _, owner, *_ in observed}))
        conditions = ",".join(sorted({condition for *_, condition in observed}))
        sig = (
            cause,
            ",".join(sorted(causes_by_key[key])) or "no_map_note",
            ",".join(sorted(block_shapes)) or "claim_only",
            ",".join(sorted(roles)) or "no_declaration_extent",
            direct_forms or "unknown",
            owners or "unknown",
            "paste" if any(sample[3] == "true" for sample in observed) else "no_paste_witness",
            "stringize" if any(sample[4] == "true" for sample in observed) else "no_stringize_witness",
            conditions or "unknown",
            "partial" if gaps else "witnessed",
        )
        groups[sig].append(key)
    with (output / "partition.tsv").open("w") as partition, (
        output / "shape-groups.tsv"
    ).open("w") as details:
        for i, (signature, keys) in enumerate(sorted(groups.items()), 1):
            group = f"shape-{i:02}"
            print(group, len(keys), *signature, sep="\t", file=details)
            for key in keys:
                print(key, group, sep="\t", file=partition)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
