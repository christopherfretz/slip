"""opr3.py: a call in an operand gains a candidate that defines a friend, without being selected"""
import sys
import g
from g import prog,ThreadPoolExecutor,go
P=g.P; P.clear(); g.R='$BUILD/hdr-scratch/g730/wopr3'
OWN='''namespace legacy { struct K { int k = 0; };
constexpr bool operator<(K a, K b) { return a.k < b.k; }
template <class T> struct V { T t; }; template <class T> constexpr bool operator<(const V<T> &a, const V<T> &b) { return a.t < b.t; }
template <class T> constexpr typename other::Inject<T>::type make(T, long) { return 1; }
inline int none() { return 0; } }
'''
OT='''namespace other {
struct W {}; struct Tag { constexpr Tag(int) {} constexpr Tag() {} };
constexpr auto flag(Tag);
template <class T> struct Inject { friend constexpr auto flag(Tag) { return 11; } using type = char; };
template <class T> constexpr int seen(int, char (*)[sizeof(flag(T()))] = nullptr) { return 11; }
template <class T> constexpr int seen(...) { return 5; }
}
'''
T='''template <class A, unsigned long N> struct Arr { static constexpr bool ok = N == 1; };
constexpr char make(int, int) { return 1; }
template <class T> struct S { static_assert(T{} < 1 && Arr<char, sizeof(make(1, 1))>::ok, "x"); static constexpr int v = 0; };
'''
P['wrong-op-friend']=prog(OWN,T,'constexpr int zero = acme::S<int>::v;\nint main() { return zero + other::seen<other::Tag>(0) + legacy::none(); }\n',other=OT)
P['wrong-op-friend-unused']=prog(OWN,T,'int main() { return other::seen<other::Tag>(0) + legacy::none(); }\n',other=OT)
if __name__=='__main__':
    J=[(sys.argv[1],n,s,*sys.argv[2:4],*(sys.argv[4:5] or ['eng'])) for n in P for s in ('17','20','23')]
    with ThreadPoolExecutor(4) as ex:
        for o in ex.map(go,J): print(o,flush=True)
