"""opr4.py: other effects of what an operand selects after the move (binary without the operand condition)"""
import sys
import g
from g import prog,ThreadPoolExecutor,go
P=g.P; P.clear(); g.R='$BUILD/hdr-scratch/g730/wopr4'
def own(eff,more=''): return '''namespace legacy { struct K { int k = 0; };
constexpr bool operator<(K a, K b) { return a.k < b.k; }
template <class T> struct V { T t; }; template <class T> constexpr bool operator<(const V<T> &a, const V<T> &b) { return a.t < b.t; }
inline int count = 5;
'''+eff+'inline int get() { return count; }\n'+more+'}\n'
PRE='''template <class A, unsigned long N> struct Arr { static constexpr bool ok = N == 1; };
template <class T> constexpr char make(T, long) { return 1; }
'''
S='template <class T> struct S { static_assert(T{} < 1 && Arr<char, sizeof(make(1, 1))>::ok, "x"); static constexpr int v = 0; };\n'
RUN='int main() { return acme::S<int>::v + legacy::get(); }\n'
E={
'chain':'template <class T> struct Reg { static int r; };\ntemplate <class T> int Reg<T>::r = (count = 11);\ntemplate <class T> constexpr bool in(T) { return &Reg<T>::r != nullptr; }\ntemplate <class T> constexpr bool mid(T t) { return in(t); }\ntemplate <class T> constexpr auto make(int, T t) { return (char)mid(t); }\n',
'vartmpl':'template <class T> int reg = (count = 11);\ntemplate <class T> constexpr auto make(int, T) { return (char)(&reg<T> != nullptr); }\n',
'inlinevar':'template <class T> struct Reg { static inline int r = (count = 11); };\ntemplate <class T> constexpr auto make(int, T) { return (char)(&Reg<T>::r != nullptr); }\n',
'ctorattr':'template <class T> __attribute__((constructor)) void run() { count = 11; }\ntemplate <class T> constexpr auto make(int, T) { return (char)(&run<T> != nullptr); }\n',
'ctorattr-odr':'template <class T> struct A { __attribute__((constructor, used)) static void run() { count = 11; } };\ntemplate <class T> constexpr auto make(int, T) { return (char)(&A<T>::run != nullptr); }\n',
'object':'struct Set { Set() { count = 11; } };\ntemplate <class T> struct Reg { static Set r; };\ntemplate <class T> Set Reg<T>::r;\ntemplate <class T> constexpr auto make(int, T) { return (char)(&Reg<T>::r != nullptr); }\n',
'nestedlambda':'template <class T> struct Reg { static int r; };\ntemplate <class T> int Reg<T>::r = (count = 11);\ntemplate <class T> constexpr auto make(int, T) { constexpr auto f = [] { return &Reg<T>::r != nullptr; }; return (char)f(); }\n',
}
for n,e in E.items(): P['wrong-'+n]=prog(own(e),PRE+S,RUN)
# what the operand completes too early keeps its first answer
OT='''namespace other { struct Late; template <class T> struct Id { using type = Late; }; template <class T, class = void> struct Done { static constexpr int v = 5; }; template <class T> struct Done<T, decltype(void(sizeof(T)))> { static constexpr int v = 11; };
}
'''
P['wrong-early']=prog(own('template <class T> constexpr auto make(int, T) { return (char)(other::Done<typename other::Id<T>::type>::v != 0); }\n'),PRE+S,
 'namespace other { struct Late {}; }\nint main() { return acme::S<int>::v + other::Done<other::Late>::v - 6 + legacy::get() - 5; }\n'.replace('- 6 +','- 11 +').replace('- 5;','+ 0;'),other=OT)
if __name__=='__main__':
    J=[(sys.argv[1],n,s,*sys.argv[2:4],*(sys.argv[4:5] or ['eng'])) for n in P for s in ('17','20','23')]
    with ThreadPoolExecutor(6) as ex:
        for o in ex.map(go,J): print(o,flush=True)
