# resolve.py <tree>: the resolutions of the merge of main into WP-622
import re,sys,subprocess
T=sys.argv[1]+'/'
H=re.compile(r'<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n',re.S)
def res(f,g):
    s=open(T+f).read(); n=len(H.findall(s)); s=H.sub(g,s); assert '<<<<<<<' not in s; open(T+f,'w').write(s); print(f,n)
ours=lambda m:m[1]
for f in ('crates/slip_model/src/digests.rs','crates/slip_model/tests/sections.rs')+tuple('crates/slip_model/tests/golden/'+x+'.json' for x in('owned-list','shard-digests-alt','shard-digests','shard-verdict')):
    s=open(T+f).read()
    for a,b in H.findall(s): assert a.replace('7','5')==b.replace('7','5'),(f,a,b)
    res(f,ours)
subprocess.run(['git','-C',T,'checkout','--ours','crates/slip_model/tests/golden/owned-list.bin'],check=True)
# spec: the scheme line is ours; both paragraphs, 5 before 7
res('spec/digest.md',lambda m:m[1] if 'Digests     :=' in m[1] else m[2]+'\n'+m[1])
# wp584: main's new test whole, then this package's comment of the C function's test
def w(m):
    k='/// WP-622: the image is published'
    return m[2][:m[2].index(k)]+m[1] if k in m[2] else m[1]
res('crates/slip_cli/tests/migrate_run/wp584_compilers.rs',w)
# verify_job: the homes and unit lists of this branch, then WP-610's body answers; `}` after the conflict closes the second
def v(m): return m[1]+'    }\n'+m[2]
res('crates/slip_cli/src/verify_job.rs',v)
if len(sys.argv)>2: subprocess.run(['tar','xf','$BUILD/622-scratch/pairs/p.tar','-C',T],check=True)
