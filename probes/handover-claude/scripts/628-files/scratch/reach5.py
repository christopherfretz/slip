import sys,os
sys.argv=['f1.py','$BUILD/628-scratch/slip-reach2','$BUILD/628-scratch/reach5','2']
exec(open('$BUILD/628-scratch/f1.py').read().split("new=[c for c")[0])
one('b_det',P.CE+f'int main() {{ int z[{P.K}]; return int(sizeof z / sizeof z[0]) - 1; }}')
one('t_vla',f'template <class T> int g(T) {{ int a[{E}]; a[0] = 0; return int(sizeof a / sizeof a[0]) - 1 + a[0]; }}\nint main() {{ return g(0); }}')
import json
for n in ['b_det','vlasize','cboundindet','ctargindet','F_other','F_decl','F_vlasize','decltype','u_nsdecltype','u_alias','u_trail','u_noexcept','noex2','szta','szbound','szboundloc','t_vla']:
  for s in ('c++17','c++20','c++23'):
    f=f'$BUILD/628-scratch/reach5/{n}-{s}.reach'
    if os.path.exists(f): os.remove(f)
    P.env['SLIP_PROBE_FILE']=f
    try: r=P.go(n,s,False)
    except Exception as e: r='ERR '+repr(e)[:200]
    print(n,s,r.split('refusal_free')[-1][:60])
    j=json.load(open(f'$BUILD/628-scratch/reach5/{n}-{s}-o/summary.json')).get('strings') if 'ERR' not in r else None
    print('   strings.unknown =',j and j.get('unknown'),'listed',j and [x['name'] for x in j['listed']])
    if os.path.exists(f):
        for l in dict.fromkeys(open(f).read().splitlines()): print('   ',l[:300])
    sys.stdout.flush()
