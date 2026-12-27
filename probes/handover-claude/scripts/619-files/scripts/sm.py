"""sm.py <out label> <slips base,r> <modes ord,lad,jud,ver> <sets> [name part...]; env STD, J. Every program: values before/after on both compilers, each mode's published image rebuilt, a separate verify with its causes."""
import json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
N='$NOTES/'
sys.path[:0]=['$BUILD/619-scratch','$BUILD/619-scratch/res','$BUILD/619-scratch/deep',N+'619-files/twins',N+'619-files',N+'617-files']
A='$BUILD/619-scratch/a/'; W=pathlib.Path(A+'w'); label,slips,modes,sets=sys.argv[1:5]; pick=sys.argv[5:]
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
OPT={'ord':[],'lad':['--site-ladders','--judge-rounds','10'],'jud':['--judged-control','--judge-rounds','40']}
VT="namespace legacy { struct E { int v; }; inline int f(const E& e) { return e.v; } }\nint main() { return legacy::f(legacy::E{7}); }\n"
H85='algorithm any array atomic barrier bit bitset charconv chrono compare complex concepts condition_variable coroutine deque exception expected filesystem format forward_list fstream functional future initializer_list iomanip ios iosfwd iostream istream iterator latch limits list locale map memory memory_resource mutex new numbers numeric optional ostream print queue random ranges ratio regex scoped_allocator semaphore set shared_mutex source_location span spanstream sstream stack stacktrace stdexcept stop_token streambuf string string_view syncstream system_error thread tuple type_traits typeindex typeinfo unordered_map unordered_set utility valarray variant vector version cstdio cstdint cstring cmath cstdlib ctime cassert'.split()
def load(s):
    if s=='h5': return {h:('',f'#include <{h}>\n'+VT) for h in('vector','memory','string','format','ranges')}
    if s=='hio': return {h:('',f'#include <{h}>\n'+VT) for h in('sstream','iostream','iomanip','chrono','bitset')}
    if s=='h85': return {h:('',f'#include <{h}>\n'+VT) for h in H85}
    if s in('twins','twins2','twins3','forms','both','ctad','definite','uses','inner','inner2','inner3','inner4','inner5','inner6','inner7','inner8','inner9','inner10','inner11','inner12','sixteen','deep','reach','r4','stopx','noz','pm','norow'): return __import__(s).P
    if s=='seven':
        import twins2,noacc; return {**{n:twins2.P[n] for n in('adl_conv_init','own_conv_init','adl_conv_bcp_t','own_conv_bcp_t')},**{n:noacc.P[n] for n in('auto_call_inj_conv','member_call_inj_conv','eq_call_inj_conv')}}
    if s=='na': import na; return na.P
    if s=='fail':  # the check asks more than `hit` gives, so it stays unsatisfied; looking still converts to the new candidate
        import na; P={}
        for e,(dep,obs) in na.E.items():
            a=na.DEP+dep+na.BASE+'template <class T> concept C = requires (T t) { hit(t).nope; };\nnamespace legacy { }\nnamespace acme { %s }\n'%na.CAND['conv']
            P['sa-'+e]=(a,'namespace legacy { struct E : B { int v; }; }\nstatic_assert(!C<legacy::E>);\n'+obs)
            P['ov-'+e]=(a,'namespace legacy { struct E : B { int v; }; }\ntemplate <C T> int h(T) { return 1; }\ntemplate <class T> int h(T) { return 0; }\nint x = h(legacy::E{});\n'+obs)
        return P
    raise SystemExit(s)
def sh(c,cwd,t=400):
    try: p=subprocess.run(['nice','-n','10','timeout',str(t),*map(str,c)],cwd=cwd,capture_output=True,text=True,errors='replace',env=ENV); return p.returncode,p.stdout,p.stderr
    except Exception as e: return -1,'',str(e)
def val(w,d,cc,std):
    if 'friend_template' in str(w) and 'clang' in cc: return 'loops'
    c,o,e=sh([cc,'-std='+std,'-w','-I'+str(w/'dep'),w/d/'m.cpp','-o',w/(d+cc)],w)
    if c: return 'NB '+next((l.split('error: ')[-1] for l in e.splitlines() if 'error' in l),'')[:80]
    return sh([w/(d+cc)],w,20)[0]
def one(j):
    s,n,q,std=j; w=W/label/f'{s}-{n}-{std[3:]}'; shutil.rmtree(w,ignore_errors=True)
    for d in('s','post','dep'): (w/d).mkdir(parents=True)
    dep,pre=q[:2]; post=q[2] if len(q)>2 else pre.replace('legacy','acme')
    (w/'dep/d.h').write_text(dep); inc='#include "d.h"\n' if dep else ''; (w/'s/m.cpp').write_text(inc+pre); (w/'post/m.cpp').write_text(inc+post)
    ccs=('clang++-19',) if s.startswith('h') else ('clang++-19','g++-14')
    r=dict(set=s,name=n,std=std,val={c:[val(w,d,c,std) for d in('s','post')] for c in ccs})
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}])); (w/'rule').write_text('relocate legacy => :: acme\n')
    for sl in slips.split(','):
        B=A+'slip-'+sl
        for m in modes.split(','):
            k=sl+m
            if m=='ver':
                st='st'+sl; o=sh([B,'plan','-j','1','--db','cdb.json','--store',st],w); pl=next((l.split()[1] for l in o[1].splitlines() if l.startswith('plan ')),'?')
                sh([B,'parse','-j','1','--plan',pl,'--store',st],w); img=['--root',w/'s','--post',w/'post']
                sh([B,'declare','--plan',pl,'--store',st,'--from','rule','--out',k+'.decl','--owned','s','--readonly','dep',*img],w)
                o=sh([B,'verify','-j','1','--plan',pl,'--store',st,*img,'--declared',k+'.decl','--report',k+'.json','--findings','1000'],w)
                try:
                    x=json.loads((w/(k+'.json')).read_text()); by=x.get('verified_by_outcome'); nv=x.get('not_verified') or []
                    byn={q['observer'] for q in by} if isinstance(by,list) else set()
                    acc='strict' if x['verdict']=='verified' else 'by_outcome' if nv and all(q['observer'] in byn for q in nv) else 'refused'
                    left={}
                    for q in nv:
                        for z in q.get('not_waived',[]) or []: left[f"{z.get('rule')} {z.get('cause')} {z.get('kind')}"]=z.get('keys')
                    f={}
                    for g in x['findings']['groups']: t=f"{g['kind']} {g.get('cause') or g.get('field') or ''}"; f[t]=f.get(t,0)+1
                    r[k]=dict(acc=acc,verdict=x['verdict'],left=left,f=f)
                except Exception as e: r[k]=dict(acc='NOREP',err=repr(e)[:100]+(o[1]+o[2])[-300:])
            else:
                st='st'+k; o=sh([B,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store',st,'-j','1','--patch',k+'.patch','--summary',k+'.json','--relative-to','s',*(['--allow-startup-order',w/'s'] if os.environ.get('ALLOW') else []),*OPT[m]],w)
                p=w/(k+'.patch'); pt=p.read_text() if p.exists() else ''
                try: x=json.loads((w/(k+'.json')).read_text())
                except Exception: x={}
                y=dict(stop=x.get('stop_reason'),pub=bool(pt.strip()))
                su={}
                def walk(o):
                    if isinstance(o,dict):
                        c=o.get('why')
                        if c in('order_sensitive','one_image_only','no_longer_constant','undecided'): t=c+' '+str({a:b for a,b in o.items() if a in('variables','no_longer_constant','second_parse','message')})[:260]; su[t]=su.get(t,0)+1
                        for b in o.values(): walk(b)
                    elif isinstance(o,list):
                        for b in o: walk(b)
                walk(x); y['su']=su
                if not x: y['err']=(o[1]+o[2])[-300:]
                if x.get('not_accepted'): y['na']=x['not_accepted']
                if pt.strip():
                    d='i'+k; shutil.copytree(w/'s',w/d); subprocess.run(['patch','-p0','-s','-d',str(w/d)],input=pt,text=True,capture_output=True); y['val']={c:val(w,d,c,std) for c in ccs}; y['wrong']=any(y['val'][c]!=r['val'][c][0] for c in ccs)
                r[k]=y
            shutil.rmtree(w/st,ignore_errors=True)
    shutil.rmtree(w,ignore_errors=True)
    return r
jobs=[(s,n,q,std) for s in sets.split(',') for n,q in load(s).items() if not pick or any(a in n for a in pick) for std in os.environ.get('STD','c++20,c++23').split(',')]
with ThreadPoolExecutor(int(os.environ.get('J','3'))) as ex, open(A+label+'.jsonl','w') as out:
    for r in ex.map(one,jobs): out.write(json.dumps(r)+'\n'); out.flush()
print(label,len(jobs),'DONE')
