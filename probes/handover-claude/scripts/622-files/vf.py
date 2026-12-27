"""vf.py <binary> <cases.txt> [std]: as wp622_homes.rs `cases`, prints the verdict beside the values of both images."""
import sys,os,subprocess,json,shutil,re
B,F=sys.argv[1:3]; std=sys.argv[3] if len(sys.argv)>3 else 'c++20'
def sh(c,**k): return subprocess.run(c,capture_output=True,text=True,**k)
def val(root):
    o=[]
    for cc in('clang++-19','g++-13','g++-14'):
        for O in('-O0','-O2'):
            r=sh([cc,'-std='+std,O,'-w','-I'+root,'-o','$BUILD/lead718/ch/vf/prog',root+'/a.cpp'])
            o.append(str(sh(['$BUILD/lead718/ch/vf/prog']).returncode) if r.returncode==0 else 'NO('+([l for l in r.stderr.splitlines() if 'error' in l or 'undefined' in l] or ['?'])[0][-60:]+')')
    return ' '.join(o)
for i,c in enumerate(open(F).read().split('=== ')[1:]):
    h,*fs=c.split('--- '); n=h.split('\n')[0]; fs=dict(f.split('\n',1) for f in fs)
    w=f'$BUILD/lead718/ch/vf/c{i}'; shutil.rmtree(w,ignore_errors=True); os.makedirs(w+'/s/dep'); os.makedirs(w+'/post/dep')
    for s in('s','post'):
        if 'dep' in fs: open(f'{w}/{s}/dep/d.h','w').write(fs['dep'])
        if 'own' in fs: open(f'{w}/{s}/own.h','w').write(fs['own'])
        if s+'own' in fs: open(f'{w}/{s}/own.h','w').write(fs[s+'own'])
    open(w+'/s/a.cpp','w').write(fs['pre']); open(w+'/post/a.cpp','w').write(fs['post']); open(w+'/rule.txt','w').write(fs['rule'])
    json.dump([{'directory':w+'/s','file':'a.cpp','arguments':['clang++-19','-std='+std,'-I.','-c','a.cpp']}],open(w+'/cdb.json','w'))
    p=sh([B,'parse','--db',w+'/cdb.json','--store',w+'/st','--owned',w+'/s','--readonly',w+'/s/dep','-j','1'])
    pl=[l[5:] for l in p.stdout.splitlines() if l.startswith('plan ')]
    if not pl: print(n,'NO PLAN',p.stderr[-300:]); continue
    img=['--root',w+'/s','--post',w+'/post']
    d=sh([B,'declare','--plan',pl[0],'--store',w+'/st','--from',w+'/rule.txt','--out',w+'/d.decl','--owned',w+'/s','--readonly',w+'/s/dep']+img)
    if d.returncode: print(n,'DECLARE',d.stdout[-300:],d.stderr[-600:]); continue
    v=sh([B,'verify','--plan',pl[0],'--store',w+'/st','--declared',w+'/d.decl','-j','1','--findings','20']+img)
    L=v.stdout.splitlines()
    print(n,'|',L[-1] if L else v.stderr[-300:],'|',[l for l in L if l.split(' ')[0] in('finding','stale','direct','kept_via','agreement')][:5],'|',val(w+'/s'),'->',val(w+'/post'))
