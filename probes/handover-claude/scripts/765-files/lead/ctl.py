import json,subprocess,re,shlex
S='$BUILD/corpus13gp/llvm/'; R='$BUILD/755-scratch/cmpclos/image2/'
e=[x for x in json.load(open('$BUILD/755-scratch/db13gp-closure-all.json')) if x['file'].endswith('/Support/JSONTest.cpp')][0]
a=e.get('arguments') or shlex.split(e['command']); b=[];i=0
while i<len(a):
    if a[i]=='-o': i+=2; continue
    if a[i]!='-c' and not a[i].startswith('--gcc-install-dir'): b.append(a[i])
    i+=1
b[0]='g++-13'
def pp(x,o):
    r=subprocess.run(x+['-E'],cwd=e['directory'],capture_output=True,text=True); assert r.returncode==0,r.stderr[:300]; open(o,'w').write(r.stdout); return r.stdout
src=pp(b,'src.ii'); img=pp([x.replace(S,R) for x in b],'img.ii').replace(R,S); open('img.ii','w').write(img)
ren='\n'.join(l if l.startswith('#') else re.sub(r'\bllvm\b','mason',l) for l in src.split('\n')); open('ren.ii','w').write(ren)
flags=[x for x in b[1:] if not x.startswith(('-I','-D','-isystem')) and not x.endswith('.cpp')]; print(flags)
P=[(n,subprocess.Popen(['g++-13']+flags+['-fno-lifetime-dse','-x','c++-cpp-output','-S',n+'.ii','-o',n+'.s'],stderr=subprocess.PIPE,text=True)) for n in('src','ren','img')]
for n,p in P: er=p.communicate()[1]; print(n,p.returncode,er[:300])
