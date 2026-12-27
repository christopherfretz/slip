#!/usr/bin/python3 -IS
"""cc.py <bin> <test> <loc> <real clang> args...: run clang as asked, then g++-13 / g++-14 on the same command; log one JSON line."""
import sys,os,subprocess,time,json,resource,re,shutil,tempfile,hashlib
CFG=dict(l.split('=',1) for l in open('$BUILD/648-scratch/shim/cfg').read().split())
LOG=CFG['log']; GS=[g for g in CFG['gcc'].split(',') if g]
BIN,TEST,LOC,CLANG=sys.argv[1:5]; A=sys.argv[5:]
def run(cmd,inp=None,env=None):
    r0=resource.getrusage(resource.RUSAGE_CHILDREN); t=time.time()
    p=subprocess.run(cmd,input=inp,stdin=None if inp is not None else subprocess.DEVNULL,capture_output=True,env=env)
    r=resource.getrusage(resource.RUSAGE_CHILDREN)
    return p,round(time.time()-t,3),round(r.ru_utime+r.ru_stime-r0.ru_utime-r0.ru_stime,3)
inp=sys.stdin.buffer.read() if '-' in A else None
p,w,c=run([CLANG,*A],inp)
rec=dict(kind='cc',bin=BIN,test=TEST,loc=LOC,args=A,cwd=os.getcwd(),clang=dict(rc=p.returncode,wall=w,cpu=c))
if p.returncode: rec['clang']['err']=p.stderr.decode(errors='replace')[:600]
info=any(a in('--version','-v','-###','-print-resource-dir','-dumpmachine','-ast-dump=json') or a.startswith(('-print-','-emit-','-ast-','--help')) for a in A) or '-emit-llvm' in A
def translate(g,tmp):
    out=[];i=0;vfs=None;o=None
    while i<len(A):
        a=A[i]
        if a in('--no-default-config','-fno-crash-diagnostics','-fuse-ld=lld') or a.startswith(('-ferror-limit','--gcc-install-dir','-fno-caret','-fdiagnostics-print','-Werror=inline-namespace-reopened','-fclang-abi-compat','-fno-color-diag','-ftemplate-backtrace-limit=','-fno-diagnostics-show-option','--config-')): pass
        elif a=='-Wno-everything': out.append('-w')
        elif a=='-Werror=macro-redefined': out.append('-Werror')
        elif a in('-std=c23','-std=c++2c','-std=c++26') and g[:2]=='13': out+=['-std='+{'-std=c23':'c2x'}.get(a,'c++23')]; rec['std_down']=1
        elif a in('-xc++-module',): out+=['-fmodules-ts','-x','c++']
        elif a=='-x' and A[i+1]=='c++-module': out+=['-fmodules-ts','-x','c++']; i+=1
        elif a in('-ivfsoverlay','-vfsoverlay'): vfs=A[i+1]; i+=1
        elif a.startswith('-ivfsoverlay'): vfs=a[len('-ivfsoverlay'):].lstrip('=')
        elif a=='-o': o=A[i+1]; i+=1; out+=['-o',o+'.'+g]
        elif a=='-Xclang': out.append('-Xclang'); 
        elif not a.startswith('-') and os.path.exists(a+'.'+g): out.append(a+'.'+g)
        else: out.append(a)
        i+=1
    compile_only=any(x in('-c','-S','-E','-fsyntax-only','-M','-MM') for x in out)
    if o is None and not compile_only: out+=['-o','a.out.'+g]; o='a.out'
    if vfs:
        M={}
        def walk(e,pre=''):
            n=os.path.join(pre,e['name']) if pre else e['name']
            if e.get('type')=='directory' or 'contents' in e:
                for x in e.get('contents',[]): walk(x,n)
            else: M[n]=e['external-contents']
        for r in json.load(open(vfs)).get('roots',[]): walk(r)
        if M:
            ins=[os.path.abspath(x) for x in out if not x.startswith('-') and os.path.isfile(x)]
            root=os.path.commonpath([os.path.dirname(x) for x in [*M,*ins]]); new=os.path.join(tmp,'t')
            if root.count('/')<2: raise RuntimeError('overlay root '+root)
            shutil.copytree(root,new,symlinks=True,ignore=lambda d,ns:[n for n in ns if n in('store','ms','blobs','logs')],ignore_dangling_symlinks=True)
            for k,v in M.items():
                t=os.path.join(new,os.path.relpath(k,root)); os.makedirs(os.path.dirname(t),exist_ok=True)
                if os.path.exists(t): os.remove(t)
                shutil.copyfile(v,t)
            keepo=(o+'.'+g) if o else None
            def m(x):
                if x==keepo: return os.path.abspath(x)
                for pre in('','-I','-isystem','-iquote','-include'):
                    if x.startswith(pre) and (y:=x[len(pre):]).startswith(root+'/') or x==pre+root: return pre+new+x[len(pre)+len(root):]
                if not x.startswith('-') and os.path.isfile(x): return new+os.path.abspath(x)[len(root):]
                return x
            out=[m(x) for x in out]
            rec['vfs']=len(M)
    return out,o,compile_only
if not info:
    E={'PATH':'/usr/bin:/bin','LC_ALL':'C','TMPDIR':os.environ.get('TMPDIR','/tmp')}
    for g in GS:
        if g.endswith('O2') and any(x in('-S','-E','-fsyntax-only','-M','-MM') for x in A): continue
        tmp=tempfile.mkdtemp(prefix='shim648-')
        try:
            a,o,co=translate(g,tmp); a=['-O2']*g.endswith('O2')+a; q,w,c=run(['/usr/bin/g++-'+g[:2],*a],inp,E)
            r=dict(rc=q.returncode,wall=w,cpu=c); rec['mode']='check' if co else 'link'
            if '-c' in A: rec['mode']='object'
            if bool(q.returncode)!=bool(p.returncode):
                r['err']=q.stderr.decode(errors='replace')[:1500]
            r['differs']=bool(q.returncode)!=bool(p.returncode); rec[g]=r
            if CFG.get('keep')=='1' and (r['differs'] or rec['mode']!='check'):
                # the sources, so that a difference can be repeated after the test's directory is gone
                h=hashlib.sha1((BIN+TEST+LOC+' '.join(A)+os.getcwd()+str(time.time_ns())).encode()).hexdigest()[:12]; k='$BUILD/648-scratch/keep/%s.%s'%(h,g); os.mkdir(k)
                seen=set()
                for x in a:
                    y=x
                    for pre in('-I','-isystem','-iquote'):
                        if x.startswith(pre): y=x[len(pre):]
                    if y.startswith('-'): continue
                    if os.path.isfile(y) and os.path.getsize(y)<300000 and y not in seen and not y.endswith('.'+g): seen.add(y)
                d,_,_=run(['/usr/bin/g++-'+g[:2],*[z for i,z in enumerate(a) if z not in('-c','-o','-fsyntax-only') and not (i and a[i-1]=='-o')],'-MM'],inp,E)
                for f in re.split(r'[\s\\]+',d.stdout.decode(errors='replace')):
                    if os.path.isfile(f) and not f.startswith('/usr/'): seen.add(f)
                for f in seen:
                    t=k+'/'+os.path.abspath(f).lstrip('/').replace('/','%'); shutil.copyfile(f,t)
                open(k+'/cmd','w').write(json.dumps(dict(args=a,cwd=os.getcwd(),test=TEST,loc=LOC)))
                r['keep']=k
            if o and not co and q.returncode==0 and p.returncode==0:
                with open(o+'.slipshim','a') as f: f.write(json.dumps([g,r.get('keep')])+'\n')
        except Exception as x: rec[g]=dict(shim=repr(x))
        finally: shutil.rmtree(tmp,ignore_errors=True)
with open(LOG,'a') as f: f.write(json.dumps(rec)+'\n')
sys.stdout.buffer.write(p.stdout); sys.stdout.flush(); sys.stderr.buffer.write(p.stderr); sys.stderr.flush()
if p.returncode<0: os.kill(os.getpid(),-p.returncode)
sys.exit(p.returncode)
