#!/usr/bin/env python3
"""run-tests.py BUILD BEGAN OUT SECONDS WORKERS: runs each built unit-test program of clang, in shards, until the time is over.

A program of googletest takes its shard from the environment (GTEST_TOTAL_SHARDS, GTEST_SHARD_INDEX). Prints the programs, the
tests that passed and failed, the failing names with the first lines of their output, and the programs that ended otherwise.
"""
import collections
import concurrent.futures
import glob
import json
import os
import re
import subprocess
import sys
import time

build, out, seconds, workers = sys.argv[1], sys.argv[3], float(sys.argv[4]), int(sys.argv[5])
began, end, N = float(open(sys.argv[2]).read()), time.time() + float(sys.argv[4]), 16
os.makedirs(out, exist_ok=True)
progs = sorted(p for p in glob.glob(build + '/tools/clang/unittests/**/*Tests', recursive=True)
               if os.path.isfile(p) and os.access(p, os.X_OK) and os.path.getmtime(p) >= began - 1)


def one(job):
    p, i = job
    n = os.path.basename(p)
    if time.time() > end:
        return n, i, None, [], [], ''
    env = dict(os.environ, GTEST_TOTAL_SHARDS=str(N), GTEST_SHARD_INDEX=str(i), GTEST_COLOR='no')
    log = '%s/%s.%d' % (out, n, i)
    with open(log, 'w') as f:
        try:
            rc = subprocess.run([p], cwd=os.path.dirname(p), env=env, stdout=f, stderr=subprocess.STDOUT,
                                timeout=max(1, end - time.time())).returncode
        except subprocess.TimeoutExpired:
            rc = 'time'
    text = open(log, errors='replace').read()
    return n, i, rc, re.findall(r'^\[       OK \] (\S+)', text, re.M), re.findall(r'^\[  FAILED  \] (\S+?),? .*\(\d+ ms\)$', text, re.M), text[-400:]


with concurrent.futures.ThreadPoolExecutor(workers) as pool:
    got = list(pool.map(one, [(p, i) for i in range(N) for p in progs]))
by = collections.defaultdict(list)
for g in got:
    by[g[0]].append(g)
ran = {n for n, v in by.items() if any(g[2] is not None for g in v)}
passed, failed = sum(len(g[3]) for g in got), sorted((g[0], t) for g in got for t in g[4])
odd = [(g[0], g[1], g[2], g[5]) for g in got if g[2] not in (0, None) and not g[4]]
print('programs built %d, run %d (whole %d); tests passed %d, failed %d; shards that ended otherwise %d' % (
    len(progs), len(ran), sum(all(g[2] not in (None, 'time') for g in v) for v in by.values()), passed, len(failed), len(odd)))
print('\n| Program | Passed | Failed | Shards not run |\n|---|---|---|---|')
for n, v in sorted(by.items()):
    print('| `%s` | %d | %d | %d |' % (n, sum(len(g[3]) for g in v), sum(len(g[4]) for g in v), sum(g[2] is None for g in v)))
print('\nfailed tests:')
for n, t in failed[:200]:
    print('- `%s` `%s`' % (n, t))
print('\nshards that ended otherwise:')
for n, i, rc, tail in odd[:40]:
    print('- `%s` shard %d, exit %s: %s' % (n, i, rc, tail.replace('\n', ' / ')[-250:]))
json.dump([list(g[:5]) for g in got], open(out + '/all.json', 'w'))
