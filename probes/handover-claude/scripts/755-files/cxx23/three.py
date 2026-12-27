import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
fs=glob.glob(sys.argv[1]+f'/store/shards/*/verify.{2**63+int(sys.argv[2])}/*.shard')
f=lambda p:(p,json.loads(subprocess.run(['nice','$BUILD/755-scratch/slip-c-a893a508f4','dump',p],capture_output=True).stdout)['sections'])
with ThreadPoolExecutor(6) as e:
    for p,s in e.map(f,fs):
        v=s.get('verdict') or {}
        if v.get('kind')!='mismatch' or s.get('by_outcome'): continue
        m=[i['path'] for i in s['inputs'] if i['path'].endswith(('.cpp','.c','.cc'))]
        F=v['findings']; k=collections.Counter(x['kind'] for x in F)
        print('==',m[-1:] ,p[-40:],v.get('total'),dict(k),list(s))
        print(json.dumps((s.get('causes') or {}).get('not_waived'))[:900])
        for x in F:
            if 'ndeterminate' not in x['kind']: print('   ',json.dumps(x)[:700])
        names=(s.get('causes') or {}).get('names',[]); print(names)
        for x in (s.get('causes') or {}).get('findings',[]):
            c=names[x['cause']] if isinstance(x['cause'],int) else x['cause']
            if c not in('unaccounted substitution/unaccounted','unaccounted substitution/row-unresolved'): print('   C',c,json.dumps(F[x['finding']])[:420])
