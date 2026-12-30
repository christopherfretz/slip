#!/usr/bin/env python3
"""How often the plan step writes the same waived finding again.

    hazards.py STORE [ROUND]

Reads STORE/placement-hazards.ROUND (default 1). Per command, by its main
file: the distinct findings it wrote, and how often it wrote one (a finding is
written once per cut that carries it). The number of cuts of a finding is the
union over the commands that carry it, so only a finding of one command alone
gives an exact count: `at_least` sums those (and 1 for each other finding),
`at_most` sums all.
"""
import collections
import re
import sys

lines = open('%s/placement-hazards.%s' % (sys.argv[1], (sys.argv + ['1'])[2]), errors='replace')
cuts, commands, main = [], [], {}
findings = collections.defaultdict(set)
for line in lines:
    m = re.match(r'cuts=(\d+) commands=(\d+)', line)
    if m:
        cuts.append(int(m[1]))
        commands.append(int(m[2]))
        continue
    m = re.match(r'command=(\w+) record=(\d+)', line)
    if m:
        findings[m[1]].add(int(m[2]) - 1)
        if m[1] not in main:
            files = re.findall(r'/([\w.-]+\.cpp)[:<#]', line)
            if files:
                main[m[1]] = files[-1]
print('unit\tfindings\tat_least\tat_most')
rows = [(sum(cuts[i] for i in f), sum(cuts[i] if commands[i] == 1 else 1 for i in f), len(f), main.get(c, c[:10]))
        for c, f in findings.items()]
for most, least, n, name in sorted(rows, reverse=True):
    print('%s\t%d\t%d\t%d' % (name, n, least, most))
