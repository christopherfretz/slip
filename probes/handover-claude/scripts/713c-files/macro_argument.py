# OUT=<empty dir> SLIP=<slip binary> [MODES=engine,ladders,ordinary] [STDS=c++17,c++23] macro_argument.py [names...]
# A function moves, its user stays and calls it inside a macro's argument. Prints: end, patch bytes, values
# of source -> image (g++-13, clang++-19), the use in the image, the refusal code, movers. SMALLEST: n-class.
import subprocess,os,shutil,json,sys,re
S=os.environ['OUT']; B={'main':os.environ['SLIP']}
MO={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','20'],'ordinary':[]}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
C='#pragma once\n#define UNL(E) __builtin_expect((bool)(E), false)\n'
N='namespace legacy { namespace js {\n'; E='} }\n'
def prog(decl,body,use='UNL(!ok(v))',cls='',defn=None,pre='',ctor='Value(int v) : x(v)',main='Value a(1), b(5); return a.x + b.x;'):
    j='#pragma once\n#include "c.h"\n'+pre+N+decl+'class Value { public: int x; '+ctor+' { if ('+use+') { '+body+' } } '+cls+' };\n'+E
    return j,'#include "j.h"\n'+N+defn+E,'#include "j.h"\nusing namespace legacy::js;\nint main() { '+main+' }\n'
D='bool ok(int v) { return v > 3; } int fix(int v) { return v + 40; }\n'
R='namespace legacy { struct Ref { int n; Ref(int v) : n(v) {} }; }\n'
RD='bool ok(legacy::Ref v) { return v.n > 3; } int fix(legacy::Ref v) { return v.n + 40; }\n'
V={
 'simple':prog('bool ok(int v); int fix(int v);\n','x = fix(v);',defn=D),
 'default':prog('bool ok(int v, int *o = nullptr); int fix(int v);\n','x = fix(v);',defn='bool ok(int v, int *o) { return v > 3; } int fix(int v) { return v + 40; }\n'),
 'convert':prog('bool ok(legacy::Ref v); int fix(legacy::Ref v);\n','x = fix(v);',defn=RD,pre=R),
 'exact':prog('bool ok(legacy::Ref v); int fix(legacy::Ref v);\n','x = fix(v);',defn=RD,pre=R,ctor='Value(legacy::Ref v) : x(v.n)'),
 'both':prog('bool ok(legacy::Ref v, int *o = nullptr); int fix(legacy::Ref v);\n','x = fix(v);',defn=RD.replace('ok(legacy::Ref v)','ok(legacy::Ref v, int *o)'),pre=R),
 'assert':prog('bool ok(int v); int fix(int v);\n','assert(true && "bad"); x = fix(v);',defn=D,pre='#include <cassert>\n'),
 'two':prog('bool ok(int v); int fix(int v);\n','x = fix(v);',defn=D,cls='Value(long v) : x(int(v)) { if (UNL(!ok(v))) { x = fix(v); } }'),
}
POL={}
def arg(ns,anc=''): # the argument is of a class in namespace ns
    pre=f'{ns} struct Ref {{ int n; Ref(int v) : n(v) {{}} }}; '+'}'*ns.count('{')+'\n' if ns else 'struct Ref { int n; Ref(int v) : n(v) {} };\n'
    q='::'.join(x.strip() for x in ns.replace('namespace','').split('{') if x.strip()); q='::'+(q+'::' if q else '')+'Ref'
    return prog(f'bool ok({q} v); int fix({q} v);\n','x = fix(v);',defn=f'bool ok({q} v) {{ return v.n > 3; }} int fix({q} v) {{ return v.n + 40; }}\n',pre=pre,ctor=f'Value({q} v) : x(v.n)')
V['arg-legacy']=arg('namespace legacy {')
V['arg-js']=arg('namespace legacy { namespace js {')
V['arg-global']=arg('')
V['arg-other']=arg('namespace other {')
V['string']=prog('bool ok(legacy::Ref v); int fix(legacy::Ref v);\n','x = fix(v);',defn=RD,pre='#include <string>\nnamespace legacy { struct Ref { int n; Ref(const std::string &v) : n(int(v.size())) {} }; }\n',ctor='Value(std::string v) : x(int(v.size()))',main='Value a(std::string(1,97)), b(std::string(5,97)); return a.x + b.x;')
V['plain-exact']=prog('bool ok(legacy::Ref v); int fix(legacy::Ref v);\n','x = fix(v);',defn=RD,pre=R,ctor='Value(legacy::Ref v) : x(v.n)',use='!ok(v)')
def small(mac,use,pre='',ro='',arg='legacy::Ref',ref='namespace legacy { struct Ref { int n; }; }\n'):
    j='#pragma once\n#include "c.h"\n'+pre+ref+f'namespace legacy {{ int ok({arg} v);\ninline int g({arg} v) {{ return {use}; }}\n}}\n'
    n='v' if arg=='int' else 'v.n'; mk='5' if arg=='int' else arg+'{5}'
    return j,'#include "j.h"\n'+f'namespace legacy {{ int ok({arg} v) {{ return {n} + 2; }} }}\n','#include "j.h"\n'+f'int main() {{ return legacy::g({mk}); }}\n','#pragma once\n'+mac+ro
def add(k,v,dep=''): V[k]=v; POL[k]=('stay legacy::g\n',dep)
W='#define W(E) E\n'
add('s-none',small(W,'ok(v)')); add('s-int',small(W,'W(ok(v))',arg='int',ref=''))
add('s-id',small(W,'W(ok(v))')); add('s-paren',small('#define W(E) (E)\n','W(ok(v))'))
add('s-likely',small('#define W(E) __builtin_expect((bool)(E), false)\n','W(ok(v)) ? 7 : 1'))
add('s-stringized',small('#define W(E) ((E) ? 7 : bad(#E))\ninline int bad(const char *) { return 1; }\n','W(ok(v))'))
add('s-std',small(W,'W(ok(v))',ref='#include <string>\n',arg='std::string',pre='').__class__((
 '#pragma once\n#include "c.h"\n#include <string>\nnamespace legacy { int ok(const std::string &v);\ninline int g(const std::string &v) { return W(ok(v)); }\n}\n',
 '#include "j.h"\nnamespace legacy { int ok(const std::string &v) { return int(v.size()) + 2; } }\n','#include "j.h"\nint main() { return legacy::g("abcde"); }\n','#pragma once\n'+W)))
add('s-readonly',small(W,'W(ok(v))'),'macro')
add('s-open',small('#include <open.h>\n'+W,'W(ok(v))'),'open')
add('s-both',small('#include <open.h>\n'+W,'W(ok(v))'),'macro-open')
def nest(mac,use='W(ok(v))',opn='',cls='struct G { int n; };\n',arg='G',mainc='G{5}',body='v.n'):
    return ('#pragma once\n#include "c.h"\n'+opn+cls+f'namespace legacy {{ namespace js {{ int ok({arg} v);\ninline int g({arg} v) {{ return {use}; }}\n}} }}\n',
     f'#include "j.h"\nnamespace legacy {{ namespace js {{ int ok({arg} v) {{ return {body} + 2; }} }} }}\n',
     f'#include "j.h"\nint main() {{ return legacy::js::g({mainc}); }}\n','#pragma once\n'+mac)
def addn(k,v,dep=''): V[k]=v; POL[k]=('stay legacy::js::g\n',dep)
O='#include <open.h>\n'
addn('n-none',nest(W,'ok(v)')); addn('n-int',nest(W,cls='',arg='int',mainc='5',body='v'))
addn('n-class',nest(W)); addn('n-enum',nest(W,cls='enum G { five = 5 };\n',mainc='five',body='int(v)'))
addn('n-qualified',nest(W,'W(js::ok(v))'))
addn('n-readonly',nest(W),'macro'); addn('n-open-top',nest(W,opn=O),'open'); addn('n-open-both-ro',nest(W,opn=O),'macro-open')
addn('n-open-nested',nest(W,opn=O),'nestopen'); addn('n-open-nested-ro',nest(W,opn=O),'macro-nestopen')
addn('n-paren-callee',nest(W,'W((ok)(v))')); addn('n-paren-callee-ro',nest(W,'W((ok)(v))'),'macro')
addn('n-class-ro',nest(W),'macro')
addn('n-other-macro',nest('#define W(E) E\n#define ONE 1\n','ok(v) + ONE - ONE'))
def early(t): return (t[0].replace('#include "c.h"\n#include <open.h>\n','#include <open.h>\n#include "c.h"\n'),)+t[1:]
addn('n-early-class',early(nest(W,opn=O)),'open'); addn('n-early-int',early(nest(W,opn=O,cls='',arg='int',mainc='5',body='v')),'open')
addn('n-early-nested',early(nest(W,opn=O)),'nestopen')
addn('n-early-paren',early(nest(W,'W((ok)(v))',opn=O)),'open')
addn('n-command-line',nest(''),'cmdline')
addn('n-early-none',early(nest('#define W(E) E\n#define ONE 1\n','ok(v) + ONE - ONE',opn=O)),'open')
addn('n-early-none-int',early(nest('#define W(E) E\n#define ONE 1\n','ok(v) + ONE - ONE',opn=O,cls='',arg='int',mainc='5',body='v')),'open')
def val(d,s,x=()):
    r=[]
    for cc in('g++-13','/usr/bin/clang++-19'):
        p=subprocess.run([cc,'-std='+s,'-I../dep',*x,'m.cpp','j.cpp','-o','../x'],cwd=d,capture_output=True)
        r.append(subprocess.run([d+'/../x']).returncode if p.returncode==0 else 'no-build')
    return r
def codes(q):
    return sorted(set(re.findall(r'spell_rejected:[a-z_,]+',json.dumps(q))))
if __name__=='__main__':
  bins=os.environ.get('BINS','main').split(','); modes=os.environ.get('MODES','engine,ordinary').split(','); stds=os.environ.get('STDS','c++17,c++23').split(',')
  for n in (sys.argv[1:] or V):
    for b in bins:
     for s in stds:
      for m in modes:
        d=f'{S}/{n}-{b}-{s}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/src'); os.makedirs(d+'/dep')
        open(d+'/src/c.h','w').write(V[n][3] if len(V[n])>3 else C)
        for f,t in zip(('j.h','j.cpp','m.cpp'),V[n]): open(d+'/src/'+f,'w').write(t)
        json.dump([{"directory":d+'/src',"file":f,"arguments":["clang++","-std="+s,"-I",d+'/dep']+(['-DW(E)=E'] if 'cmdline' in POL.get(n,('',''))[1] else [])+["-c",f]} for f in('m.cpp','j.cpp')],open(d+'/cdb.json','w'))
        open(d+'/pol','w').write(POL[n][0] if n in POL else 'stay legacy::js::Value\n')
        w=POL.get(n,('',''))[1]
        if 'macro' in w: os.replace(d+'/src/c.h',d+'/dep/c.h')
        if 'open' in w: open(d+'/dep/open.h','w').write('#pragma once\n'+('namespace acme { namespace js { inline int there() { return 1; } } }\n' if 'nest' in w else 'namespace acme { inline int there() { return 1; } }\n'))
        a=[B[b],'migrate','run','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',d+'/src','--readonly',d+'/dep','--closed-world','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',d+'/src','--policy',d+'/pol']+(['--compiler','clang++=/usr/bin/clang++-19'] if b=='trial' and m=='engine' else [])+MO[m]
        p=subprocess.run(a,capture_output=True,text=True,env=env); open(d+'/out','w').write(p.stdout+p.stderr)
        q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
        X=['-DW(E)=E'] if 'cmdline' in w else []; old=val(d+'/src',s,X); t=open(d+'/p').read() if os.path.exists(d+'/p') else ''; new='-'
        if t: subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d+'/src'); new=val(d+'/src',s,X)
        u=re.findall(r'(?:UNL|return W)\([^;{]*\)',open(d+'/src/j.h').read())[:1]
        print(n,b,s,m,p.returncode,q.get('stop_reason'),len(t),old,'->',new,u,codes(q),'movers',len((q.get('sides')or{}).get('movers',[])),flush=True)
