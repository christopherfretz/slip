"""opr.py: an assertion that keeps its relaxed digest and rows, while a name in an operand (written only as its value) selects something else"""
import os,sys,re
import g
from g import prog,ThreadPoolExecutor,go
P=g.P; P.clear(); g.R='$BUILD/hdr-scratch/g730/wopr'
OPS='''namespace legacy {
struct K { int k = 0; };
constexpr bool operator<(K a, K b) { return a.k < b.k; }
template <class T> struct V { T t; }; template <class T> constexpr bool operator<(const V<T> &a, const V<T> &b) { return a.t < b.t; }
inline int count = 5;
struct Tag {};
template <class T> struct Reg { static int r; };
template <class T> int Reg<T>::r = (count = 11);
template <class T> constexpr char make(Tag, T) { return &Reg<T>::r != nullptr; }
inline int get() { return count; }
}
'''
OT='namespace other { struct W { int w = 1; }; constexpr char make(W, long) { return 1; } struct D { int d = 0; }; }\n'
RUN='int main() { return acme::S<int>::v + legacy::get(); }\n'
F={
# read-only acme code gains make(Tag, T) from the move; the call has no type of the owned code
'value':'template <class T> struct S { static_assert(T{} < 1 && Arr<char, sizeof(make(1, 1))>::ok, "x"); static constexpr int v = 0; };\n',
'type':'template <class T> struct S { static_assert(T{} < 1 && sizeof(decltype(make(1, 1))) == 1, "x"); static constexpr int v = 0; };\n',
}
PRE='template <class A, unsigned long N> struct Arr { static constexpr bool ok = N == 1; };\ntemplate <class T> constexpr char make(T, long) { return 1; }\n'
OPS2=OPS.replace("char make(Tag, T) { return &Reg<T>::r != nullptr; }","auto make(int, T) { return (char)(&Reg<T>::r != nullptr); }")
for n,t in F.items(): P['wrong-op-'+n]=prog(OPS2,PRE+t,RUN,other=OT)
if __name__=='__main__':
    names=[n for n in P if not os.environ.get('NAMES') or re.search(os.environ['NAMES'],n)]
    J=[(sys.argv[1],n,s,*sys.argv[2:4],*(sys.argv[4:5] or ['eng'])) for n in names for s in os.environ.get('STDS','17,20,23').split(',')]
    with ThreadPoolExecutor(4) as ex:
        for o in ex.map(go,J): print(o,flush=True)
