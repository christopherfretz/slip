#!/usr/bin/env python3
# two.py <program dir> [standards] [modes]: `migrate run` legacy => acme of every .cpp in the dir (dep/ read-only)
# with main's binary and the port's; prints end, movers, findings, patch, and the value of the program before and
# after with g++ 13, g++ 14 and clang 19. A program that differs between the two binaries is marked.
import json,os,re,shutil,subprocess as S,sys,tempfile
B={'main':'$BUILD/results/slip-main-778508034c','port':'$BUILD/802-scratch/bin/slip-802trial'}
M={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders'],'ladders20':['--site-ladders','--judge-rounds','20'],'engine0':['--judged-control'],'ordinary':[]}
E={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; E['SLIP_HARNESS']='1'
C=['g++-13','g++-14','clang++-19']
def val(d,mains,std):
    r=[]
    for c in C:
        if S.run([c,'--version'],capture_output=True).returncode: continue
        q=S.run([c,'-std='+std,'-w','-I'+d]+[d+'/'+m for m in mains]+['-o',d+'/x.out'],capture_output=True,text=True)
        r.append(str(S.run([d+'/x.out']).returncode) if q.returncode==0 else 'no('+next((l.split('error: ')[-1][:60] for l in q.stderr.splitlines() if 'error' in l),'')+')')
    return ' '.join(r)
src=os.path.abspath(sys.argv[1]); stds=(sys.argv[2] if len(sys.argv)>2 else 'c++17,c++20,c++23').split(','); modes=(sys.argv[3] if len(sys.argv)>3 else 'engine,ladders').split(',')
seen=set()
for std in stds:
    for mode in modes:
        ends={}
        for b,exe in B.items():
            w=tempfile.mkdtemp(prefix='two-802-'); s=w+'/src'; shutil.copytree(src,s); os.makedirs(s+'/dep',exist_ok=True)
            mains=[f for f in sorted(os.listdir(s)) if f.endswith('.cpp')]
            json.dump([{'directory':s,'file':f,'arguments':['/usr/bin/clang++-19','-std='+std,'-I',s,'-c',f]} for f in mains],open(s+'/cdb.json','w'))
            q=S.run([exe,'migrate','run','--from','legacy','--to','acme','-j','1','--db',s+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',w+'/st','--patch',w+'/p','--vfs',w+'/v','--declared',w+'/d','--summary',w+'/s.json','--relative-to',s]+M[mode],env=E,capture_output=True,text=True)
            j=json.load(open(w+'/s.json')) if os.path.exists(w+'/s.json') else {}
            p=open(w+'/p').read() if os.path.exists(w+'/p') else ''
            old=val(s,mains,std); new=''
            if p:
                i=w+'/img'; shutil.copytree(s,i); r=S.run(['patch','-s','-p0'],input=p,text=True,cwd=i,capture_output=True); new=val(i,mains,std)+(' PATCH FAILED' if r.returncode else '')
            why=sorted(set(re.sub(re.escape(w)+r'/src/','',l)[:170] for l in (q.stdout+q.stderr).splitlines() if re.search(r'^(stays|rejected)|finding',l)))
            why=[l for l in why if 'finding' in l or 'stays' in l]
            ends[b]=(j.get('stop_reason'),p,new); d=w+'/rounds'
            key=(b,p,j.get('stop_reason'),tuple(why),old,new)
            print(f"[{std} {mode} {b}] {j.get('stop_reason')} | before {old} | after {new or '(nothing published)'} | {w}")
            if key not in seen:
                seen.add(key)
                for l in why: print('    ',l)
                for l in p.splitlines(): print('      ',l)
        if ends['main']!=ends['port']: print(f'  *** DIFFERENT {std} {mode}')
