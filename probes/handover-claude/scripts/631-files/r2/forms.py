import sys,subprocess,os,json,shutil
sys.path.insert(0,'$NOTES/619-files'); sys.dont_write_bytecode=True
import inner8
S='$BUILD/target/472f/debug/slip'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
forms={c:inner8.P[f'{c}-n-sm-wrong'] for c in inner8.CAR}
a,b=forms['direct']; forms['no-last']=(a,b.replace('int z = sizeof(K<int>);\n',''))
for c,(dep,own) in forms.items():
    d=f'$BUILD/631r/forms/{c}'
    if os.path.isdir(d): shutil.rmtree(d)
    os.makedirs(d+'/src'); pre=dep+own; post=pre.replace('namespace legacy','namespace acme').replace('legacy::','acme::')
    open(d+'/src/m.cpp','w').write(pre); open(d+'/post.cpp','w').write(post)
    for std in 'c++17','c++20','c++23':
        if std=='c++17' and c.startswith('conc'): continue
        row=[]
        for cc in 'clang++-19','g++-13','g++-14':
            for o in '-O0','-O2':
                v=[]
                for f in d+'/src/m.cpp',d+'/post.cpp':
                    e=d+'/a.out'; subprocess.run([cc,'-std='+std,o,'-w',f,'-o',e],check=True); v.append(str(subprocess.run([e]).returncode))
                row.append('->'.join(v))
        json.dump([dict(directory=d+'/src',file=d+'/src/m.cpp',command=f'clang++-19 -std={std} -c m.cpp')],open(d+'/cdb.json','w'))
        out=[]
        for mode in [],['--judge-rounds','10'],['--site-ladders','--judge-rounds','10']:
            if os.path.isdir(d+'/st'): shutil.rmtree(d+'/st')
            r=subprocess.run([S,'migrate','run','-j','1','--from','legacy','--to','acme','--db',d+'/cdb.json','--owned',d+'/src','--store',d+'/st','--summary',d+'/s.json','--patch',d+'/p']+mode,capture_output=True,text=True,env=env)
            s=json.load(open(d+'/s.json')) if r.returncode==0 else {'stop_reason':r.stderr[-200:]}
            na=s.get('not_accepted'); 
            out.append(s['stop_reason']+(f" {na['readers'][0]['reason'].get('kind')}" if na and na.get('readers') else '')+(' PUBLISHED' if open(d+'/p').read() else ''))
        print(c,std,set(row),out,flush=True)
