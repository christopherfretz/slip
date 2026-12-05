"""sample.py <head.tsv> <out-keys>: every WP-4467/WP-4468 row plus a spread over every new axis value."""
import random, sys, collections
random.seed(285)
rows = [l.rstrip('\n').split('\t') for l in open(sys.argv[1]) if not l.startswith('#') and not l.startswith('shape\t')]
legacy_sp = {'gnu','cxxgnu','cxxclang','pragma'}
legacy_ent = {'fn','var','rec','enr','ns'} | {e for e in ['mfpvar','mfpsm','mfpfield','mfpparam','mfptd','mfpalias','mfplocal']}
pick = {r[0] for r in rows if r[9] in ('WP-4467','WP-4468')}
by = collections.defaultdict(list)
for r in rows:
    f, s, e, p, t = r[0].split('-')
    by[('sp', s)].append(r[0]); by[('ep', e + '-' + p)].append(r[0]); by[('fam', f)].append(r[0]); by[('owner', r[9])].append(r[0])
for k, keys in sorted(by.items()):
    new_axis = (k[0] == 'sp' and k[1] not in legacy_sp) or (k[0] == 'ep' and k[1].split('-')[0] not in legacy_ent) or (k[0] == 'fam' and k[1] == 'obs') or k[0] == 'owner'
    n = 8 if new_axis else 3
    pick.update(random.sample(keys, min(n, len(keys))))
open(sys.argv[2], 'w').write('\n'.join(sorted(pick)) + '\n')
print(len(pick))
