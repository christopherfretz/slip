import subprocess,os,re,shutil,json,sys,concurrent.futures as cf
W='$BUILD/702-scratch/dr'
def go(tag,d):
    e=d if os.path.exists(d+'/summary.json') else d+'/engine-0'; s=json.load(open(e+'/summary.json'))
    p=open(e+'/patch').read(); files=re.findall(r'^\+\+\+ (\S+)',p,re.M)
    post=f'{W}/{tag}'; shutil.rmtree(post,ignore_errors=True); shutil.copytree(e+'/src',post+'/a/src',symlinks=True)
    q=re.sub(r'^(---|\+\+\+) \S*/src/',r'\1 ',p,flags=re.M); open(post+'/p','w').write(q)
    r=subprocess.run(['patch','-s','-p0','-i',post+'/p'],cwd=post+'/a/src',capture_output=True,text=True)
    if r.returncode: print(r.stdout[:400])
    print('==',tag,s.get('stop_reason'),'files',len(files))
    out=[]
    def one(f):
        n=os.path.basename(f); v=[]
        # programs of one file or several with the prefix
        stem=re.sub(r'_m?\.cpp$|\.cpp$','',n)
        for dd in(e+'/src',post+'/a/src'):
            r=[]
            units=[dd+'/'+n] if not n.endswith('_m.cpp') else sorted(dd+'/'+x for x in os.listdir(dd) if x.startswith(stem) and x.endswith('.cpp'))
            for i,cc in enumerate(('clang++-19','g++-13','g++-14')):
                x=f'{post}/{n}.{i}.{len(v)}'
                c=subprocess.run([cc,'-std=c++23','-w',*units,'-o',x],capture_output=True,text=True)
                r.append(subprocess.run([x]).returncode if c.returncode==0 else 'no-build')
            v.append(r)
        return n,v
    with cf.ThreadPoolExecutor(4) as ex:
        for n,v in ex.map(one,files): print(n,v[0],'->',v[1],'' if v[0]==v[1] else '<<<<<<')
    def find(o):
        if isinstance(o,dict):
            if 'judged_control' in o and isinstance(o['judged_control'],dict): return o['judged_control']
            for v in o.values():
                r=find(v)
                if r: return r
    for k in [find(s)]:
        for st in (k or {}).get('stays',[]):
            us=st['units']; print(' stay',len(us),sorted({u['reason'] for u in us}), [u['name'] for u in us if u['reason'] in('lookup_apart','found_after_the_move')][:40])
        print(' unpublished', len((k or {}).get('unpublished',{}) and k['unpublished'].get('readers',[]) or []))
for a in sys.argv[1:]: t,d=a.split('='); go(t,d)
