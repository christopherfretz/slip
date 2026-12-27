# OUT=<output of macro_argument.py> SLIP=<slip binary> macro_argument_hand.py <engine run>...: writes the missing qualifier into the engine's rejected image by hand and asks verify
import sys,os,glob,json,subprocess,io,contextlib,shutil,re
here=os.environ['OUT']
exe=os.environ['SLIP']
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
for v in sys.argv[1:]:
    d=f'{here}/{v}'; std=re.search(r'c\+\+\d\d',v)[0]
    plan=glob.glob(d+'/st/plans/*.plan')[0].split('/')[-1][:-5]; decl=sorted(glob.glob(d+'/st/declared/*'),key=os.path.getmtime)[0]
    for edit in (False,True):
        img=f'{d}/img{int(edit)}'; shutil.rmtree(img,ignore_errors=True); shutil.copytree(d+'/src',img)
        for c in glob.glob(d+'/st/blobs/**',recursive=True):
            if not os.path.isfile(c): continue
            x=open(c,'rb').read()
            if b'acme' not in x or x.startswith(b'SLIP'): continue
            n='j.h' if x.startswith(b'#pragma') else 'm.cpp' if b'int main' in x else 'j.cpp'; open(img+'/'+n,'wb').write(x); None
        t=open(img+'/j.h').read()
        if edit: t=t.replace('W(ok(v))','W(::acme::js::ok(v))'); open(img+'/j.h','w').write(t)
        if not edit:
            q=subprocess.run([exe,'parse','--plan',plan,'--owned',d+'/src','--readonly',d+'/dep','--store',d+'/st','-j','2'],capture_output=True,text=True,env=env); print('  parse',q.returncode,(q.stdout+q.stderr)[-200:].replace('\n',' | '))
        r=subprocess.run([exe,'verify','--plan',plan,'--round','900' if edit else '901','--declared',decl,'--root',d+'/src','--post',img,'--store',d+'/st','-j','2','--report',img+'.json'],capture_output=True,text=True,env=env)
        b=[]
        for cc in('g++-13','/usr/bin/clang++-19'):
            q=subprocess.run([cc,'-std='+std,'-I../dep','m.cpp','j.cpp','-o','../y'],cwd=img,capture_output=True); b.append(subprocess.run([d+'/y']).returncode if q.returncode==0 else 'no-build')
        print(v,'by hand' if edit else 'as made','verify exit',r.returncode,'values',b,(r.stdout+r.stderr).strip().replace('\n',' | ')[-420:],flush=True)
