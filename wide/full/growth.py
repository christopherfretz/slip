#!/usr/bin/env python3
"""How what a check of the placements asks of every unit grows with the units.

    growth.py DISCOVER_DIR [WORKERS]

DISCOVER_DIR is a copy of a discover step's evidence (one .placement for each
unit; the tool deletes it after the step). For random sets of units, three of
each size: the names, the skipped arms and the cuts that the check step would
ask of EVERY unit of the set (`observed_candidates` of
migrate_run/placement.rs, before any is refused), and their product with the units.
"""
import glob
import multiprocessing
import random
import sys


class Reader:
    def __init__(self, data):
        self.d, self.p = data, 0

    def uv(self):
        value = shift = 0
        while True:
            b = self.d[self.p]
            self.p += 1
            value |= (b & 127) << shift
            if b < 128:
                return value
            shift += 7

    def take(self, n):
        self.p += n
        return self.d[self.p - n:self.p]

    def bytes(self):
        return self.take(self.uv())

    def names(self):
        return [self.bytes() for _ in range(self.uv())]

    def arms(self):
        found = []
        for _ in range(self.uv()):
            begin = self.p
            self.bytes(), self.take(32)
            for _ in range(4):
                self.uv()
            self.take(1), self.bytes()
            found.append(hash(self.d[begin:self.p]))
        return found


def read(path):
    r = Reader(open(path, 'rb').read())
    names, arms, cuts, needed = set(r.names()), set(), set(), set()
    r.uv()
    for _ in range(r.uv()):
        r.bytes(), r.bytes()
    r.take(32), r.arms()
    for _ in range(r.uv()):
        r.bytes(), r.arms()
    for _ in range(r.uv()):
        key = r.take(32)
        n, a = r.names(), r.arms()
        names.update(n)
        arms.update(a)
        incomplete, fleet = r.take(1)[0], r.take(1)[0]
        if r.take(1)[0]:
            r.bytes(), r.take(32), r.uv()
            cuts.add(key)
        witnesses = r.uv()
        for _ in range(witnesses):
            r.uv(), r.uv(), r.uv()
            for _ in range(r.uv()):
                r.uv(), r.uv()
                if r.take(1)[0]:
                    r.bytes()
                r.take(1)
        if witnesses and (not fleet or incomplete or n or a):
            needed.add(key)
    groups = [frozenset(r.take(32) for _ in range(r.uv())) for _ in range(r.uv())]
    return names, arms, cuts, needed, groups


def main():
    files = sorted(glob.glob(sys.argv[1] + '/*.placement'))
    with multiprocessing.Pool(int(sys.argv[2]) if len(sys.argv) > 2 else 2) as pool:
        units = pool.map(read, files, 16)
    random.seed(1)
    print('units\tnames\tarms\tcuts seen\tcuts asked\tunits x cuts asked')
    for size in (48, 96, 150, 192, 384, 768, len(units)):
        rows = []
        for _ in range(1 if size == len(units) else 3):
            some = random.sample(units, size)
            names, arms, cuts, needed = (set().union(*(u[k] for u in some)) for k in range(4))
            for u in some:
                for g in u[4]:
                    if not needed.isdisjoint(g):
                        needed |= g
            rows.append((len(names), len(arms), len(cuts), len(needed & cuts)))
        mean = [sum(c) / len(rows) for c in zip(*rows)]
        print('%d\t%.0f\t%.0f\t%.0f\t%.0f\t%.0f' % (size, *mean, size * mean[3]))


if __name__ == '__main__':
    main()
