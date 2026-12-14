#!/usr/bin/env python3
"""Trace the remaining S6 components to the fold's recorded stay witnesses."""
from collections import defaultdict
from pathlib import Path
import sys


def components(graph):
    # Kosaraju using explicit stacks. The corpus can contain long chains.
    entered = set()
    finish = []
    for key in sorted(graph):
        if key in entered:
            continue
        stack = [(key, iter(graph[key]))]
        entered.add(key)
        while stack:
            parent, neighbors = stack[-1]
            for child in neighbors:
                if child not in entered:
                    entered.add(child)
                    stack.append((child, iter(graph[child])))
                    break
            else:
                finish.append(parent)
                stack.pop()

    reverse = {key: set() for key in graph}
    for key, neighbors in graph.items():
        for child in neighbors:
            reverse[child].add(key)
    unseen = set(graph)
    for key in reversed(finish):
        if key not in unseen:
            continue
        component = {key}
        unseen.remove(key)
        stack = [key]
        while stack:
            unseen_neighbors = reverse[stack.pop()] & unseen
            unseen.difference_update(unseen_neighbors)
            component.update(unseen_neighbors)
            stack.extend(unseen_neighbors)
        yield component


def read_fold(path):
    stayers = defaultdict(set)
    rows = defaultdict(lambda: defaultdict(list))
    why = defaultdict(dict)
    with Path(path).open() as source:
        for line in source:
            tag, *fields = line.rstrip("\n").split("\t")
            if tag == "owned-stayer":
                label, key = fields
                stayers[label].add(key)
            elif tag == "kept":
                label, a, b, file, offset, classes = fields
                rows[label][tuple(sorted((a, b)))].append((file, int(offset), classes))
            elif tag == "witness":
                label, key, rule, arm, via, file, offset, name = fields
                why[label][key] = (rule, arm, via.split(",") if via else [], file, offset, name)
    return stayers, rows, why


def read_graph(path):
    label = None
    graphs = defaultdict(lambda: defaultdict(lambda: defaultdict(set)))
    seeds = defaultdict(lambda: defaultdict(set))
    with Path(path).open() as source:
        for line in source:
            tag, *fields = line.rstrip("\n").split("\t")
            if tag == "c6-variant":
                label, = fields
            elif label in {"V1", "V2"} and tag == "c6-edge":
                rule, a, b = fields
                graphs[label][rule][a].add(b)
                graphs[label][rule].setdefault(b, set())
            elif label in {"V1", "V2"} and tag == "c6-seed":
                key, rule, arm = fields
                seeds[label][key].add((rule, arm))
    return graphs, seeds


def explain(variant, kind, component, owned, rows, why, initial):
    label = f"{variant}:{kind}"
    print(f"component\t{label}\t{len(component & owned)}\t{len(component)}")
    for key in sorted(component):
        print(f"member\t{label}\t{key}\t{int(key in owned)}")
    remaining = set(component)
    visited = set()
    while remaining:
        key = min(remaining)
        remaining.remove(key)
        visited.add(key)
        rule, arm, via, file, offset, name = why.get(key, ("", "", [], "", 0, ""))
        for seed_rule, seed_arm in sorted(initial.get(key, ())):
            print(f"seed\t{label}\t{key}\t{seed_rule}\t{seed_arm}\t{name}")
        if not via and key not in initial:
            print(f"terminal-witness\t{label}\t{key}\t{rule}\t{arm}\t{file}\t{offset}\t{name}")
        for prev in via:
            if prev not in visited:
                remaining.add(prev)
            print(f"witness-edge\t{label}\t{prev}\t{key}\t{rule}\t{arm}\t{file}\t{offset}")
            if arm == "ordinary_lookup":
                sites = rows.get(tuple(sorted((prev, key))), ())
                for site_file, site_offset, classes in sorted(set(sites)):
                    print(f"hold-site\t{label}\t{prev}\t{key}\t{site_file}\t{site_offset}\t{classes}")


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: components.py FOLD.tsv FOLD.log")
    owned, rows, why = read_fold(sys.argv[1])
    graphs, seeds = read_graph(sys.argv[2])
    for label in ["V1", "V2"]:
        assert label in owned and label in why
        stayed = set(why[label]) | owned[label]
        folds = graphs[label]
        for kind in ["S6", "observed"]:
            graph = {key: set() for key in stayed}
            for rule, adjacency in folds.items():
                if kind == "S6" and rule != "s6":
                    continue
                for source in stayed & adjacency.keys():
                    graph[source].update(adjacency[source] & stayed)
            if kind == "observed":
                # Include only S4 propagation that this fold actually used.
                for target, (_, _, dependencies, _, _, _) in why[label].items():
                    for source in dependencies:
                        if source in stayed:
                            graph[source].add(target)
            largest = max(
                components(graph), key=lambda c: (len(c & owned[label]), len(c), min(c))
            )
            explain(label, kind, largest, owned[label], rows[label], why[label], seeds[label])


if __name__ == "__main__":
    main()
