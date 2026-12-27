# run.py: run(name, files, readonly={}, policy='', ...) in three modes, values with three compilers
import os,subprocess,json,shutil,sys
S='$BUILD/757-scratch/'; BIN=os.environ.get('SLIP','$BUILD/724-scratch/bin/slip-726f-d6f4dcc63c')
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'; env['SLIP_REQUAL_CENSUS']='1'
MODES={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','40'],'ordinary':['--judge-rounds','40']}
CC=('clang++-19','g++-13','g++-14')
def image(d):
    shutil.rmtree(d+'/img',ignore_errors=True); shutil.copytree(d+'/w',d+'/img'); n=0
    def go(x,pre=''):
        nonlocal n
        if isinstance(x,list): [go(y,pre) for y in x]
        elif isinstance(x,dict):
            q=os.path.join(pre,x.get('name',''))
            if 'external-contents' in x: shutil.copy(x['external-contents'],d+'/img/'+os.path.relpath(q,d+'/w')); n+=1
            go(x.get('contents',[]),q); go(x.get('roots',[]),q)
    go(json.load(open(d+'/vfs.json'))); return n
def value(cc,std,r,units):
    o=r+'/prog'; q=subprocess.run([cc,'-std='+std,'-w','-I',r+'/dep','-I',r+'/src']+[f'{r}/src/{u}' for u in units]+['-o',o],capture_output=True,text=True)
    if q.returncode:
        e=[l for l in q.stderr.splitlines() if 'error' in l]; return 'refused: '+(e[0].replace(r,'') if e else q.stderr[:200])
    return subprocess.run([o]).returncode
def run(name,src,dep={},policy='',assume=True,modes=MODES,stds=('c++17','c++20','c++23'),show=('c++20',),detail=True,closed=True):
    units=[f for f in src if f.endswith('.cpp')]; out={}
    for std in stds:
        for m in modes:
            d=f'{S}seeds/{name}/{std}-{m}'; shutil.rmtree(d,ignore_errors=True)
            for sub,F in(('src',src),('dep',dep)):
                os.makedirs(f'{d}/w/{sub}')
                for f,t in F.items(): open(f'{d}/w/{sub}/{f}','w').write(t)
            w=d+'/w'; open(d+'/policy','w').write(policy)
            json.dump([{'directory':w,'file':f'{w}/src/{u}','arguments':['clang++-19','-std='+std,'-I',w+'/dep','-I',w+'/src','-c',f'{w}/src/{u}']} for u in units],open(d+'/db.json','w'))
            r=subprocess.run(['nice','-n','10',BIN,'migrate','run','--from','legacy','--to','acme','-j','1',*(['--closed-world'] if closed else []),*(['--placement-assumptions'] if assume else []),*MODES[m],'--db',d+'/db.json','--policy',d+'/policy','--owned',w+'/src','--readonly',w+'/dep','--store',d+'/store','--summary',d+'/summary.json','--patch',d+'/final.patch','--vfs',d+'/vfs.json','--declared',d+'/declared'],capture_output=True,text=True,env=env)
            if not os.path.exists(d+'/summary.json'): print(name,std,m,'rc',r.returncode,'NO SUMMARY',(r.stderr or r.stdout)[-400:]); continue
            s=json.load(open(d+'/summary.json')); c=((s['rounds'][0].get('site_ladders') or {}).get('judged_control') or {}) if s['rounds'] else {}
            own=s['stayer_census']; why='; '.join(sorted(f"{x['name'].replace('legacy::','')}={x['rule']}{('/'+x['cause']) if x.get('cause') else ''}" for x in own.get('rows',[])))
            p=os.path.getsize(d+'/final.patch') if os.path.exists(d+'/final.patch') else 0
            src0=[value(k,std,w,units) for k in CC]; n=image(d) if p else 0; img=[value(k,std,d+'/img',units) for k in CC] if p else '-'
            bad=p and img!=src0
            print(name,std,m,'rc',r.returncode,s['stop_reason'],'moved',own['movers'],'of',own['movers']+own['stayers'],'| judged',c.get('judgments'),'stays',[(x['judgments'],sorted((u['name'] or '?').replace('legacy::','')+':'+u['reason'] for u in x['units'])) for x in c.get('stays') or []] if detail else len(c.get('stays') or []),'| values',src0,'->',img,'<<<<< WRONG' if bad else '')
            if std in show:
                print('    stayers:',why); [print('    ',l.replace(d,'')) for l in r.stdout.splitlines() if l.startswith('not written')]
                if p: print('    '+open(d+'/final.patch').read().replace('\n','\n    '))
            out[std,m]=(s,c)
    return out
