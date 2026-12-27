"""User time and peak memory of a run, base against head (both debug builds), on large files. cost.py <base> <head> [runs] [programs] [lad]"""
import json,os,pathlib,resource,shutil,subprocess,sys
W=pathlib.Path('$BUILD/577-scratch/cost'+('-lad' if 'lad' in sys.argv else '')); N=1500
plain='namespace legacy {\n'+''.join(f'struct A{i} {{ int v = {i%7}; int f() const {{ return v; }} }};\ninline int g{i}(A{i} a) {{ return a.f(); }}\n' for i in range(N))+'}\nint main() { return legacy::g5(legacy::A5{}); }\n'
inner='namespace legacy {\ntemplate <class T> struct V { int n = 1; };\n'+''.join(f'struct A{i} {{ int v = {i%7}; }};\ntemplate <> struct V<A{i}> {{ int n = 5; }};\n' for i in range(N))+'}\nint main() { return legacy::V<legacy::A5>{}.n; }\n'
outer='namespace legacy {\ntemplate <class T> struct V { int n = 1; };\n'+''.join(f'struct A{i} {{ int v = {i%7}; }};\n' for i in range(N))+'}\n'+''.join(f'template <> struct legacy::V<legacy::A{i}> {{ int n = 5; }};\n' for i in range(N))+'int main() { return legacy::V<legacy::A5>{}.n; }\n'
def one(b,n,t):
    d=W/n; shutil.rmtree(d,ignore_errors=True); s=d/'src'; s.mkdir(parents=True); (s/'m.cpp').write_text(t)
    (s/'compile_commands.json').write_text(json.dumps([{"directory":str(s),"file":str(s/'m.cpp'),"arguments":["clang++-19","-std=c++23","-c",str(s/'m.cpp')]}]))
    c=[b,'migrate','run','--from','legacy','--to','acme','-j','1','--db',s/'compile_commands.json','--owned',s,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--rounds-dir',d/'rd','--relative-to',s]+(['--site-ladders','--judge-rounds','10'] if 'lad' in sys.argv else [])
    p=subprocess.Popen(['nice','-n','10','/usr/bin/time','-f','%U %M']+[str(x) for x in c],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True,env=dict(os.environ,SLIP_HARNESS='1'))
    e=p.communicate()[1].strip().splitlines(); u,m=e[-1].split(); z=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}
    return float(u),int(m)//1024,p.returncode,(z.get('stayer_census') or {}).get('movers')
R=int(sys.argv[3]) if len(sys.argv)>3 else 3
ONLY=sys.argv[4].split(',') if len(sys.argv)>4 else ['plain','inside','outside']
for n,t in(('plain',plain),('inside',inner),('outside',outer)):
    if n not in ONLY: continue
    r={k:[] for k in('base','head')}
    for i in range(R):
        for k,b in(('base',sys.argv[1]),('head',sys.argv[2])): r[k].append(one(b,n,t))
    for k in r: print(n,k,'user s',sorted(x[0] for x in r[k]),'MiB',max(x[1] for x in r[k]),'exit',r[k][0][2],'moved',r[k][0][3],flush=True)
