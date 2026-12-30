#!/usr/bin/env python3
"""The peaks of memory by phase, MiB, from the samples of watch.py.

    memory.py SAMPLES.tsv
"""
import csv
import sys

peaks = {}
for r in csv.DictReader(open(sys.argv[1]), delimiter='\t'):
    p = peaks.setdefault(r['phase'], [0, 0, 0, 0, 0])
    p[0] += 1
    for i, k in enumerate(('coordinator_rss_mib', 'workers', 'largest_worker_hwm_mib', 'all_slip_rss_mib')):
        p[i + 1] = max(p[i + 1], int(r[k]))
print('phase\tsamples\tcoordinating_process\tworkers\tlargest_worker\ttotal')
for k, p in peaks.items():
    print('\t'.join([k] + [str(x) for x in p]))
