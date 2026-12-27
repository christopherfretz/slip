"""pub.py <slip> <mode..>: programs through migrate run; before/after values with clang++-19, g++-13, g++-14."""
import json,os,pathlib,shutil,subprocess,sys
O=pathlib.Path('$BUILD/648-scratch/p/o'); SLIP=sys.argv[1]; MODES={'ord':[],'lad':['--site-ladders','--judge-rounds','10']}
if len(sys.argv)>2: SL2=sys.argv[2]; MODES['eng']=['--judged-control']
exec(open('$BUILD/648-scratch/p/progs.py').read())
env={k:v for k,v in os.environ.items() if 'JOBSERVER' not in k and 'MAKEFLAGS' not in k}; env['SLIP_HARNESS']='1'
def vals(d,std):
    r=[]
    for cc in('clang++-19','g++-13','g++-14'):
        x=d/'x'; p=subprocess.run([cc,'-std='+std,'-w','-I',str(d),*map(str,sorted(d.glob('*.cpp'))),'-o',str(x)],capture_output=True,text=True)
        if p.returncode: r.append(cc+' ERR '+([l for l in p.stderr.splitlines() if 'error' in l or 'undefined' in l] or ['?'])[0].split('/')[-1][:110]); continue
        r.append(cc+' '+str(subprocess.run([x]).returncode)); x.unlink()
    return r
for n,fs in P.items():
  for std in('c++20','c++23'):
    for m,o in MODES.items():
        r=O/f'{n}.{std[3:]}.{m}'; shutil.rmtree(r,True); s=r/'src'
        for f,t in fs.items(): (s/f).parent.mkdir(parents=True,exist_ok=True); (s/f).write_text(t)
        b=vals(s,std); mains=sorted(s.glob('*.cpp'))
        (r/'cdb.json').write_text(json.dumps([dict(directory=str(s),file=str(f),arguments=['/usr/bin/clang++-19','-std='+std,'-I'+str(s),'-c',str(f)]) for f in mains]))
        p=subprocess.run(['nice',SL2 if m=='eng' else SLIP,'migrate','run','--from','legacy','--to','acme','-j','1','--db',str(r/'cdb.json'),'--owned',str(s),*(['--readonly',str(s/'dep')] if (s/'dep').exists() else []),'--store',str(r/'ms'),'--patch',str(r/'patch'),'--vfs',str(r/'vfs'),'--declared',str(r/'declared'),'--summary',str(r/'summary'),'--relative-to',str(s),*o],env=env,capture_output=True,text=True)
        t=(r/'patch').read_text() if (r/'patch').exists() else ''; stop=json.loads((r/'summary').read_text()).get('stop_reason') if (r/'summary').exists() else (p.stdout+p.stderr)[-200:]
        if t:
            d=r/'post'; shutil.copytree(s,d); q=subprocess.run(['patch','-p0','-f'],input=t,text=True,capture_output=True,cwd=d); a=vals(d,std) if q.returncode==0 else 'PATCH '+q.stdout[:200]
        else: a='no patch'
        print(n,std,m,stop,'before',b if len({x.split(' ',1)[1] for x in b})>1 else b[0].split(' ',1)[1],'after',a if a=='no patch' or len({x.split(' ',1)[1] for x in a})>1 else a[0].split(' ',1)[1],flush=True)
        if t and n in SHOW and std=='c++20' and m=='ord': print(t)
