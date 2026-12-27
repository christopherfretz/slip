import sys,os,json,subprocess,shutil
sys.path.insert(0,'$NOTES/625-files'); sys.dont_write_bytecode=True
from cases import CASES
B=sys.argv[1]; O='$BUILD/625-scratch/twin'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def r(*a):
    p=subprocess.run(a,capture_output=True,text=True,env=env); return p
def val(d,tus):
    o=[]
    for cc in('clang++-19','g++-14'):
        p=r(cc,'-std=c++20','-w','-I'+d,'-o',d+'/../prog',*[d+'/'+t for t in tus])
        o.append('NOBUILD' if p.returncode else str(r(d+'/../prog').returncode))
    return '/'.join(o)
for name,edits in {
 'n-over-more':[('own.h','namespace legacy { inline int f(int) { return 2; } inline int g() { return 5; } }','namespace acme { inline int f(int) { return 2; } inline int g() { return 5; } }')],
 'nt-other-comment':[('own0.h','namespace legacy::in {','namespace acme::in {'),('own.h','namespace legacy {','namespace acme {')],
 'nt-other-macro':[('own0.h','namespace legacy::in {','namespace acme::in {')],
 'nt-none-enum':[('own0.h','namespace legacy {','namespace acme {')],
}.items():
    w=f'{O}/{name}'; shutil.rmtree(w,ignore_errors=True); src=w+'/src'
    for f,t in CASES[name]['files'].items():
        os.makedirs(os.path.dirname(f'{src}/{f}'),exist_ok=True); open(f'{src}/{f}','w').write(t)
    tus=[f for f in CASES[name]['files'] if f.endswith('.cpp')]
    json.dump([{'directory':src,'file':f'{src}/{t}','arguments':['clang++-19','-std=c++20','-I'+src,'-c',f'{src}/{t}']} for t in tus],open(src+'/compile_commands.json','w'))
    db=src+'/compile_commands.json'
    p=r(B,'migrate','run','--from','legacy','--to','acme','-j','1','--db',db,'--owned',src,'--readonly',src+'/dep','--store',w+'/store','--summary',w+'/s.json','--relative-to',src,'--patch',w+'/p.patch','--declared',w+'/declared.decl')
    img=w+'/image'; shutil.copytree(src,img); q=subprocess.run(['patch','-p0','-s','-d',img],input=open(w+'/p.patch').read(),text=True,capture_output=True)
    def verify(tag):
        st=w+'/st-'+tag; p=r(B,'parse','-j','1','--db',db,'--store',st,'--owned',src,'--readonly',src+'/dep'); plan=[l for l in p.stdout.splitlines() if l.startswith('plan ')][0][5:].strip()
        p=r(B,'verify','--plan',plan,'--findings','20','-j','1','--store',st,'--declared',w+'/declared.decl','--root',src,'--post',img,'--report',w+f'/{tag}.json')
        j=json.load(open(w+f'/{tag}.json')); g=[(x.get('kind'),x.get('name')) for x in (j.get('findings')or{}).get('groups',[])]
        print(name,tag,'values',val(src,tus),'->',val(img,tus),j.get('verdict'),{k:v for k,v in j['observers'].items() if v},g[:8],'exit',p.returncode,flush=True)
    verify('right')
    for f,a,b in edits:
        t=open(CASES and f'{src}/{f}').read(); assert a in t,(name,f); open(f'{img}/{f}','w').write(t.replace(a,b))
    if name=='n-over-more':
        open(f'{img}/m.cpp','w').write(open(f'{src}/m.cpp').read().replace('legacy::g()','acme::g()'))
    if name in('nt-other-comment','nt-none-enum'):
        open(f'{img}/m.cpp','w').write(open(f'{src}/m.cpp').read().replace('legacy::g()','acme::g()'))
        t=open(f'{src}/own.h').read(); open(f'{img}/own.h','w').write(t.replace('namespace legacy {','namespace acme {'))
    verify('wrong')
