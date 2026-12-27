#!/usr/bin/env python3
"""values.py [case ...]: the values of the programs before and after the move, with SLIP_NEW.

Runs each case at C++20 and C++23 with a g++-13 database in all modes, and with a clang++-19
database in the judged engine. Builds the source and the published image with both compilers.
A line that ends in WRONG has an image that does not build or that returns another value. Exits 1 if there is one.
"""
import shutil,sys
import programs as p
CC = ('g++-13', 'clang++-19')
wrong = 0
for case in sys.argv[1:] or list(p.S):
    for std in ('c++20', 'c++23'):
        src = f'{p.work()}/source-{std}-{case}'
        shutil.rmtree(src, ignore_errors=True)
        us, _ = p.write(case, src)
        before = {cc: p.value(cc, std, us, src, src + '/x') for cc in CC}
        for driver in CC:
            for mode in p.M if driver == 'g++-13' else ('eng',):
                d, published, us, line = p.go('new', case, mode, std, driver)
                after = {cc: p.value(cc, std, us, d + '/s', d + '/x') for cc in CC} if published else {}
                bad = any(v != before[cc] or v.startswith('NOBUILD') for cc, v in after.items())
                wrong += bad
                print(driver, std, line, *(f'{cc}={before[cc]}->{after.get(cc, "-")}' for cc in CC), *(['WRONG'] if bad else []), flush=True)
print(f'{wrong} wrong')
sys.exit(1 if wrong else 0)
