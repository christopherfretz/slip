import json,shlex,subprocess
C='$BUILD/corpus/llvm'
for n in('id','pp','both'):
    F=set()
    for e in json.load(open(n+'.json')):
        a=[x for x in shlex.split(e['command']) if x!='-c' and not x.startswith('-W')]; i=a.index('-o'); a=a[:i]+a[i+2:]
        t=subprocess.run(a+['-MM','-MT','x'],cwd=e['directory'],capture_output=True,text=True).stdout
        F|={x for x in t.replace('\\\n',' ').split()[1:] if x.startswith(C+'/src/clang/') or x.startswith(C+'$BUILD/tools/clang/')}
    open(n+'.owned','w').write(' '.join('--owned '+x for x in sorted(F))); print(n,len(F))
