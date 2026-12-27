"""usage: run.py <dir made by programs.py> <slip>   runs a migration and prints values, findings of verify and the places' outcome."""
import glob,json,os,shutil,subprocess,sys
W,B=os.path.abspath(sys.argv[1]),sys.argv[2]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d,cc,std):
    p=subprocess.run([cc,'-std='+std,'-O2','-w','-I'+d,d+'/m.cpp','-o',d+'.x'],capture_output=True,text=True)
    return subprocess.run([d+'.x']).returncode if p.returncode==0 else 'NC '+p.stderr[:160]
for n in sorted(os.listdir(W)):
  if not os.path.isdir(f'{W}/{n}/s'): continue
  for cc in('clang++-19','g++-13'):
    for std in('c++17','c++23'):
        r=f'{W}/{n}/s'; d=f'{W}/{n}/{cc}-{std}'; os.makedirs(d)
        json.dump([dict(directory=r,file='m.cpp',arguments=[cc,'-std='+std,'-O2','-I'+r,'-c','m.cpp'])],open(d+'/db','w'))
        p=subprocess.run([B,'migrate','run','--db',d+'/db','--from','old','--to','neu','--owned',r+'/m.cpp','--owned',r+'/loc.h','--readonly',r+'/dep','--closed-world','--placement-assumptions','--store',d+'/st','-j','1','--patch',d+'/p','--summary',d+'/q'],capture_output=True,text=True,env=env)
        new='refused'
        if os.path.exists(d+'/p') and os.path.getsize(d+'/p'):
            shutil.copytree(r,d+'/i'); t=open(d+'/p').read(); assert r+'/' in t; open(d+'/p1','w').write(t.replace(r+'/',''))
            subprocess.run(['patch','-s','-p0','-i',d+'/p1'],cwd=d+'/i',check=True,stdin=subprocess.DEVNULL); assert 'namespace neu' in open(d+'/i/loc.h').read(); new=val(d+'/i',cc,std)
        seen=set()
        for f in glob.glob(d+'/st/shards/**/*verify*',recursive=True)+glob.glob(d+'/st/shards/**/*.shard',recursive=True):
            o=subprocess.run([B,'dump',f],capture_output=True,text=True).stdout
            try: s=json.loads(o)['sections']
            except Exception: continue
            if 'verdict' not in s: continue
            v=s['verdict']; c={x['name']:x['value'] for x in s['counters'] if 'attempts_' in x['name']}
            seen.add(f"{v['kind']} {sorted({(g['kind'],g.get('name','')[:46]) for g in v.get('findings',[])})[:5]} {c}")
        print(n,cc,std,val(r,cc,std),'->',new,'| by hand',val(f'{W}/{n}/h',cc,std),'|',' || '.join(sorted(seen)),flush=True)
