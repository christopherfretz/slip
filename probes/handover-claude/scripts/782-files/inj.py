"""inj.py: a gained operator that no instantiation selects, whose substitution defines a friend that a later lookup finds"""
import os,sys,re
import g
from g import prog,ThreadPoolExecutor,go
P=g.P; P.clear(); g.R='$BUILD/hdr-scratch/g730/winj'
FLAG='''struct Key {};
constexpr int flag(Key, ...);
'''
OT='''namespace other { struct W { int w = 1; };
struct Tag {}; constexpr auto flag(Tag);
template <class T> struct Inject { friend constexpr auto flag(Tag) { return 11; } using type = int; };
constexpr bool operator<(W, int) { return true; }
template <class T> constexpr int seen(int, char (*)[sizeof(flag(T()))] = nullptr) { return 11; }
template <class T> constexpr int seen(...) { return 5; } }
'''
# worse than other's: the parameter is a template's and converts
OWN='''namespace legacy { template <class T> constexpr typename other::Inject<T>::type operator<(T, long) { return 1; } inline int get() { return 0; } }
'''
FORMS={'assert':'template <class T> struct S { static_assert(T{} < 1, "x"); static constexpr int v = 0; };\n',
'member':'template <class T> struct S { static constexpr int v = (T{} < 1) ? 0 : 1; };\n',
'body':'template <class T> struct S { static constexpr int go() { return (T{} < 1) ? 0 : 1; } static constexpr int v = go(); };\n'}
LATE={'late-seen':'int main() { constexpr int a = acme::S<other::W>::v; return a + other::seen<other::Tag>(0) + legacy::get(); }\n',
'late-array':'int main() { constexpr int a = acme::S<other::W>::v; char x[other::seen<other::Tag>(0)]; return a + (int)sizeof(x) + legacy::get(); }\n'}
for f,t in FORMS.items():
    for l,m in LATE.items(): P[f'wrong-{f}-{l}']=prog(OWN,t,m,other=OT)
if __name__=='__main__':
    names=[n for n in P if not os.environ.get('NAMES') or re.search(os.environ['NAMES'],n)]
    J=[(sys.argv[1],n,s,*sys.argv[2:4],*(sys.argv[4:5] or ['eng'])) for n in names for s in ('17','20','23')]
    with ThreadPoolExecutor(4) as ex:
        for o in ex.map(go,J): print(o,flush=True)
