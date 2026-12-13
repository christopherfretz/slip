import argparse
import gzip
from collections import Counter, defaultdict
from pathlib import Path


S6 = 'S6:ordinary_lookup'
REACH = 'S4:adl:h_reach'


def reach(start, graph):
    seen = {start}
    pending = [start]
    while pending:
        vertex = pending.pop()
        for next_vertex in graph[vertex] - seen:
            seen.add(next_vertex)
            pending.append(next_vertex)
    return seen


def largest(vertices, graph, reverse):
    unseen = set(vertices)
    order = []
    for start in sorted(vertices):
        if start not in unseen:
            continue
        pending = [(start, False)]
        while pending:
            vertex, visited = pending.pop()
            if visited:
                order.append(vertex)
            elif vertex in unseen:
                unseen.remove(vertex)
                pending.append((vertex, True))
                pending.extend((neighbor, False) for neighbor in graph[vertex] & unseen)
    remaining = set(vertices)
    maximum = 0
    for start in reversed(order):
        if start not in remaining:
            continue
        component, pending = {start}, [start]
        remaining.remove(start)
        while pending:
            vertex = pending.pop()
            for neighbor in reverse[vertex] & remaining:
                remaining.remove(neighbor)
                component.add(neighbor)
                pending.append(neighbor)
        maximum = max(maximum, len(component))
    return maximum


def graph_for(edges, vertices, allowed, ordinary_only=False):
    graph, reverse = defaultdict(set), defaultdict(set)
    for rule, pairs in edges.items():
        if ordinary_only and rule != S6:
            continue
        for a, b in pairs:
            if a not in vertices or b not in vertices:
                continue
            if rule == S6 and tuple(sorted((a, b))) not in allowed:
                continue
            graph[a].add(b)
            reverse[b].add(a)
            if rule != REACH:
                graph[b].add(a)
                reverse[a].add(b)
    return graph, reverse


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('fold_tsv', type=Path)
    parser.add_argument('old_propagation_tsv', type=Path)
    parser.add_argument('old_propagation_log', type=Path)
    args = parser.parse_args()
    cohorts = defaultdict(set)
    for line in args.old_propagation_tsv.read_text().splitlines():
        kind, seed, key = line.split('\t', 2)
        if kind == 'alone':
            cohorts[seed].add(key)
    cohort = next(iter(cohorts.values()))
    assert len(cohort) == 1137 and all(units == cohort for units in cohorts.values())
    opener = gzip.open if args.old_propagation_log.suffix == '.gz' else open
    edges = defaultdict(set)
    with opener(args.old_propagation_log, 'rt') as stream:
        for line in stream:
            fields = line.rstrip('\n').split('\t')
            if fields[0] == 'edge':
                _, rule, a, b = fields
                edges[rule].add((a, b) if rule == REACH else tuple(sorted((a, b))))
    assert len(edges[S6]) == 4345

    kept, reasons = defaultdict(set), defaultdict(dict)
    counts, errors, result = {}, {}, {}
    for line in args.fold_tsv.read_text().splitlines():
        kind, variant, *fields = line.split('\t')
        if kind == 'edge_kept':
            kept[variant].add(tuple(fields))
        elif kind == 'remaining':
            key, reason, arm = fields
            reasons[variant][key] = f'{reason}/{arm}'
        elif kind == 'retained_pairs':
            counts[variant] = tuple(map(int, fields))
        elif kind == 'result':
            result[variant] = fields
        elif kind == 'fold_error':
            errors[variant] = ' '.join(fields)

    for variant in ('selection', 'arity'):
        assert counts[variant] == (len(kept[variant]), 4345) and kept[variant] <= edges[S6]
        if variant in errors:
            print(f'{variant}: fold stopped: {errors[variant]}')
            continue
        digest, movers, stayers, released, lost = result[variant]
        assert len(reasons[variant]) == int(stayers)
        residual = cohort & reasons[variant].keys()
        full, full_reverse = graph_for(edges, residual, kept[variant])
        ord_graph, ord_reverse = graph_for(edges, residual, kept[variant], ordinary_only=True)
        print(f'{variant}: {movers} movers, {stayers} stayers, {released} newly moving, {lost} no longer moving')
        print(f'  {len(kept[variant])}/4345 pairs kept; {len(residual)}/1137 cohort units still stay')
        print(f'  largest ordinary component {largest(residual, ord_graph, ord_reverse)}')
        print(f'  largest four-rule SCC {largest(residual, full, full_reverse)}')
        for key in sorted(cohorts):
            print(f'  {key[:8]} reaches {len(reach(key, full) & residual)} cohort stayers')
        for reason, count in Counter(reasons[variant][key] for key in residual).most_common():
            print(f'  {count:4} {reason}')


if __name__ == '__main__':
    main()
