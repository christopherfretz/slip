# Programs of WP-794: name -> {file: text}. dep/ is read-only; every .cpp is a command and all are linked into one program.
import os,re
ST='$NOTES/'
S={}
STD='#include <string>\n#include <vector>\n'
# --- 1 right: equal undecided rows of library headers, or of a guide
S['r-string']={'m.cpp':STD+'namespace legacy { struct W { int v = 7; }; inline int f(const std::string &s) { return (int)s.size(); } }\nint main() { std::vector<legacy::W> w(1); return w[0].v + legacy::f("") ; }\n'}
S['r-string-full']={'dep/d.h':'#pragma once\nnamespace acme { struct Old { int o = 1; }; inline int g(Old) { return 2; } }\n','m.cpp':STD+'#include "dep/d.h"\nnamespace legacy { struct W { int v = 7; }; inline int f(const std::string &s) { return (int)s.size(); } }\nint main() { std::vector<legacy::W> w(1); return w[0].v + legacy::f("") + acme::g({}) - 2; }\n'}
S['r-two']={'l.h':'#pragma once\n'+STD+'namespace legacy { struct W { int v = 7; }; int f(const std::vector<std::string> &); }\n','a.cpp':'#include "l.h"\nnamespace legacy { int f(const std::vector<std::string> &s) { return (int)s.size(); } }\n','m.cpp':'#include "l.h"\nint main() { std::vector<std::string> v; legacy::W w; return w.v + legacy::f(v); }\n'}
# --- 2 tie: equal rows, another value with g++ (test of WP-713), and its right twin
DEP='''#pragma once
struct X { explicit constexpr X() {} };
struct Y { };
struct B { };
constexpr int k(Y, const B &) { return 7; }
namespace legacy { }
namespace acme { constexpr int %s(X, const B &) { return 9; } }
'''
MAIN='''#include "dep/dep.h"
namespace legacy { struct E : B { int v; }; %s}
template <class T> T &&dv();
template <class F, class A, class L, class = decltype(dv<F>()(dv<A>()))>
constexpr int can(L, int) { return 7; }
template <class F, class A, class L> constexpr int can(L, long) { return 50; }
constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };
'''
BODY='''int main() {
  char a[([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())];
  return sizeof a;
}
'''
S['tie-k']={'dep/dep.h':DEP%'k','m.cpp':MAIN%''+BODY}
S['tie-other']={'dep/dep.h':DEP%'other','m.cpp':MAIN%''+BODY}
# the same with something moved that is emitted
S['tie-moved-k']={'dep/dep.h':DEP%'k','m.cpp':MAIN%'int g() { return 0; } '+BODY.replace('sizeof a','sizeof a + legacy::g()')}
S['tie-moved-other']={'dep/dep.h':DEP%'other','m.cpp':MAIN%'int g() { return 0; } '+BODY.replace('sizeof a','sizeof a + legacy::g()')}
for n in ('c-k','c-other','w-dec0-k','w-dec0-other'):
    d=ST+'785-files/w584/'+n+'/src/'
    S[n]={'dep/dep.h':open(d+'dep/dep.h').read(),'m.cpp':open(d+'m.cpp').read()}
# six guide calls, and each with the destination's overload under another name (right)
t=open(ST+'713-files/pr2-programs.txt').read().split('=== B.')[0]
for b in t.split('\n## ')[1:]:
    n=b.split()[0]; d,m=b.split('--- dep/d.h (read-only)\n')[1].split('--- m.cpp, #include "d.h" first\n')
    m='#include "dep/d.h"\n'+m.strip()+'\n'
    S[n+'-wrong']={'dep/d.h':d,'m.cpp':m}
    S[n+'-right']={'dep/d.h':d.replace('namespace acme { constexpr int hit(','namespace acme { constexpr int other('),'m.cpp':m}
# --- 3 the kept directive
def kept(dep,moved,use,inc=STD): return {'dep/d.h':'#pragma once\n'+dep,'l.h':'#pragma once\n'+inc+'#include "dep/d.h"\nnamespace legacy { '+moved+' }\n','m.cpp':'#include "l.h"\nusing namespace legacy;\nint main() { return '+use+'; }\n'}
OLD='namespace legacy { inline int old() { return 4; } }\n'
S['kept-plain']=kept(OLD+'namespace acme { struct Z {}; }\n','inline int mv() { return 1; }','old() + mv()','')
S['kept-std']=kept(OLD+'namespace acme { struct Z {}; }\n','inline int mv() { return 1; }','old() + mv()')
S['kept-empty']=kept(OLD,'inline int mv() { return 1; }','old() + mv()')
# wrong twins: the call finds a better function of the destination; or the same name twice
S['kept-other']=kept('namespace legacy { inline int old(long) { return 4; } }\nnamespace acme { inline int old(int) { return 40; } }\n','inline int mv() { return 1; }','old(0) + mv()')
S['kept-twice']=kept(OLD+'namespace acme { inline int old() { return 40; } }\n','inline int mv() { return 1; }','old() + mv()')
# the wrong name stands behind an undecided row: a lambda's return type
S['kept-behind-k']={'dep/d.h':DEP%'k'+'namespace legacy { inline int old() { return 0; } }\n','m.cpp':STD+(MAIN%'inline int mv() { return 0; } ').replace('dep/dep.h','dep/d.h')+'using namespace legacy;\n'+BODY.replace('sizeof a','sizeof a + old() + mv()')}
S['kept-behind-other']={'dep/d.h':DEP%'other'+'namespace legacy { inline int old() { return 0; } }\n','m.cpp':S['kept-behind-k']['m.cpp']}
# --- 4 the readers of closure run 3 that end "expected namespace name" in the first image. `legacy` stays in one other reader only.
KEEP={'dep/keep.h':'#pragma once\nnamespace legacy { inline int stays() { return 0; } }\n','keep.cpp':'#include "dep/keep.h"\nint keep() { return legacy::stays(); }\n'}
def reader(h,c): return dict(KEEP,**{'l.h':'#pragma once\n'+h,'m.cpp':'#include "l.h"\n'+c})
S['n-yamltraits']=reader(STD+'namespace legacy { struct Twine { int v; }; namespace yaml { struct Node { int n = 7; int get(); }; } }\n','#include <algorithm>\nusing namespace legacy;\nusing namespace yaml;\nint Node::get() { return n; }\nint main() { Twine t{0}; return Node().get() + t.v; }\n')
S['n-remarkserializer']=reader('#include <memory>\nnamespace legacy { template <class T> struct Expected { T v; }; namespace remarks { struct Ser { int n = 7; }; Expected<std::unique_ptr<Ser>> create(); } }\n','using namespace legacy;\nusing namespace legacy::remarks;\nExpected<std::unique_ptr<Ser>> remarks::create() { return {std::make_unique<Ser>()}; }\nint main() { return create().v->n; }\n')
S['n-statistic']=reader(STD+'namespace legacy { struct Stat { std::string name; int v; }; void add(Stat *); }\n','#include <algorithm>\nusing namespace legacy;\nstatic std::vector<Stat *> all;\nvoid legacy::add(Stat *s) { all.push_back(s); std::sort(all.begin(), all.end(), [](const Stat *a, const Stat *b) { return a->v < b->v; }); }\nint main() { Stat a{"a", 9}, b{"b", 7}; add(&a); add(&b); return all[0]->v; }\n')
S['n-yamlremarkserializer']=reader('#include <optional>\n#include <string>\nnamespace legacy { namespace remarks { struct R { std::optional<int> h; int hot() const; }; } }\n','using namespace legacy;\nusing namespace legacy::remarks;\nint R::hot() const { return h.value_or(7); }\nint main() { return R{}.hot(); }\n')
S['n-demanglenodes']=reader('#include <string>\nnamespace legacy { struct Out { std::string s; }; namespace ms { enum class Q { a, b }; struct N { void out(Out &) const; Q q; }; } }\n','#include <cctype>\nusing namespace legacy;\nusing namespace ms;\n#define CASE(E, V, D) case E::V: o.s += D; break;\nvoid N::out(Out &o) const { switch (q) { CASE(Q, a, "a") CASE(Q, b, "bbbbbbb") } }\nint main() { Out o; N{Q::b}.out(o); return (int)o.s.size(); }\n')
S['n-msgpackyaml']=reader(STD+'namespace legacy { namespace yaml { template <class T> struct Traits; } namespace msgpack { struct Doc { int v = 7; }; } }\n','using namespace legacy;\nusing namespace msgpack;\nnamespace { struct Scalar : Doc { }; }\nnamespace legacy { namespace yaml { template <> struct Traits<Scalar> { static int out(const Scalar &s) { return s.v; } }; } }\nint main() { return yaml::Traits<Scalar>::out({}); }\n')
S['n-gcstrategy']=reader(STD+'namespace legacy { template <class T> struct Registry { static std::vector<T *> list; }; struct GC { GC(); int v; }; using GCReg = Registry<GC>; }\n#define INSTANTIATE(R) namespace legacy { template <class T> std::vector<T *> Registry<T>::list; template struct Registry<R::type>; }\nnamespace legacy { struct Tag { using type = GC; }; }\n','using namespace legacy;\nINSTANTIATE(Tag)\nGC::GC() : v(7) {}\nint main() { GC g; GCReg::list.push_back(&g); return GCReg::list[0]->v; }\n')
S['n-timer']=reader('#include <string>\n#include <mutex>\nnamespace legacy { struct Timer { std::string n; int v = 7; }; std::string &deflt(); }\n','#include <limits>\n#if HAVE_X\n#include <unistd.h>\n#endif\nusing namespace legacy;\nnamespace { struct G { std::mutex m; std::string s; }; }\nstatic G &g() { static G x; return x; }\nstd::string &legacy::deflt() { return g().s; }\nint main() { Timer t; return t.v + (int)deflt().size(); }\n')
# --- 7 what leaves no code: the wrong answer stands where nothing is emitted. main returns 7 in both images.
END='int main() { return 7 + legacy::g(); }\n'
L=MAIN%'int g() { return 0; } '
ASK='([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())'
S['no-inline-k']={'dep/dep.h':DEP%'k','m.cpp':L+'inline int never() { char a['+ASK+']; return sizeof a; }\n'+END}
S['no-static-k']={'dep/dep.h':DEP%'k','m.cpp':L+'constexpr int v = '+ASK+';\n'+END}
S['no-template-k']={'dep/dep.h':DEP%'k','m.cpp':L+'template <class T> int never() { char a['+ASK+']; return sizeof a; }\n'+END}
S['no-member-k']={'dep/dep.h':DEP%'k','m.cpp':L+'struct Box { char a['+ASK+']; int size() { return sizeof a; } };\n'+END}
# --- 6 texts and nothing emitted
S['t-colons']={'l.h':'#pragma once\n'+STD+'namespace legacy { namespace detail { inline int take(int v) { return v; } } }\n#define TEXT(x) #x\n#define TELL(x) (legacy::detail::take(x), sizeof(TEXT(x)) > 0 ? text(TEXT(x)) : 0)\ninline int text(const char *s) { return s[0] ? 7 : 8; }\n#define CHECK(e) tell(#e, legacy::detail::take(e))\ninline int tell(const char *s, int v) { return s[0] ? v : 0; }\n#define TAKE(e) CHECK(legacy::detail::take(e))\n','m.cpp':'#include "l.h"\nint main() { return TAKE(7); }\n'}
S['m-none']={'m.cpp':STD+'namespace legacy { struct S { int v; }; }\nint main() { return 7; }\n'}
# --- 5 lengths (program E of pr2-programs.txt): a value that changes by the length of a text beside it
_t=open(ST+'713-files/pr2-programs.txt').read(); _t=_t[_t.index('=== E.'):]
_m=_t[_t.index('--- m.cpp\n')+10:_t.index('--- dep/dep.h\n')]; _d=_t[_t.index('--- dep/dep.h\n')+14:].split('\n===')[0]+'\n'
S['len-value']={'dep/dep.h':_d,'m.cpp':_m}
S['len-other']={'dep/dep.h':_d.replace('constexpr int k(X, const B&)','constexpr int other(X, const B&)'),'m.cpp':_m}
_u=_m.replace('  return sizeof a + CALL(legacy::f(1));','  return SAID(legacy::f(1), sizeof a);').replace('#define CALL(x) said(#x, x)','#define SAID(x, n) said(#x, n) + x')
S['len-arg']={'dep/dep.h':_d,'m.cpp':_u}
_r=_m.replace('  return sizeof a + CALL(legacy::f(1));','  return sizeof a + SIZED(legacy::f(1));').replace('#define CALL(x) said(#x, x)','#define SIZED(x) said(#x, sizeof #x) * 0 + x')
S['len-right']={'dep/dep.h':_d.replace('constexpr int k(X, const B&)','constexpr int other(X, const B&)'),'m.cpp':_r}
S['len-right-k']={'dep/dep.h':_d,'m.cpp':_r}
# --- the limit of the name rule: the image calls the OTHER template (7 -> 50 with g++), whose symbol reads as the same text
_L='''#pragma once
#include "dep/dep.h"
template <class T> T &&dv();
struct F { template <class T> auto operator()(T x) const -> decltype(k({}, x), char()); };
namespace legacy {
struct E : B { int v; };
template <class U, class V = decltype(dv<U>()(dv<E>())), class N = int> int can(int);
template <class U, class V = char, class N = int> int can(N);
}
'''
for n in ('k','other'):
    S['nm-'+n]={'dep/dep.h':DEP%n,'l.h':_L,
     'a.cpp':'#include "dep/dep.h"\nstruct F;\nnamespace legacy { template <class U, class V, class N> int can(int) { return 7; }\ntemplate int can<F, char, int>(int); }\n',
     'b.cpp':'#include "dep/dep.h"\nstruct F;\nnamespace legacy { template <class U, class V, class N> int can(N) { return 50; }\ntemplate int can<F, char, int>(int); }\n',
     'm.cpp':'#include "l.h"\ntemplate <class L> constexpr int one(L) { return 1; }\nint main() { char a[([] { struct L { }; return one(L{}); }())]; return legacy::can<F>(0) + sizeof a - 1; }\n'}

S['len-arg-other']={'dep/dep.h':_d.replace('constexpr int k(X, const B&)','constexpr int other(X, const B&)'),'m.cpp':_u}
