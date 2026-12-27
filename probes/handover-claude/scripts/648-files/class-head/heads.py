"""heads.py: class/enum heads WITHOUT a using-directive; engine, ordinary, ladders x c++20/23; values clang++-19/g++-13/g++-14 before and after."""
import json,os,pathlib,shutil,subprocess,re,sys,collections
O=pathlib.Path('$BUILD/648-scratch/p/h'); ENG='$BUILD/630-scratch/slip-eng-06efae226d'; SL='$BUILD/target/648g/debug/slip'
MODES=[('eng',ENG,['--judged-control']),('ord',SL,[]),('lad',SL,['--site-ladders','--judge-rounds','10'])]
env={k:v for k,v in os.environ.items() if 'JOBSERVER' not in k and 'MAKEFLAGS' not in k}; env['SLIP_HARNESS']='1'
N='namespace legacy { struct X { struct Inner; }; }\n'; U=' int value = 7; };\n'
RO=lambda s:'#pragma once\n'+s+'\n'
P={}
def a(n,m,dep=None,to='acme',fr='legacy',h=None):
    P[n]=dict(files={**({'dep/d.h':RO(dep)} if dep else {}),**({'x.h':RO(h)} if h else {}),'m.cpp':('#include "dep/d.h"\n' if dep else '')+('#include "x.h"\n' if h else '')+m},to=to,fr=fr)
M='int main() { return legacy::X::Inner{}.value; }\n'
a('alias_own',N+'namespace L = legacy;\nstruct L::X::Inner {'+U+M)
a('alias_ro',N+'struct L::X::Inner {'+U+M,dep='namespace legacy { int only(); }\nnamespace L = legacy;')
a('alias_nested','namespace legacy { namespace d { struct Inner; } }\nnamespace L = legacy::d;\nstruct L::Inner {'+U+'int main() { return legacy::d::Inner{}.value; }\n')
a('enclosing','namespace out { namespace legacy { struct X { struct Inner; }; }\nstruct legacy::X::Inner {'+U+'}\nint main() { return out::legacy::X::Inner{}.value; }\n',fr='out::legacy',to='out::acme')
a('enclosing_to_root','namespace out { namespace legacy { struct X { struct Inner; }; }\nstruct legacy::X::Inner {'+U+'}\nint main() { return out::legacy::X::Inner{}.value; }\n',fr='out::legacy',to='acme')
a('sibling','namespace out { namespace legacy { struct X; } namespace s { int q; } struct legacy::X {'+U+'}\nint main() { return out::legacy::X{}.value; }\n',fr='out::legacy',to='out::acme')
a('partly','namespace legacy { namespace d { struct X { struct Inner; }; } }\nnamespace legacy { struct d::X::Inner {'+U+'}\nint main() { return legacy::d::X::Inner{}.value; }\n')
a('partly_dest_has_d','namespace legacy { namespace d { struct X { struct Inner; }; } }\nnamespace legacy { struct d::X::Inner {'+U+'}\nint main() { return legacy::d::X::Inner{}.value; }\n',dep='namespace acme { namespace d { struct Other {}; } }')
a('partly_dest_has_d_X','namespace legacy { namespace d { struct X { struct Inner; }; } }\nnamespace legacy { struct d::X::Inner {'+U+'}\nint main() { return legacy::d::X::Inner{}.value; }\n',dep='namespace acme { namespace d { struct Y {}; } struct X {}; }')
a('inline_ns','namespace legacy { inline namespace v1 { struct X { struct Inner; }; } }\nstruct legacy::X::Inner {'+U+M)
a('inline_ns_direct','namespace legacy { inline namespace v1 { struct Q; } }\nstruct legacy::v1::Q {'+U+'int main() { return legacy::Q{}.value; }\n')
a('using_decl',N+'using legacy::X;\nstruct X::Inner {'+U+M)
a('using_decl_ro',N+'struct X::Inner {'+U+M,dep='namespace legacy { struct X; }\nusing legacy::X;')
a('using_decl_ns',N+'namespace t { using legacy::X; }\nstruct t::X::Inner {'+U+M)
a('typedef_head','namespace legacy { struct X { struct Inner; }; }\nusing Y = legacy::X;\nstruct Y::Inner {'+U+M)
a('base','namespace legacy { struct B { int value = 7; }; struct X { struct Inner; }; }\nstruct legacy::X::Inner : legacy::B { };\n'+M)
a('final',N+'struct legacy::X::Inner final {'+U+M)
a('attr',N+'struct [[maybe_unused]] legacy::X::Inner {'+U+M)
a('alignas_','namespace legacy { struct X { struct Inner; }; }\nstruct alignas(8) legacy::X::Inner {'+U+M)
a('partial','namespace legacy { template<class T> struct T1 { int v = 1; }; }\ntemplate<class T> struct legacy::T1<T*> { int v = 7; };\nint main() { return legacy::T1<int*>{}.v; }\n')
a('explicit','namespace legacy { template<class T> struct T1 { int v = 1; }; }\ntemplate<> struct legacy::T1<int> { int v = 7; };\nint main() { return legacy::T1<int>{}.v; }\n')
a('explicit_ro','template<> struct legacy::T1<legacy::K> { int v = 7; };\nint main() { return legacy::T1<legacy::K>{}.v; }\n',h='namespace legacy { template<class T> struct T1 { int v = 1; }; struct K {}; }')
a('spec_std','#include <functional>\nnamespace legacy { struct K {}; }\ntemplate<> struct std::hash<legacy::K> { int operator()(legacy::K) const { return 7; } };\nint main() { return std::hash<legacy::K>{}(legacy::K{}); }\n')
a('spec_ro_tmpl','namespace legacy { struct K {}; }\ntemplate<> struct dep::T1<legacy::K> { int v = 7; };\nint main() { return dep::T1<legacy::K>{}.v; }\n',dep='namespace dep { template<class T> struct T1 { int v = 1; }; }')
a('member_tmpl','namespace legacy { template<class T> struct X { struct Inner; }; }\ntemplate<class T> struct legacy::X<T>::Inner {'+U+'int main() { return legacy::X<int>::Inner{}.value; }\n')
a('nested_enum','namespace legacy { struct X { enum class E : int; }; }\nenum class legacy::X::E : int { a = 7 };\nint main() { return (int)legacy::X::E::a; }\n')
a('ns_enum','namespace legacy { namespace d { enum E : int; } }\nenum legacy::d::E : int { a = 7 };\nint main() { return legacy::d::a; }\n')
a('macro_head','#define HEAD legacy::X::Inner\n'+N+'struct HEAD {'+U+M)
a('macro_def','#define DEF(C) struct legacy::X::C {'+U.replace('\n','')+'\n'+N+'DEF(Inner)\n'+M)
a('macro_arg','#define DEF(C) struct C {'+U.replace('\n','')+'\n'+N+'DEF(legacy::X::Inner)\n'+M)
a('macro_root','#define NS legacy\n'+N+'struct NS::X::Inner {'+U+M)
a('macro_ro',N+'DEF(legacy::X::Inner)\n'+M,dep='#define DEF(C) struct C { int value = 7; };')
for t,n in(('acme::core','dest_nested'),):
    a(n,N+'struct legacy::X::Inner {'+U+M,to=t)
    a(n+'_in_acme','namespace legacy { struct X { struct Inner; }; }\nnamespace acme { int z = 0; }\nstruct legacy::X::Inner {'+U+M,to=t)
    a(n+'_partly','namespace legacy { namespace d { struct X { struct Inner; }; } }\nnamespace legacy { struct d::X::Inner {'+U+'}\nint main() { return legacy::d::X::Inner{}.value; }\n',to=t)
a('src_nested','namespace a { namespace legacy { struct X { struct Inner; }; } }\nstruct a::legacy::X::Inner {'+U+'int main() { return a::legacy::X::Inner{}.value; }\n',fr='a::legacy')
a('src_nested_in_a','namespace a { namespace legacy { struct X { struct Inner; }; } struct legacy::X::Inner {'+U+'}\nint main() { return a::legacy::X::Inner{}.value; }\n',fr='a::legacy',to='b')
a('src_nested_same_a','namespace a { namespace legacy { struct X { struct Inner; }; } struct legacy::X::Inner {'+U+'}\nint main() { return a::legacy::X::Inner{}.value; }\n',fr='a::legacy',to='a::b')
a('header_split','struct legacy::X::Inner {'+U+M,h='namespace legacy { struct X { struct Inner; }; }')
a('hides_acme','namespace legacy { struct X { struct Inner; }; }\nnamespace out { namespace acme { } }\nstruct legacy::X::Inner {'+U+M)
a('global_head',N+'struct legacy::X::Inner {'+U+'int main() { return ::legacy::X::Inner{}.value; }\n')
a('friend_head','namespace legacy { struct X { struct Inner; }; }\nstruct legacy::X::Inner { int value = 7; friend struct ::legacy::X; };\n'+M)
a('collide_alias',N+'struct legacy::X::Inner {'+U+M,dep='namespace other { namespace acme {} }')
a('x_alias_ro_enum','namespace legacy { struct X { enum class E : int; }; }\nenum class L::X::E : int { a = 7 };\nint main() { return (int)legacy::X::E::a; }\n',dep='namespace legacy { int only(); }\nnamespace L = legacy;')
a('x_alias_ro_tmpl','namespace legacy { template<class T> struct X { struct Inner; }; }\ntemplate<class T> struct L::X<T>::Inner {'+U+'int main() { return legacy::X<int>::Inner{}.value; }\n',dep='namespace legacy { int only(); }\nnamespace L = legacy;')
a('x_alias_ro_nested','namespace legacy { namespace d { struct Inner; } }\nstruct L::Inner {'+U+'int main() { return legacy::d::Inner{}.value; }\n',dep='namespace legacy { namespace d { int only(); } }\nnamespace L = legacy::d;')
a('x_alias_ro_mixed',N+'struct legacy::X::Inner {'+U+'int main() { return L::X::Inner{}.value; }\n',dep='namespace legacy { int only(); }\nnamespace L = legacy;')
a('x_ambiguous_own',N+'struct legacy::X::Inner {'+U+M,dep='namespace other { namespace acme { int q(); } }\nusing namespace other;')
a('x_ambiguous_ro_alias',N+'struct legacy::X::Inner {'+U+M,dep='namespace other { namespace acme { int q(); } }\nnamespace t { using namespace other; }')
a('x_ro_partly',N+'namespace t { struct Z; }\nstruct legacy::X::Inner {'+U+M,dep='namespace legacy { int only(); }')
a('x_ro_inline','struct legacy::X::Inner {'+U+M,h='namespace legacy { struct X { struct Inner; }; }',dep='namespace legacy { inline namespace v1 { int only(); } }')
a('x_ro_typedef',N+'struct Y::Inner {'+U+M,dep='namespace legacy { struct X; }\nusing Y = legacy::X;')
a('x_ro_partly_in_ns','namespace legacy { namespace d { struct X { struct Inner; }; } }\nnamespace legacy { struct d::X::Inner {'+U+'}\nint main() { return legacy::d::X::Inner{}.value; }\n',dep='namespace legacy { namespace d { int only(); } }')
a('x_ro_alias_in_ns','namespace legacy { namespace d { struct X { struct Inner; }; } }\nnamespace legacy { struct L::X::Inner {'+U+'}\nint main() { return legacy::d::X::Inner{}.value; }\n',dep='namespace legacy { namespace d { int only(); } namespace L = d; }')
CC=('clang++-19','g++-13','g++-14')
def vals(d,std):
    r=[]
    for cc in CC:
        x=d/'x'; p=subprocess.run([cc,'-std='+std,'-w','-I',str(d),str(d/'m.cpp'),'-o',str(x)],capture_output=True,text=True)
        if p.returncode: r.append('ERR '+([l for l in p.stderr.splitlines() if 'error' in l or 'undefined' in l] or ['?'])[0].split('/')[-1][:120]); continue
        r.append(str(subprocess.run([x]).returncode)); x.unlink()
    return r
only=sys.argv[1:]; T=collections.Counter()
for n,q in P.items():
  if only and n not in only: continue
  for std in('c++20','c++23'):
    for m,slip,o in MODES:
        r=O/f'{n}.{std[3:]}.{m}'; shutil.rmtree(r,True); s=r/'src'
        for f,t in q['files'].items(): (s/f).parent.mkdir(parents=True,exist_ok=True); (s/f).write_text(t)
        b=vals(s,std)
        (r/'cdb.json').write_text(json.dumps([dict(directory=str(s),file=str(s/'m.cpp'),arguments=['/usr/bin/clang++-19','-std='+std,'-I'+str(s),'-c',str(s/'m.cpp')])]))
        p=subprocess.run(['nice',slip,'migrate','run','--from',q['fr'],'--to',q['to'],'-j','1','--db',str(r/'cdb.json'),'--owned',str(s),*(['--readonly',str(s/'dep')] if (s/'dep').exists() else []),'--store',str(r/'ms'),'--patch',str(r/'patch'),'--vfs',str(r/'vfs'),'--declared',str(r/'declared'),'--summary',str(r/'summary'),'--relative-to',str(s),*o],env=env,capture_output=True,text=True)
        t=(r/'patch').read_text() if (r/'patch').exists() else ''; stop=json.loads((r/'summary').read_text()).get('stop_reason') if (r/'summary').exists() else (p.stdout+p.stderr).strip()[-160:]
        ad=[l for l in t.splitlines() if l.startswith('+') and not l.startswith('+++')]
        g=[l for l in ad if re.search(r'\b(struct|class|union|enum)\s+(\[\[\w+\]\]\s*|alignas\(\d+\)\s*)?::',l) and 'friend' not in l or re.search(r'define \w+ ::|\w\(::',l)]
        if t:
            d=r/'post'; shutil.copytree(s,d); c=subprocess.run(['patch','-p0','-f'],input=t,text=True,capture_output=True,cwd=d); e=vals(d,std) if c.returncode==0 else ['PATCH']
        else: e=['no patch']
        k='nopatch' if not t else 'same' if e==b else 'DIFF'; T[k]+=1; T['global head']+=bool(g)
        print(n,std[3:],m,k,stop,'' if k=='same' else [b,e],g[:2],flush=True)
print(T)
