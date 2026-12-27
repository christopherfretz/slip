# ch2.py <builds> <std> <n,...>: a chain in one file, and a second file that has nothing to do with it
import re,sys,subprocess,os,json,shutil
sys.argv=[sys.argv[0],*sys.argv[1:]]
s=open('$BUILD/755-scratch/look.py').read(); s=s[:s.index("only=re.compile")]
B=sys.argv[1].split(','); std=sys.argv[2]; N=[int(x) for x in sys.argv[3].split(',')]
exec(s)
S['look']='$BUILD/755-scratch/slip-look'
exec(run[:run.index("for std in")].replace("only=os.environ.get('ONLY')","only=None"))
for n in N:
  for b in B:
    d=f'$BUILD/755-scratch/w/ch2/{std}-{n}-{b}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
    h,t=chain(n); t=t.replace('int main()','int other();\nint main()').replace('+ v.v','+ v.v + other()')
    open(d+'/dep/d.h','w').write(h); open(d+'/own/a.cpp','w').write(t); open(d+'/own/b.cpp','w').write('namespace legacy { struct Far { int n = 4; }; }\nint other() { return legacy::Far{}.n; }\n')
    json.dump([{'directory':d,'file':d+'/own/'+f,'arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/'+f]} for f in('a.cpp','b.cpp')],open(d+'/cdb.json','w'))
    v=lambda:[subprocess.run([d+'/x']).returncode if subprocess.run([c,'-std='+std,'-I'+d,d+'/own/a.cpp',d+'/own/b.cpp','-o',d+'/x'],capture_output=True).returncode==0 else 'noc' for c in('clang++-19','g++-13','g++-14')]
    x=v(); subprocess.run([S[b],'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*M['engine']],cwd=d,env=env,capture_output=True)
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')); y=None
    if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); y=v()
    print(std,n,b,q.get('stop_reason'),x,'->',y,'files',re.findall(r'^\+\+\+ (\S+)',p,re.M),'stays',[(u[0]['reason'],len(u)) for z in find(q,'stays') for w in z for u in [w['units']]][-2:],flush=True)
