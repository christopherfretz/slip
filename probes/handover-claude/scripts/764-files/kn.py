import glob,os,re,subprocess as sp,collections
B='$BUILD/764-scratch'; K='$BUILD/764-scratch/kiln-pin'
C=collections.Counter()
def syms(cmd,f,inc):
    o=B+'/kn.o'; r=sp.run(cmd+['-std=c++20','-w','-I'+inc,'-c',f,'-o',o],capture_output=True,text=True)
    if r.returncode: return 'ERR '+(r.stdout+r.stderr)[:160].replace('\n',' ')
    return sorted({l.split()[-1] for l in sp.run(['nm',o],capture_output=True,text=True).stdout.splitlines() if re.search('kas|has|Has',l)})
for d in sorted(glob.glob(B+'/f20-?/*-20-ordinary')+glob.glob(B+'/w20/type-*')+glob.glob(B+'/oth/*-ordinary')+glob.glob(B+'/mac20/enable*')):
    if not os.path.isdir(d+'/pre'): continue
    for lv in('19','22'):
        res={}
        for t in('pre','src'):
            for u in'mb':
                k=syms([K,'-fclang-compat='+lv],f'{d}/{t}/{u}.cpp',f'{d}/{t}'); c=syms(['clang++-'+lv],f'{d}/{t}/{u}.cpp',f'{d}/{t}')
                res[t,u]=k; C['units',lv]+=1; C['equal',lv]+=k==c
                if k!=c: print('DIFF',lv,d[len(B)+1:],t,u,'\n   kiln ',k,'\n   clang',c)
        kas=lambda t,u:[s for s in res[t,u] if re.search(r'3kas|4Skas',s) and '_ZZ' not in s and 'ZGV' not in s]
        if isinstance(res['src','m'],list): C['two symbols after',lv]+=set(kas('src','m'))!=set(kas('src','b')); C['two symbols before',lv]+=set(kas('pre','m'))!=set(kas('pre','b')); C['programs',lv]+=1
print(dict(C))
