import argparse
from collections import defaultdict
from pathlib import Path


BASIS = '44ed1f88c2ffbafeed24a8d17f36343355974ba2142ac7322fcc4e2475872fe1'
ORDINARY = 'S6:ordinary_lookup'
REACH = 'S4:adl:h_reach'


def reachable(start, adjacency):
    seen = {start}
    pending = [start]
    while pending:
        vertex = pending.pop()
        for neighbor in adjacency[vertex] - seen:
            seen.add(neighbor)
            pending.append(neighbor)
    return seen


def adjacency(edges, allowed):
    forward, backward = defaultdict(set), defaultdict(set)
    for rule, links in edges.items():
        if rule not in allowed:
            continue
        for source, target in links:
            forward[source].add(target)
            backward[target].add(source)
            if rule != REACH:
                forward[target].add(source)
                backward[source].add(target)
    return forward, backward


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('tsv', type=Path)
    parser.add_argument('log', type=Path)
    args = parser.parse_args()
    roots = Path(__file__).with_name('roots.txt').read_text().splitlines()
    cohorts = defaultdict(set)
    for line in args.tsv.read_text().splitlines():
        kind, label, key = line.split('\t', 2)
        if kind == 'alone':
            cohorts[label].add(key)
        if kind.endswith('_error'):
            raise ValueError(line)
    cohort = cohorts[roots[0]]
    assert len(cohort) == 1137 and all(cohorts[root] == cohort for root in roots)

    edges, witnesses = defaultdict(set), defaultdict(set)
    log = args.log.read_text()
    assert f'baseline {BASIS} 1562 stayers 1493 owned' in log
    for line in log.splitlines():
        fields = line.split('\t')
        if fields[0] == 'edge':
            _, rule, source, target = fields
            if source != target:
                pair = (source, target) if rule == REACH else tuple(sorted((source, target)))
                edges[rule].add(pair)
        if fields[0] == 'witness':
            _, root, reason, arm, source, target = fields
            if source != target:
                witnesses[root, reason, arm].add((source, target))
    candidates = {ORDINARY, REACH, 'PhysicalFriend', 'S7'}
    assert set(edges) == candidates
    internal = {rule: {(a, b) for a, b in links if a in cohort and b in cohort}
                for rule, links in edges.items()}
    print('rule\tinternal\tentering\texiting\tglobal')
    for rule, links in sorted(edges.items()):
        entering = sum(a not in cohort and b in cohort for a, b in links)
        exiting = sum(a in cohort and b not in cohort for a, b in links)
        if rule != REACH:
            entering = exiting = entering + exiting
        print(rule, len(internal[rule]), entering, exiting, len(links), sep='\t')

    print('\nroot\trules\tcohort_reached_inside\tcohort_reached_full\tcohort_mutually_reachable_inside')
    tests = [(ORDINARY, {ORDINARY}), ('all', candidates)]
    tests.extend((f'all except {rule}', candidates - {rule}) for rule in sorted(candidates))
    for label, allowed in tests:
        inward, inward_reverse = adjacency(internal, allowed)
        full, _ = adjacency(edges, allowed)
        for root in roots:
            reached = reachable(root, inward)
            mutual = reached & reachable(root, inward_reverse)
            print(root[:8], label, len(reached & cohort), len(reachable(root, full) & cohort),
                  len(mutual & cohort), sep='\t')

    print('\nroot\treason\tarm\tinternal_witness_links\tcohort_targets')
    for (root, reason, arm), links in sorted(witnesses.items()):
        if root not in roots:
            continue
        internal_count = sum(a in cohort and b in cohort for a, b in links)
        targets = len({b for _, b in links if b in cohort})
        if targets:
            print(root[:8], reason, arm, internal_count, targets, sep='\t')


if __name__ == '__main__':
    main()
