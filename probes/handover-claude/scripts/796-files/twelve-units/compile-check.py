import re,os,json,subprocess,shutil
R='$BUILD/corpus/llvm/'; t=open('$BUILD/f7/dt/sB/p').read(); W='$BUILD/f7/sbv/tree/'
files=[m.split('\t')[0].split()[0] for m in re.findall(r'(?m)^\+\+\+ (.*)$',t)]
roots=[]
for f in files:
    g=f[2:] if f.startswith('b/') else f
    os.makedirs(os.path.dirname(W+g),exist_ok=True); shutil.copy(R+g,W+g); roots.append({'type':'file','name':R+g,'external-contents':W+g})
strip='-p1' if files[0].startswith('b/') else '-p0'
print(subprocess.run(['patch',strip,'-s'],cwd=W,input=t,text=True,capture_output=True))
json.dump({'version':0,'use-external-names':False,'roots':roots},open('$BUILD/f7/sbv/o.yaml','w'))
for e in json.load(open('$BUILD/f7/ds.json')):
    a=e.get('arguments') or __import__('shlex').split(e['command'])
    a=[x for i,x in enumerate(a) if x!='-c' and x!='-o' and a[i-1]!='-o']
    p=subprocess.run(['clang++-19',*a[1:],'-w','-fsyntax-only','-ivfsoverlay','$BUILD/f7/sbv/o.yaml'],cwd=e['directory'],capture_output=True,text=True)
    print(e['file'].split('/')[-1],p.returncode,p.stderr[:200],flush=True)
